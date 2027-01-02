//! `bench-tools regrade run`: grade a pinned current queue of saved reviews with bounded concurrency and an explicit
//! spending policy.
//!
//! The queue runs only in the `bench-tools` its authorization pins under `runtimes`: another installed runtime
//! hands the run to the pinned one. One controller holds the queue's `controller.lock` and alone writes status,
//! reservations, settlements and current grades. Each worker thread waits on one reserved `grade dispatch` in its
//! own neutral workspace, while background threads prepare the next batches and archive mapped attempts.

use crate::current_grading;
use crate::grade::client::{self, Kind};
use crate::grade::dispatch::astra;
use crate::grade::{runtime, transient};
use crate::pyjson::{self, Duplicates, Object, Value};
use crate::pytext::{self, PyPath};
use crate::subscription_meters::{self, Pinned, Unreadable};
use crate::{child, clean_context, grading_reports, sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

pub const QUOTA_STOPPED: &str = "quota-stopped";
const BLOCKED_CHECK: &str = "blocked-check";
const DISPATCH_PANICKED: &str = "dispatch-panicked";
/// The row field naming a successful mapping's log until `mapEvidence` pins every file it lists.
const UNPINNED_MAP_LOG: &str = "unpinnedMapLog";
const QUOTA_STOP_PERCENT: f64 = 95.0;
/// Where a reading holds when the stored ChatGPT sign-in expires, in Unix seconds.
const CODEX_EXPIRY: &str = "codex_sign_in_expires_at";
/// The sessions `grade-pipeline` runs at once in each of its queues.
pub(crate) const PIPELINE_WORKERS: usize = 4;
const QUOTA_MAX_AGE_SECONDS: f64 = 300.0;
const DEFAULT_TIMEOUT_SECONDS: u64 = 900;
const BACKGROUND_STEPS: usize = 2;
const MAX_PREFLIGHT_WORKERS: usize = 4;
const RETRIES_PER_BATCH: usize = 1;
const MAX_RETRIES: usize = 8;
const SIGN_IN_POLL_SECONDS: f64 = 300.0;
const CONTRACT: &str = "current-reconciliation/v1";
pub(crate) const HANDED_OVER: &str = "BENCH_REGRADE_PINNED_RUNTIME";

type R<T> = Result<T, String>;

/// An exact non-negative dollar amount in units of 10^-24 USD, so sums and the cap compare as decimals do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Usd(i128);

const PLACES: u32 = 24;
const UNIT: i128 = 10i128.pow(PLACES);

impl Usd {
    pub const ONE: Usd = Usd(UNIT);
    const CENT: i128 = UNIT / 100;

    fn parse(text: &str) -> Option<Usd> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty()
            || !digits(whole)
            || !digits(fraction)
            || fraction.len() > PLACES as usize
        {
            return None;
        }
        let whole: i128 = whole.parse().ok()?;
        let padded = format!("{fraction:0<width$}", width = PLACES as usize);
        let fraction: i128 = padded.parse().ok()?;
        whole.checked_mul(UNIT)?.checked_add(fraction).map(Usd)
    }

    /// `money(value)`: a JSON number that is a finite amount of at least zero.
    pub fn of(value: &Value) -> R<Usd> {
        let text = match value {
            Value::Int(digits) => digits.clone(),
            Value::Float(number) if number.is_finite() => format!("{number}"),
            _ => String::new(),
        };
        let unsigned = text.strip_prefix('-').unwrap_or(&text);
        Usd::parse(unsigned)
            .filter(|amount| amount.0 == 0 || !text.starts_with('-'))
            .ok_or_else(|| format!("invalid USD amount: {}", value.py_str()))
    }

    /// The amount in dollars and cents, as `grade dispatch --max-budget-usd` receives an allowance.
    fn cents(self) -> String {
        let cents = self.floor_cents().0 / Self::CENT;
        format!("{}.{:02}", cents / 100, cents % 100)
    }

    fn floor_cents(self) -> Usd {
        Usd(self.0 - self.0.rem_euclid(Self::CENT))
    }

    pub fn as_f64(self) -> f64 {
        self.to_string().parse().unwrap_or(f64::NAN)
    }

    pub(crate) fn json(self) -> Value {
        Value::Float(self.as_f64())
    }

    pub(crate) fn times(self, count: usize) -> Usd {
        Usd(self.0 * count as i128)
    }

    pub(crate) fn plus(self, other: Usd) -> Usd {
        Usd(self.0 + other.0)
    }

    pub(crate) fn minus(self, other: Usd) -> Usd {
        Usd(self.0 - other.0)
    }
}

impl fmt::Display for Usd {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let magnitude = self.0.unsigned_abs();
        let unit = UNIT.unsigned_abs();
        let fraction = format!("{:0width$}", magnitude % unit, width = PLACES as usize);
        let fraction = fraction.trim_end_matches('0');
        let fraction = if fraction.is_empty() { "0" } else { fraction };
        write!(out, "{sign}{}.{fraction}", magnitude / unit)
    }
}

fn sum(amounts: &[Usd]) -> Usd {
    amounts
        .iter()
        .fold(Usd::default(), |total, amount| total.plus(*amount))
}

/// The allowance a batch of `items` review comments would like: 1.50 USD plus 0.06 USD a comment, within 3 to 6 USD.
pub fn desired(items: usize) -> Usd {
    let wanted = Usd(UNIT * 3 / 2).plus(Usd(UNIT * 6 / 100).times(items));
    wanted.clamp(Usd::ONE.times(3), Usd::ONE.times(6))
}

/// What the cap allows another reservation once `used` is spent or held, keeping one dollar of headroom; `None`
/// when less than a dollar would be left.
pub fn allowance(cap: Usd, used: Usd, items: usize) -> Option<Usd> {
    let remaining = cap.minus(used).minus(Usd::ONE);
    (remaining >= Usd::ONE).then(|| remaining.min(desired(items)).floor_cents())
}

pub(crate) fn eligible_for_empty<'a>(
    root: &Path,
    reviews: impl Iterator<Item = &'a Value>,
) -> bool {
    let mut reviews = reviews.peekable();
    if reviews.peek().is_none() {
        return false;
    }
    reviews.all(|review| {
            if !matches!(optional(review, "items"), Some(Value::Int(n)) if n == "0")
                || !matches!(optional(review, "parseStatus").and_then(Value::as_str), Some("parsed" | "empty"))
                || optional(review, "admission")
                    .and_then(|admission| optional(admission, "state"))
                    .and_then(Value::as_str) != Some("admitted")
            {
                return false;
            }
            optional(review, "review")
                .and_then(|pin| optional(pin, "path"))
                .and_then(Value::as_str)
                .and_then(|path| read_json(&root.join(path)).ok())
                .is_some_and(|doc| {
                    crate::grade::clean_parse(&doc)
                        && matches!(optional(&doc, "items"), Some(Value::Array(items)) if items.is_empty())
                })
        })
}

fn reserved_total(outstanding: &[Option<Usd>]) -> Option<Usd> {
    outstanding
        .iter()
        .copied()
        .collect::<Option<Vec<Usd>>>()
        .map(|known| sum(&known))
}

pub(crate) fn field<'v>(value: &'v Value, key: &str) -> R<&'v Value> {
    value
        .as_object()
        .and_then(|object| object.get(key))
        .ok_or_else(|| format!("missing field {}", pytext::repr_str(key)))
}

pub(crate) fn optional<'v>(value: &'v Value, key: &str) -> Option<&'v Value> {
    value
        .as_object()
        .and_then(|object| object.get(key))
        .filter(|found| !matches!(found, Value::Null))
}

pub(crate) fn text<'v>(value: &'v Value, key: &str) -> R<&'v str> {
    field(value, key)?
        .as_str()
        .ok_or_else(|| format!("field {} is not a string", pytext::repr_str(key)))
}

pub(crate) fn list<'v>(value: &'v Value, key: &str) -> R<&'v [Value]> {
    field(value, key)?
        .as_array()
        .ok_or_else(|| format!("field {} is not a list", pytext::repr_str(key)))
}

pub(crate) fn count(value: &Value, key: &str) -> R<usize> {
    match field(value, key)? {
        Value::Int(digits) => digits.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| format!("field {} is not a count", pytext::repr_str(key)))
}

fn string(text: impl Into<String>) -> Value {
    Value::Str(text.into())
}

fn int(number: usize) -> Value {
    Value::Int(number.to_string())
}

pub(crate) fn shown(path: &Path) -> String {
    pytext::stderr_text(pytext::os_bytes(path.as_os_str()))
}

fn path_value(path: &Path) -> Value {
    string(shown(path))
}

pub(crate) fn read_json(path: &Path) -> R<Value> {
    let raw =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", shown(path)))?;
    let decoded = String::from_utf8(raw).map_err(|_| format!("{} is not UTF-8", shown(path)))?;
    pyjson::loads(&decoded, Duplicates::KeepLast)
        .map_err(|error| format!("{} is not JSON: {error}", shown(path)))
}

pub(crate) fn digest(path: &Path) -> R<String> {
    std::fs::read(path)
        .map(|raw| sha256::hex_digest(&raw))
        .map_err(|error| format!("cannot read {}: {error}", shown(path)))
}

pub(crate) fn exists(path: &Path) -> R<bool> {
    path.try_exists()
        .map_err(|error| format!("cannot inspect {}: {error}", shown(path)))
}

pub(crate) fn dumps(value: &Value) -> String {
    pyjson::dumps(value, &pyjson::Dumps::default())
}

pub(crate) fn indented(value: &Value) -> String {
    let options = pyjson::Dumps {
        indent: Some(2),
        ..pyjson::Dumps::default()
    };
    pyjson::dumps(value, &options) + "\n"
}

pub(crate) fn create_new(path: &Path, contents: &str) -> R<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .map_err(|error| format!("cannot create {}: {error}", shown(path)))
}

fn publish_new(path: &Path, contents: &str) -> R<()> {
    let staged = path.with_file_name(crate::evidence::random_name(".pin-"));
    let mut file = std::fs::File::create_new(&staged)
        .map_err(|error| format!("cannot stage {}: {error}", shown(path)))?;
    let result = file
        .write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::hard_link(&staged, path));
    let _ = std::fs::remove_file(&staged);
    result.map_err(|error| format!("cannot publish {}: {error}", shown(path)))
}

pub(crate) fn record_astra_preflight(history: &Path, key: &Path, ready: bool) -> R<()> {
    let hash = digest(&key.with_file_name("reservation.json"))?;
    let pin = history.join("reservation.sha256");
    if std::fs::read_to_string(&pin).ok().as_deref() != Some(hash.as_str()) {
        return Err(format!("Astra reservation differs from {}", shown(&pin)));
    }
    let outcome = if ready { "launch" } else { "refused" };
    publish_new(&history.join("preflight"), &format!("{outcome} {hash}"))
}

pub(crate) fn entries(directory: &Path) -> R<Vec<PathBuf>> {
    let failed = |error: std::io::Error| format!("cannot list {}: {error}", shown(directory));
    match std::fs::read_dir(directory) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(failed(error)),
        Ok(listing) => listing
            .map(|entry| entry.map(|entry| entry.path()).map_err(failed))
            .collect(),
    }
}

pub(crate) fn attempt_number(path: &Path) -> Option<u64> {
    path.file_name()?
        .to_str()?
        .strip_prefix("attempt-")?
        .parse()
        .ok()
}

fn is_attempt(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.starts_with("attempt-"))
}

/// Every `batches/*/*/attempt-*/reservation.json`, sorted.
fn reservations(directory: &Path) -> R<Vec<PathBuf>> {
    let mut found = Vec::new();
    for run in entries(&directory.join("batches"))? {
        for target in entries(&run)? {
            for attempt in entries(&target)?
                .into_iter()
                .filter(|path| is_attempt(path))
            {
                let reservation = attempt.join("reservation.json");
                if exists(&reservation)? {
                    found.push(reservation);
                }
            }
        }
    }
    found.sort_by(|left, right| {
        left.as_os_str()
            .as_encoded_bytes()
            .cmp(right.as_os_str().as_encoded_bytes())
    });
    Ok(found)
}

/// The path a `work` pointer leads to, whether or not its workspace exists yet.
pub(crate) fn resolved(pointer: &Path) -> R<PathBuf> {
    match pointer.canonicalize() {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && pointer.is_symlink() => {
            let target = std::fs::read_link(pointer)
                .map_err(|error| format!("cannot read {}: {error}", shown(pointer)))?;
            Ok(pointer.parent().unwrap_or(Path::new("")).join(target))
        }
        Err(error) => Err(format!("cannot resolve {}: {error}", shown(pointer))),
    }
}

fn unused_log(path: &Path) -> R<PathBuf> {
    let stem = path
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_string();
    let mut candidate = path.to_path_buf();
    let mut retry = 1;
    while exists(&candidate)? {
        candidate = path.with_file_name(format!("{stem}.retry-{retry}.log"));
        retry += 1;
    }
    Ok(candidate)
}

pub(crate) fn hex_id() -> R<String> {
    Ok(clean_context::uuid4()?.replace('-', ""))
}

fn tail(path: &Path, characters: usize) -> String {
    let text = String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned();
    let skip = text.chars().count().saturating_sub(characters);
    text.chars().skip(skip).collect()
}

pub(crate) fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn iso_now(seconds: f64) -> String {
    crate::normalize_review::utc_stamp(seconds.max(0.0) as u64).replace('Z', "+00:00")
}

/// What a queue run does outside its own files: run its grading steps, read the current record and the
/// subscription meters, find the installed client, and tell the time.
pub trait Effects: Sync {
    /// Run `bench-tools ARGS` from the repository with stdout and stderr in the new file `log`, stdin closed and
    /// `path` as `PATH`; the step's exit code.
    fn step(&self, args: &[OsString], log: &Path, path: &OsStr) -> std::io::Result<i32>;
    fn archive(&self, root: &Path, attempt: &Path, archives: &Path) -> R<Value> {
        archive(root, attempt, archives)
    }
    /// The `current-grading fingerprints` rows, once `current-grading check` passes.
    fn fingerprints(&self) -> R<Value>;
    fn meters(&self, clients: &[Pinned], path: &OsStr) -> Result<Value, Unreadable>;
    /// The client executable on `PATH`, with links resolved.
    fn installed_client(&self, name: &str) -> R<PathBuf>;
    fn client_version(&self, executable: &Path) -> R<String>;
    /// Seconds since the epoch.
    fn now(&self) -> f64;
    /// Seconds since this run started, on a clock that never goes back.
    fn elapsed(&self) -> f64;
    fn sleep(&self, seconds: f64);
}

/// The effects of a real run, whose steps run `executable`.
pub struct Host {
    #[cfg(target_os = "linux")]
    pub(crate) bases: crate::grade::base::snapshot::Controller,
    pub root: PathBuf,
    pub executable: PathBuf,
    pub started: std::time::Instant,
}

impl Host {
    pub(crate) fn run_tool(
        &self,
        args: &[OsString],
        output: std::fs::File,
        path: &OsStr,
    ) -> std::io::Result<i32> {
        let mut command = std::process::Command::new(&self.executable);
        command
            .args(args)
            .current_dir(&self.root)
            .stdin(std::process::Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output)
            .env("PATH", path)
            .env_remove(HANDED_OVER);
        #[cfg(target_os = "linux")]
        if args.first().is_some_and(|arg| arg == "grade")
            || matches!(args, [command, action, ..] if command == "evaluator-audit" && action == "second")
        {
            return self.bases.run(&mut command).map(child::exit_code);
        }
        let status = command.status()?;
        Ok(child::exit_code(status))
    }
}

impl Effects for Host {
    fn step(&self, args: &[OsString], log: &Path, path: &OsStr) -> std::io::Result<i32> {
        self.run_tool(args, std::fs::File::create_new(log)?, path)
    }

    fn fingerprints(&self) -> R<Value> {
        let failed = |failure: current_grading::Failure| {
            let message = match failure {
                current_grading::Failure::Inconsistent(message) => {
                    String::from_utf8_lossy(&message).into_owned()
                }
                current_grading::Failure::Input(message)
                | current_grading::Failure::Crash(message) => crate::pysemantics::relabel(&message),
            };
            format!("current evidence: {message}")
        };
        let root =
            current_grading::Root::new(pytext::os_bytes(self.root.as_os_str())).map_err(failed)?;
        let current = current_grading::CURRENT.as_bytes();
        let (selected, documents) =
            current_grading::load_current(&root, current, true).map_err(failed)?;
        current_grading::coverage_status(&selected, &documents).map_err(failed)?;
        current_grading::fingerprint_rows(&root, &selected, &documents).map_err(failed)
    }

    fn meters(&self, clients: &[Pinned], path: &OsStr) -> Result<Value, Unreadable> {
        let mut env: Vec<(String, String)> = crate::run_cell::environment()
            .into_iter()
            .filter(|(name, _)| name != "PATH" && name != "CODEX_HOME")
            .collect();
        let sign_in = client::user_home();
        // Sessions copy the sign-in stored here, so the meters must read the same account.
        env.push((
            "CODEX_HOME".into(),
            sign_in.join(".codex").to_string_lossy().into_owned(),
        ));
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
        let mut usage = subscription_meters::read(clients, &env)?;
        if clients.iter().any(|client| client.name == "codex")
            && let Value::Object(usage) = &mut usage
        {
            let expiry = client::codex_sign_in_expiry(&sign_in);
            usage.insert(
                CODEX_EXPIRY.into(),
                expiry.map_or(Value::Null, Value::Float),
            );
        }
        Ok(usage)
    }

    fn installed_client(&self, name: &str) -> R<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .map(|directory| directory.join(name))
            .find(|candidate| {
                std::fs::metadata(candidate)
                    .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
            })
            .and_then(|found| found.canonicalize().ok())
            .ok_or_else(|| format!("no {name} client is installed"))
    }

    fn client_version(&self, executable: &Path) -> R<String> {
        let refused = || format!("cannot read the version of {}", shown(executable));
        let output = child::run(
            std::process::Command::new(executable).arg("--version"),
            Duration::from_secs(15),
        )
        .map_err(|_| refused())?;
        let version = regex::Regex::new(r"\d+\.\d+\.\d+").map_err(|error| error.to_string())?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        match (output.code, version.find(&stdout)) {
            (Some(0), Some(found)) => Ok(found.as_str().to_string()),
            _ => Err(refused()),
        }
    }

    fn now(&self) -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |elapsed| elapsed.as_secs_f64())
    }

    fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn sleep(&self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
    }
}

/// A read authorization whose runner deviations still hash to their pins.
pub struct Authorization {
    pub path: PathBuf,
    pub sha256: String,
    pub value: Value,
}

/// `ROOT / ref["path"]`, once it still hashes to `ref["sha256"]`.
pub(crate) fn checked(root: &Path, reference: &Value) -> R<PathBuf> {
    let relative = text(reference, "path")?;
    let path = root.join(relative);
    if digest(&path)? != text(reference, "sha256")? {
        return Err(format!("pinned input changed: {relative}"));
    }
    Ok(path)
}

pub fn authorize(root: &Path, path: &Path) -> R<Authorization> {
    let value = read_json(path)?;
    if let Some(deviations) = optional(&value, "runnerDeviations") {
        for reference in deviations
            .as_array()
            .ok_or("field 'runnerDeviations' is not a list")?
        {
            checked(root, reference)?;
        }
    }
    Ok(Authorization {
        path: path.to_path_buf(),
        sha256: digest(path)?,
        value,
    })
}

/// The executable the authorization pins under `runtimes`, from the store that holds `running`.
pub fn pinned_runtime(authorization: &Value, running: &Path) -> R<PathBuf> {
    let pin = optional(authorization, "runtimes")
        .and_then(|runtimes| optional(runtimes, runtime::NAME))
        .filter(|pin| pin.as_object().is_some())
        .ok_or(
            "authorization pins no bench-tools runtime; add the object `bench/tools/bench-tools runtime pin` prints \
             as `runtimes` in a new authorization version",
        )?;
    let unavailable =
        |why: String| format!("the authorization's pinned bench-tools is unavailable: {why}");
    let store = running
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or_else(|| unavailable(format!("{} is not in a runtime store", shown(running))))?;
    let pinned = |name: &str| optional(pin, name).and_then(Value::as_str).unwrap_or("");
    match runtime::check(
        store,
        runtime::NAME,
        pinned("sha256"),
        pinned("receipt_sha256"),
        true,
    ) {
        Ok(found) => Ok(found.executable),
        Err(runtime::Checked::Refused(why) | runtime::Checked::Input(why)) => Err(unavailable(why)),
    }
}

/// The running bench-tools once it is the one the authorization pins. Another runtime hands the command, with its
/// arguments, to the pinned one and never returns.
pub(crate) fn hand_over(authorization: &Value) -> R<PathBuf> {
    let running = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|error| format!("cannot locate the running bench-tools: {error}"))?;
    let pinned = pinned_runtime(authorization, &running)?;
    let pinned = pinned
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", shown(&pinned)))?;
    if pinned == running {
        return Ok(running);
    }
    if std::env::var_os(HANDED_OVER).is_some() {
        return Err(format!(
            "the pinned bench-tools {} did not start as itself",
            shown(&pinned)
        ));
    }
    use std::os::unix::process::CommandExt;
    let error = std::process::Command::new(&pinned)
        .args(std::env::args_os().skip(1))
        .env(HANDED_OVER, "1")
        .exec();
    Err(format!(
        "cannot start the pinned bench-tools {}: {error}",
        shown(&pinned)
    ))
}

/// What a `regrade run` was asked to do.
pub struct Options {
    pub root: PathBuf,
    pub authorization: PathBuf,
    pub directory: PathBuf,
    pub limit: Option<usize>,
    pub workers: usize,
    pub expected_cli_version: Option<String>,
}

/// `regrade run`: the exit code, after `regrading stopped: <error>` on stderr for a run refused or stopped by an
/// error. A runtime other than the pinned one hands the run to it and never returns.
pub fn run(options: &Options) -> u8 {
    match start(options) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("regrading stopped: {error}");
            2
        }
    }
}

fn start(options: &Options) -> R<u8> {
    if options.workers < 1 {
        return Err("--workers must be at least 1".into());
    }
    let root = options
        .root
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", shown(&options.root)))?;
    let authorization = authorize(&root, &options.authorization)?;
    let running = hand_over(&authorization.value)?;
    std::fs::create_dir_all(&options.directory)
        .map_err(|error| format!("cannot create {}: {error}", shown(&options.directory)))?;
    let directory = options
        .directory
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", shown(&options.directory)))?;
    let lock = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(directory.join("controller.lock"))
        .map_err(|error| format!("cannot open the controller lock: {error}"))?;
    let _held = nix::fcntl::Flock::lock(lock, nix::fcntl::FlockArg::LockExclusiveNonblock)
        .map_err(|(_, error)| {
            format!(
                "another controller holds {}: {error}",
                shown(&directory.join("controller.lock"))
            )
        })?;
    let host = Host {
        #[cfg(target_os = "linux")]
        bases: Default::default(),
        root: root.clone(),
        executable: running,
        started: std::time::Instant::now(),
    };
    execute(
        &host,
        &Run {
            root,
            directory,
            authorization,
            limit: options.limit,
            workers: options.workers,
            expected_cli_version: options.expected_cli_version.clone(),
        },
    )
}

/// A locked queue directory and the authorization it runs under.
pub struct Run {
    pub root: PathBuf,
    pub directory: PathBuf,
    pub authorization: Authorization,
    pub limit: Option<usize>,
    pub workers: usize,
    pub expected_cli_version: Option<String>,
}

pub(crate) fn authorized_cap(authorization: &Value) -> R<Option<Usd>> {
    let cap = field(authorization, "budgetCapUsd")?;
    let kind = Kind::of(text(field(authorization, "grader")?, "model")?);
    let named = optional(authorization, "budgetPolicy").and_then(Value::as_str);
    let unbounded = named.is_some() && named == kind.unbounded_policy();
    if matches!(cap, Value::Null) {
        if !unbounded && kind == Kind::Antigravity {
            return Err("Antigravity grading requires budgetPolicy antigravity-unbounded".into());
        }
        if !unbounded {
            return Err(
                "a null budget cap requires a Codex grader with budgetPolicy codex-unbounded or a Pi grader with \
                 budgetPolicy pi-unbounded"
                    .into(),
            );
        }
        return Ok(None);
    }
    if let Some(named) = named.filter(|named| named.ends_with("-unbounded")) {
        return Err(format!("budgetPolicy {named} requires a null budget cap"));
    }
    if kind != Kind::Claude {
        return Err(format!(
            "bounded {} dispatch requires a verified dollar hard cap",
            kind.label()
        ));
    }
    Usd::of(cap).map(Some)
}

/// The authorization's `quotaStopPercent`, `default` when it names none.
pub(crate) fn quota_stop_percent(authorization: &Value, default: f64) -> R<f64> {
    let percent = match authorization
        .as_object()
        .and_then(|object| object.get("quotaStopPercent"))
    {
        None => Some(default),
        Some(Value::Int(digits)) => digits.parse().ok(),
        Some(Value::Float(number)) => Some(*number),
        Some(_) => None,
    };
    percent
        .filter(|percent| *percent > 0.0 && *percent <= 100.0)
        .ok_or_else(|| "quotaStopPercent must be a number above 0 and at most 100".into())
}

/// Validate the authorization's Astra-only settings.
pub(crate) fn check_astra_settings(authorization: &Value) -> R<()> {
    let grader = field(authorization, "grader")?;
    if text(grader, "model")? != client::ASTRA_63 {
        for (object, field) in [
            (grader, "inactivityTimeoutSeconds"),
            (authorization, "astraRecoveryRetriesPerBatch"),
        ] {
            if object
                .as_object()
                .is_some_and(|object| object.get(field).is_some())
            {
                return Err(format!(
                    "{field} is only supported for {}",
                    client::ASTRA_63
                ));
            }
        }
        return Ok(());
    }
    if text(grader, "effort")? != client::PRODUCTION_EFFORT
        || optional(grader, "cliVersion").and_then(Value::as_str) != Some(client::ASTRA_63_CLI)
    {
        return Err(format!(
            "{} requires effort {} and grader.cliVersion {}",
            client::ASTRA_63,
            client::PRODUCTION_EFFORT,
            client::ASTRA_63_CLI
        ));
    }
    if !quota_stop_percent(authorization, f64::NAN)
        .is_ok_and(|percent| percent <= QUOTA_STOP_PERCENT)
    {
        return Err(format!(
            "{} requires an explicit quotaStopPercent above 0 and at most {QUOTA_STOP_PERCENT}",
            client::ASTRA_63
        ));
    }
    for key in ["transientRetriesPerBatch", "maxTransientRetries"] {
        if optional_count(authorization, key, 0)? != 0 {
            return Err(format!("{} requires {key} to be zero", client::ASTRA_63));
        }
    }
    if optional_count(authorization, "astraRecoveryRetriesPerBatch", 0)? > 1 {
        return Err("astraRecoveryRetriesPerBatch must be 0 or 1".into());
    }
    if optional_count(
        grader,
        "inactivityTimeoutSeconds",
        astra::DEFAULT_INACTIVITY_SECONDS as usize,
    )? == 0
    {
        return Err("grader.inactivityTimeoutSeconds must be a positive integer".into());
    }
    Ok(())
}

/// Whether `grade-pipeline` wrote this authorization for the queue in `directory`: the state its round saves pins the
/// file. Nothing inside an authorization shows this, because any authorization can hold the same fields.
pub(crate) fn pipeline_queue(
    root: &Path,
    directory: &Path,
    authorization: &Authorization,
) -> R<bool> {
    let Some(folder) = directory.parent() else {
        return Ok(false);
    };
    let (Some(round), Some(name)) = (folder.parent(), folder.file_name().and_then(OsStr::to_str))
    else {
        return Ok(false);
    };
    let state = round.join("pipeline-state.json");
    if !exists(&state)? {
        return Ok(false);
    }
    let state = read_json(&state)?;
    let Some(written) = optional(&state, &format!("{name}-authorization")) else {
        return Ok(false);
    };
    checked(root, field(&state, "authorization")?)?;
    let resolve = |path: &Path| {
        path.canonicalize()
            .map_err(|error| format!("cannot resolve {}: {error}", shown(path)))
    };
    Ok(directory.file_name() == Some(OsStr::new("queue"))
        && resolve(&checked(root, written)?)? == resolve(&authorization.path)?)
}

/// The authorization's count `key`, `default` when it names none.
fn optional_count(authorization: &Value, key: &str, default: usize) -> R<usize> {
    match authorization.as_object().and_then(|object| object.get(key)) {
        None => Some(default),
        Some(Value::Int(digits)) => digits.parse().ok(),
        Some(_) => None,
    }
    .ok_or_else(|| format!("{key} must be a non-negative integer"))
}

/// The grader an authorization names.
struct Grader {
    model: String,
    effort: String,
    cli_version: Option<String>,
    timeout: u64,
    inactivity_timeout: Option<usize>,
}

impl Grader {
    fn of(authorization: &Value) -> R<Grader> {
        let grader = field(authorization, "grader")?;
        let timeout = match grader
            .as_object()
            .and_then(|object| object.get("timeoutSeconds"))
        {
            None => Some(DEFAULT_TIMEOUT_SECONDS),
            Some(Value::Int(digits)) => digits.parse().ok().filter(|seconds| *seconds > 0),
            Some(_) => None,
        }
        .ok_or("grader.timeoutSeconds must be a positive integer")?;
        let model = text(grader, "model")?;
        Ok(Grader {
            model: model.to_string(),
            effort: text(grader, "effort")?.to_string(),
            cli_version: optional(grader, "cliVersion")
                .and_then(Value::as_str)
                .filter(|version| !version.is_empty())
                .map(str::to_string),
            timeout,
            inactivity_timeout: if model == client::ASTRA_63 {
                Some(optional_count(
                    grader,
                    "inactivityTimeoutSeconds",
                    astra::DEFAULT_INACTIVITY_SECONDS as usize,
                )?)
            } else {
                None
            },
        })
    }

    fn kind(&self) -> Kind {
        Kind::of(&self.model)
    }
}

/// Copy the installed client `source` into `bin` under the client's name. Pi runs from its package, so
/// the copy is the package's runtime files beside a `pi` link to their launcher.
pub(crate) fn copy_client(kind: Kind, source: &Path, bin: &Path) -> R<()> {
    use std::os::unix::fs::PermissionsExt;
    let name = kind.name();
    let failed = |error: String| format!("cannot copy {}: {error}", shown(source));
    if kind == Kind::Pi {
        let package = client::pi::package_of(source).map_err(failed)?;
        let staged = bin.join("pi-package.copying");
        client::pi::pin(&package, &staged).map_err(failed)?;
        std::fs::rename(&staged, bin.join("pi-package"))
            .and_then(|()| {
                std::os::unix::fs::symlink(
                    Path::new("pi-package").join(client::pi::LAUNCHER),
                    bin.join(name),
                )
            })
            .map_err(|error| failed(error.to_string()))
    } else {
        let staged = bin.join(format!("{name}.copying"));
        std::fs::copy(source, &staged)
            .and_then(|_| std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o555)))
            .and_then(|()| std::fs::rename(&staged, bin.join(name)))
            .map_err(|error| failed(error.to_string()))
    }
}

/// The digest of the queue's copy of the client, or `None` when it is gone or no longer the shape `copy_client`
/// left: one regular file, or for Pi the link to the launcher and every file of the copied package.
fn copied_digest(kind: Kind, bin: &Path) -> Option<String> {
    let copy = bin.join(kind.name());
    if kind == Kind::Pi {
        let linked = std::fs::read_link(&copy).ok()?;
        (linked == Path::new("pi-package").join(client::pi::LAUNCHER))
            .then(|| client::pi::tree_sha256(&bin.join("pi-package")).ok())
            .flatten()
    } else {
        (!copy.is_symlink() && copy.is_file())
            .then(|| digest(&copy).ok())
            .flatten()
    }
}

/// `(version, PATH)` of the client this queue grades with. The first run of a queue copies the client installed
/// then into the queue directory, and every run executes that copy, so an update of the installed client during or
/// between runs changes no batch's client.
pub(crate) fn pin_client(
    effects: &dyn Effects,
    directory: &Path,
    kind: Kind,
    expected: Option<&str>,
) -> R<(String, OsString)> {
    let name = kind.name();
    let record = directory.join("client.json");
    let bin = directory.join("client-bin");
    let copy = bin.join(name);
    let pinned = if exists(&record)? {
        read_json(&record)?
    } else {
        let source = effects.installed_client(name)?;
        std::fs::create_dir_all(&bin)
            .map_err(|error| format!("cannot create {}: {error}", shown(&bin)))?;
        copy_client(kind, &source, &bin)?;
        let copied = copied_digest(kind, &bin)
            .ok_or_else(|| format!("cannot read the queue's copy of {name}"))?;
        let pinned: Object = [
            ("client".to_string(), string(name)),
            (
                "version".to_string(),
                string(effects.client_version(&copy)?),
            ),
            ("source".to_string(), path_value(&source)),
            ("sha256".to_string(), string(copied)),
            ("pinnedAt".to_string(), string(iso_now(effects.now()))),
        ]
        .into_iter()
        .collect();
        let pinned = Value::Object(pinned);
        create_new(&record, &indented(&pinned))?;
        pinned
    };
    let version = text(&pinned, "version")?.to_string();
    let intact = copied_digest(kind, &bin).as_deref() == Some(text(&pinned, "sha256")?);
    if !intact {
        return Err(format!(
            "the queue's copy of {name} {version} at {} is missing or changed; restore it, or remove {} to pin the \
             installed client for the batches left",
            shown(&copy),
            shown(&record)
        ));
    }
    if let Some(wanted) = expected
        && wanted != version
    {
        return Err(format!(
            "the queue's pinned {name} is {version}, not the requested {wanted}"
        ));
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut path = copy
        .parent()
        .unwrap_or(directory)
        .as_os_str()
        .to_os_string();
    path.push(":");
    path.push(inherited);
    Ok((version, path))
}

/// An execution-plan path inside the repository.
fn planned_root(root: &Path, relative: &str) -> R<PathBuf> {
    let path = Path::new(relative);
    if path.is_absolute()
        || path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    {
        return Err(format!(
            "execution plan path leaves the repository: {relative}"
        ));
    }
    Ok(root.join(path))
}

type Batch = (String, String);

fn batch_of(value: &Value) -> R<Batch> {
    Ok((
        text(value, "run")?.to_string(),
        text(value, "target")?.to_string(),
    ))
}

fn run_name(run: &str) -> &str {
    Path::new(run)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(run)
}

/// The subscription meters' verdict on new launches, from a reading kept up to five minutes.
pub(crate) struct QuotaGate {
    clients: Vec<Pinned>,
    stop_percent: f64,
    /// What must not be running when the sign-in is renewed.
    work: &'static str,
    /// The last reading that gave a verdict.
    pub(crate) reading: Option<Value>,
    read_at: f64,
}

impl QuotaGate {
    pub(crate) fn new(clients: Vec<Pinned>, stop_percent: f64, work: &'static str) -> Self {
        QuotaGate {
            clients,
            stop_percent,
            work,
            reading: None,
            read_at: 0.0,
        }
    }

    fn verdict(&self, usage: &Value, moment: f64) -> Result<(Option<String>, bool), Unreadable> {
        let usage = subscription_meters::checked(&self.clients, usage.clone())?;
        let stop = subscription_meters::quota_stop(&usage, self.stop_percent, moment, self.work)
            .map_err(|message| Unreadable {
                message,
                sign_in: false,
                transient: false,
                rejected_expiry: None,
            })?;
        Ok((stop, subscription_meters::sign_in_expiring(&usage, moment)))
    }

    /// The reason the plan's meters stop new launches, from a reading no older than five minutes. A sign-in that
    /// the reading shows about to expire is read again, since a person may have renewed it.
    pub(crate) fn stop(&mut self, effects: &dyn Effects, path: &OsStr) -> Option<String> {
        let moment = effects.now();
        let outcome = (|| {
            let mut verdict = None;
            if let Some(usage) = &self.reading
                && moment - self.read_at <= QUOTA_MAX_AGE_SECONDS
            {
                verdict = Some(self.verdict(usage, moment)?);
            }
            match verdict {
                Some((stop, false)) => Ok(stop),
                _ => {
                    let usage = effects.meters(&self.clients, path)?;
                    let (stop, _) = self.verdict(&usage, effects.now())?;
                    self.reading = Some(usage);
                    self.read_at = moment;
                    Ok(stop)
                }
            }
        })();
        outcome.unwrap_or_else(|error: Unreadable| {
            Some(format!(
                "The subscription meters could not be read: {}",
                error.message
            ))
        })
    }
}

/// Catch only the effect. The worker must send a completion even if it unwinds, since the
/// controller holds the channel open and waits for every step it started.
fn background<T>(effect: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(effect)).ok()
}

/// A background step that finished. None means the effect panicked.
enum Event {
    Prepared(usize, Option<std::io::Result<i32>>),
    Dispatched(PathBuf, Option<std::io::Result<i32>>),
    Archived(usize, PathBuf, Option<R<Value>>),
}

enum Quota {
    Ready,
    Renewed,
    Blocked,
}

/// What `launch` did with the row at the head of the queue.
enum Launched {
    /// The row left the queue, with the dispatch to start when it reserved one.
    Left(Option<Job>),
    /// The row stays for an active reservation to settle or for the plan's quota.
    Waits,
    /// Sign-in was renewed or a worker finished. Drain completions and recheck the row.
    Recheck(Option<Event>),
}

struct Job {
    attempt: PathBuf,
    args: Vec<OsString>,
    log: PathBuf,
}

/// A row's reservation (`None` when the cap allows none, or for an unbounded queue), beside the ledger it was
/// quoted from and the row's review comments.
struct Quote {
    budget: Option<Usd>,
    settled: Usd,
    outstanding: Vec<Option<Usd>>,
    items: usize,
}

struct AstraArchive {
    last_map: Option<usize>,
    evidence: Value,
}

struct Stop {
    state: &'static str,
    reason: String,
    code: u8,
}

fn exit(code: i32) -> u8 {
    u8::try_from(code)
        .ok()
        .filter(|code| *code != 0)
        .unwrap_or(1)
}

struct Controller<'e> {
    effects: &'e dyn Effects,
    root: PathBuf,
    directory: PathBuf,
    authorization: &'e Authorization,
    plan: Value,
    cap: Option<Usd>,
    gate: QuotaGate,
    grader: Grader,
    cli_version: String,
    client_path: OsString,
    workspaces: PathBuf,
    archives: PathBuf,
    groups: HashMap<Batch, Vec<Value>>,
    planned: HashMap<Batch, String>,
    context: Vec<OsString>,
    replacements: Vec<OsString>,
    plain_targets: BTreeSet<String>,
    rows: Vec<Object>,
    previous: Vec<Value>,
    invocation: Object,
    active: BTreeMap<PathBuf, usize>,
    queue: VecDeque<usize>,
    /// Rows whose latest attempt `grade prepare` is preparing, and rows whose latest attempt has its key.
    preparing: BTreeSet<usize>,
    prepared: HashSet<usize>,
    deterministic: HashSet<usize>,
    /// Settled sessions and prepared empty batches waiting for the coordinator to map them.
    unmapped: VecDeque<(usize, PathBuf)>,
    /// Mapped or blocked attempts waiting for their archive, and the number being archived.
    unarchived: VecDeque<(usize, PathBuf)>,
    archiving: usize,
    retries_per_batch: usize,
    max_retries: usize,
    astra_recovery: bool,
    astra_history_failed: bool,
    astra_archives: HashMap<PathBuf, AstraArchive>,
    astra_identities: HashMap<(&'static str, String), PathBuf>,
    /// How long launches wait for a person to renew an expiring Claude sign-in before the queue stops.
    sign_in_wait: Option<f64>,
    stopped: Option<Stop>,
    completed: usize,
}

/// Grade the queue the authorization pins; the exit code: 0 once every batch is mapped or the limit is reached,
/// 1 or a step's code after a failure, 2 after an error, 3 at the budget, 4 at the plan's quota,
/// and 5 when batches wait on blocked checks.
pub fn execute(effects: &dyn Effects, run: &Run) -> R<u8> {
    let mut controller = Controller::new(effects, run)?;
    controller.resume(run.limit, run.workers)?;
    controller.drive(run.limit, run.workers)
}

impl<'e> Controller<'e> {
    fn new(effects: &'e dyn Effects, run: &'e Run) -> R<Self> {
        let root = run.root.clone();
        let authorization = &run.authorization;
        let value = &authorization.value;
        let plan = read_json(&checked(&root, field(value, "sourcePlan")?)?)?;
        let execution = read_json(&checked(&root, field(value, "executionPlan")?)?)?;
        if optional(&plan, "contract").and_then(Value::as_str) != Some(CONTRACT) {
            return Err(
                "authorization pins a plan of another grading contract; plan the current queue again".into(),
            );
        }
        let cap = authorized_cap(value)?;
        check_astra_settings(value)?;
        let grader = Grader::of(value)?;
        let stop_percent = quota_stop_percent(value, QUOTA_STOP_PERCENT)?;
        if grader.kind() == Kind::Antigravity
            && (grader.effort != client::PRODUCTION_EFFORT
                || optional(value, "quotaStopPercent").is_none())
        {
            return Err(
                "Antigravity grading requires high effort and an explicit quotaStopPercent".into(),
            );
        }
        let expected = run.expected_cli_version.as_deref();
        let (retries_per_batch, max_retries) = if grader.model == client::ASTRA_63 {
            if expected.is_some_and(|version| version != client::ASTRA_63_CLI) {
                return Err(format!(
                    "{} requires Codex CLI {}",
                    grader.model,
                    client::ASTRA_63_CLI
                ));
            }
            let most = if pipeline_queue(&root, &run.directory, authorization)? {
                PIPELINE_WORKERS
            } else {
                1
            };
            if !(1..=most).contains(&run.workers) {
                return Err(if most == 1 {
                    format!(
                        "{} requires --workers 1 outside a grade-pipeline queue",
                        grader.model
                    )
                } else {
                    format!("{} requires --workers 1 to {most}", grader.model)
                });
            }
            (0, 0)
        } else {
            (
                optional_count(value, "transientRetriesPerBatch", RETRIES_PER_BATCH)?,
                optional_count(value, "maxTransientRetries", MAX_RETRIES)?,
            )
        };
        let astra_recovery = grader.model == client::ASTRA_63
            && optional_count(value, "astraRecoveryRetriesPerBatch", 0)? == 1;
        let sign_in_wait = match optional(value, "signInWaitSeconds") {
            None => None,
            Some(_) => Some(optional_count(value, "signInWaitSeconds", 0)? as f64),
        };
        let (cli_version, client_path) = pin_client(
            effects,
            &run.directory,
            grader.kind(),
            expected.or(grader.cli_version.as_deref()),
        )?;
        let clients = match grader.kind() {
            Kind::Pi => Vec::new(),
            kind => vec![Pinned {
                name: if kind == Kind::Antigravity {
                    "antigravity"
                } else {
                    kind.name()
                }
                .to_string(),
                path: run.directory.join("client-bin").join(kind.name()),
                version: cli_version.clone(),
            }],
        };
        let workspaces = planned_root(&root, text(&execution, "workspaceRoot")?)?;
        let archives = planned_root(&root, text(&execution, "archiveRoot")?)?;
        let mut groups: HashMap<Batch, Vec<Value>> = HashMap::new();
        for review in list(&plan, "reviews")? {
            groups
                .entry(batch_of(review)?)
                .or_default()
                .push(review.clone());
        }
        let mut planned = HashMap::new();
        let mut plan_order = Vec::new();
        let mut current = Vec::new();
        for batch in list(&plan, "batches")? {
            let key = batch_of(batch)?;
            if optional(batch, "state").and_then(Value::as_str) == Some("current") {
                current.push(key.clone());
            }
            planned.insert(key.clone(), text(batch, "inputFingerprint")?.to_string());
            plan_order.push(key);
        }
        let ordered = list(&execution, "order")?
            .iter()
            .map(batch_of)
            .collect::<R<Vec<_>>>()?;
        let unique: HashSet<&Batch> = ordered.iter().collect();
        let awaiting: HashSet<&Batch> = plan_order
            .iter()
            .filter(|key| !current.contains(key))
            .collect();
        if unique.len() != ordered.len() || unique != awaiting {
            return Err(
                "execution plan order must name every batch awaiting grading exactly once".into(),
            );
        }
        let fingerprints = input_fingerprints(effects, &plan_order, &current)?;
        let changed: Vec<String> = plan_order
            .iter()
            .filter(|key| fingerprints.get(*key) != planned.get(*key))
            .map(|(run, target)| format!("{run}/{target}"))
            .collect();
        if !changed.is_empty() {
            return Err(format!(
                "relevant inputs changed since the plan; plan and authorize the queue again: {}",
                changed.join(", ")
            ));
        }
        let mut context: Vec<OsString> = vec!["--root".into(), root.clone().into()];
        if let Some(reference) = optional(value, "claimEvidence") {
            context.extend(["--claim-evidence".into(), checked(&root, reference)?.into()]);
        }
        let mut plain_targets = BTreeSet::new();
        if optional(value, "plainCacheTargets").is_some() {
            field(value, "cacheReplacements")?;
            for target in list(value, "plainCacheTargets")? {
                let name = target.as_str().ok_or("expected a plain target name")?;
                if !plan_order.iter().any(|(_, t)| t == name)
                    || !plain_targets.insert(name.to_owned())
                {
                    return Err(format!("unknown or repeated plain cache target {name}"));
                }
            }
        }
        let mut replacements = Vec::new();
        if let Some(reference) = optional(value, "cacheReplacements") {
            replacements.extend([
                "--cache-replacements".into(),
                checked(&root, reference)?.into(),
            ]);
        }
        if let Some(cache) = optional(&execution, "cacheRoot") {
            let cache = cache.as_str().ok_or("field 'cacheRoot' is not a string")?;
            context.extend(["--cache-root".into(), planned_root(&root, cache)?.into()]);
        }
        let status = run.directory.join("status.json");
        let previous = if exists(&status)? {
            read_json(&status)?
        } else {
            Value::Object(Object::default())
        };
        let mut saved: HashMap<Batch, Object> = HashMap::new();
        for row in optional(&previous, "batches")
            .and_then(Value::as_array)
            .unwrap_or_default()
        {
            if let Some(object) = row.as_object() {
                saved.insert(batch_of(row)?, object.clone());
            }
        }
        if grader.model == client::ASTRA_63
            && (exists(&run.directory.join("astra-queue.json"))?
                || !reservations(&run.directory)?.is_empty())
            && (saved.len() != ordered.len() || ordered.iter().any(|key| !saved.contains_key(key)))
        {
            return Err(format!(
                "restore the complete Astra queue status before resuming: {}",
                shown(&status)
            ));
        }
        let rows = ordered
            .iter()
            .map(|key| {
                saved.remove(key).unwrap_or_else(|| {
                    [
                        ("run".to_string(), string(&key.0)),
                        ("target".to_string(), string(&key.1)),
                        (
                            "reviews".to_string(),
                            int(groups.get(key).map_or(0, Vec::len)),
                        ),
                        ("state".to_string(), string("pending")),
                    ]
                    .into_iter()
                    .collect()
                })
            })
            .collect();
        let invocation = [
            ("startedAt".to_string(), string(iso_now(effects.now()))),
            ("workers".to_string(), int(run.workers)),
            ("peakActive".to_string(), int(0)),
            ("cliVersion".to_string(), string(&cli_version)),
        ]
        .into_iter()
        .collect();
        Ok(Controller {
            effects,
            root,
            directory: run.directory.clone(),
            authorization,
            previous: optional(&previous, "invocations")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .to_vec(),
            plan,
            cap,
            gate: QuotaGate::new(clients, stop_percent, "grading session"),
            grader,
            cli_version,
            client_path,
            workspaces,
            archives,
            groups,
            planned,
            context,
            replacements,
            plain_targets,
            rows,
            invocation,
            active: BTreeMap::new(),
            queue: VecDeque::new(),
            preparing: BTreeSet::new(),
            prepared: HashSet::new(),
            deterministic: HashSet::new(),
            unmapped: VecDeque::new(),
            unarchived: VecDeque::new(),
            archiving: 0,
            retries_per_batch,
            max_retries,
            astra_recovery,
            astra_history_failed: false,
            astra_archives: HashMap::new(),
            astra_identities: HashMap::new(),
            sign_in_wait,
            stopped: None,
            completed: 0,
        })
    }

    fn row_text(&self, index: usize, key: &str) -> String {
        self.rows[index]
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    fn batch(&self, index: usize) -> Batch {
        (self.row_text(index, "run"), self.row_text(index, "target"))
    }

    fn label(&self, index: usize) -> String {
        let (run, target) = self.batch(index);
        format!("{run}/{target}")
    }

    fn set(&mut self, index: usize, key: &str, value: Value) {
        self.rows[index].insert(key.to_string(), value);
    }

    fn unset(&mut self, index: usize, key: &str) {
        self.rows[index] = self.rows[index]
            .iter()
            .filter(|(name, _)| *name != key)
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
    }

    fn relative(&self, attempt: &Path) -> R<String> {
        attempt.strip_prefix(&self.root).map(shown).map_err(|_| {
            format!(
                "{} is not inside the repository {}",
                shown(attempt),
                shown(&self.root)
            )
        })
    }

    fn batch_directory(&self, index: usize) -> PathBuf {
        let (run, target) = self.batch(index);
        self.directory
            .join("batches")
            .join(run_name(&run))
            .join(target)
    }

    fn latest_attempt(&self, index: usize) -> R<PathBuf> {
        let batch = self.batch_directory(index);
        let mut attempts = Vec::new();
        for path in entries(&batch)?.into_iter().filter(|path| is_attempt(path)) {
            let number = attempt_number(&path)
                .ok_or_else(|| format!("{} is not a numbered attempt", shown(&path)))?;
            attempts.push((number, path));
        }
        attempts.sort();
        Ok(attempts
            .pop()
            .map_or_else(|| batch.join("attempt-1"), |(_, path)| path))
    }

    /// `(settled upper charges, outstanding reservations)`; an unbounded reservation has no known amount. A
    /// reservation stays outstanding until a priced receipt or a zero-charge proof settles it; active attempts are
    /// still writing their receipts. A proof needs no possible provider call: a legacy receipt observing no model, or
    /// an intact workspace with no receipt and no `home`, which `grade dispatch` creates only after its last gate
    /// before the paid call.
    fn ledger(&self) -> R<(Usd, Vec<Option<Usd>>)> {
        if self.astra_history_failed {
            return Err("Astra reservation or evidence history is incomplete".into());
        }
        let mut settled = Usd::default();
        let mut outstanding = Vec::new();
        // A panicked worker may have left a session writing its receipt. Keep its
        // reservation just as for an active dispatch until the attempt is investigated.
        let panicked: HashSet<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.get("state").and_then(Value::as_str) == Some(DISPATCH_PANICKED))
            .filter_map(|(index, row)| {
                let name = Path::new(row.get("workspace")?.as_str()?).file_name()?;
                Some(self.batch_directory(index).join(name))
            })
            .collect();
        for reservation in reservations(&self.directory)? {
            let attempt = reservation
                .parent()
                .unwrap_or(&self.directory)
                .to_path_buf();
            let active = self.active.contains_key(&attempt) || panicked.contains(&attempt);
            let receipt = attempt.join("work/dispatch.json");
            let record = if !active && exists(&receipt)? {
                Some(read_json(&receipt)?)
            } else {
                None
            };
            let resolution = attempt.join("budget-resolution.json");
            let high = record
                .as_ref()
                .map(|record| field(record, "usage"))
                .transpose()?
                .and_then(|usage| optional(usage, "high"));
            if let Some(high) = high {
                settled = settled.plus(Usd::of(high)?);
            } else if !active && exists(&resolution)? {
                let proof = read_json(&resolution)?;
                for reference in list(&proof, "evidence")? {
                    checked(&self.root, reference)?;
                }
                let work = attempt.join("work");
                let started = match &record {
                    Some(record) => {
                        field(record, "models_observed")?.truthy()
                            || match optional(record, "provider_call_possible") {
                                Some(possible) => possible.truthy(),
                                None => {
                                    optional(record, "budget_policy").and_then(Value::as_str)
                                        == Some("codex-unbounded")
                                }
                            }
                    }
                    None => !work.is_dir() || exists(&work.join("home"))?,
                };
                let unverified = if self.grader.model == client::ASTRA_63 {
                    let directory = self.astra_archive(&attempt)?;
                    let history = self.astra_history(&attempt)?;
                    let refusal = format!("refused {}", digest(&reservation)?);
                    record.is_some()
                        || std::fs::read_to_string(history.join("preflight")).ok() != Some(refusal)
                        || self.astra_archives.contains_key(&attempt)
                        || exists(&directory.join("evidence.json"))?
                        || exists(&directory.join("evidence.tar.gz"))?
                } else {
                    false
                };
                if started
                    || unverified
                    || Usd::of(field(&proof, "chargeUpperUsd")?)? != Usd::default()
                {
                    return Err(format!("invalid zero-charge proof: {}", shown(&resolution)));
                }
            } else {
                let reserved = read_json(&reservation)?;
                outstanding.push(match field(&reserved, "maxBudgetUsd")? {
                    Value::Null => None,
                    budget => Some(Usd::of(budget)?),
                });
            }
        }
        Ok((settled, outstanding))
    }

    fn save(&mut self, state: &str, reason: Option<&str>) -> R<()> {
        let (state, reason) = match &self.stopped {
            Some(stop) => (stop.state, Some(stop.reason.as_str())),
            None => (state, reason),
        };
        let wall = (self.effects.elapsed() * 1000.0).round() / 1000.0;
        self.invocation
            .insert("wallSeconds".into(), Value::Float(wall));
        let authorization = &self.authorization.value;
        let grader = field(authorization, "grader")?;
        let mut invocations = self.previous.clone();
        invocations.push(Value::Object(self.invocation.clone()));
        let mut document: Object = [
            ("schemaVersion".to_string(), int(2)),
            ("state".to_string(), string(state)),
            ("reason".to_string(), reason.map_or(Value::Null, string)),
            (
                "budgetCapUsd".to_string(),
                field(authorization, "budgetCapUsd")?.clone(),
            ),
            ("model".to_string(), field(grader, "model")?.clone()),
            ("effort".to_string(), field(grader, "effort")?.clone()),
            ("plannedBatches".to_string(), int(self.rows.len())),
            (
                "plannedReviews".to_string(),
                int(list(&self.plan, "reviews")?.len()),
            ),
            (
                "batches".to_string(),
                Value::Array(self.rows.iter().cloned().map(Value::Object).collect()),
            ),
            ("invocations".to_string(), Value::Array(invocations)),
        ]
        .into_iter()
        .collect();
        let spending = match self.ledger() {
            Ok((settled, outstanding)) => {
                let unknown = outstanding.iter().filter(|amount| amount.is_none()).count();
                let spent = if unknown == 0 {
                    settled.json()
                } else {
                    document.insert("knownSpentUpperUsd".into(), settled.json());
                    Value::Null
                };
                [
                    spent,
                    reserved_total(&outstanding).map_or(Value::Null, Usd::json),
                    int(outstanding.len()),
                    int(unknown),
                ]
            }
            Err(_) => [Value::Null, Value::Null, Value::Null, Value::Null],
        };
        for (name, value) in [
            "spentUpperUsd",
            "reservedUsd",
            "outstandingReservations",
            "unknownReservations",
        ]
        .into_iter()
        .zip(spending)
        {
            document.insert(name.into(), value);
        }
        let temporary = self.directory.join("status.tmp");
        std::fs::write(&temporary, indented(&Value::Object(document)))
            .and_then(|()| std::fs::rename(&temporary, self.directory.join("status.json")))
            .map_err(|error| format!("cannot save the queue status: {error}"))
    }

    fn save_running(&mut self) -> R<()> {
        self.save("running", None)
    }

    /// The first stop stands, except that a quota stop yields to a later failure or exhausted cap.
    fn block(&mut self, state: &'static str, reason: String, code: u8) -> R<()> {
        if self
            .stopped
            .as_ref()
            .is_none_or(|stop| stop.state == QUOTA_STOPPED)
        {
            self.stopped = Some(Stop {
                state,
                reason,
                code,
            });
        }
        self.save_running()
    }

    /// Stops the queue as failed when `outcome` is an error.
    fn guarded<T>(&mut self, place: &str, outcome: R<T>) -> R<Option<T>> {
        match outcome {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                self.block("failed", format!("{place}: {error}"), 2)?;
                Ok(None)
            }
        }
    }

    fn quota(&mut self) -> Option<String> {
        if matches!(self.grader.model.as_str(), client::ASTRA_63 | client::NEON) {
            self.gate.reading = None;
        }
        let stop = self.gate.stop(self.effects, &self.client_path);
        if let Some(usage) = &self.gate.reading {
            self.invocation.insert("meters".into(), usage.clone());
        }
        stop.or_else(|| self.codex_sign_in_stop())
    }

    /// The reason the stored ChatGPT sign-in stops an Astra 6.3 launch. Every session copies that sign-in, and Codex
    /// renews a copy in the last five minutes before it expires, which uses up the refresh token the stored sign-in
    /// and the other copies share. A sign-in that outlasts the session keeps every copy from renewing.
    fn codex_sign_in_stop(&self) -> Option<String> {
        if self.grader.model != client::ASTRA_63 {
            return None;
        }
        let expires = match self
            .gate
            .reading
            .as_ref()
            .and_then(|usage| optional(usage, CODEX_EXPIRY))
        {
            Some(Value::Float(expires)) => *expires,
            _ => {
                return Some("cannot read when the stored ChatGPT sign-in expires".into());
            }
        };
        let needed = self.grader.timeout as f64 + subscription_meters::SIGN_IN_MARGIN_SECONDS;
        (expires - self.effects.now() <= needed).then(|| {
            format!(
                "the stored ChatGPT sign-in expires within {:.0} minutes; renew it with `CODEX_HOME=\"$HOME/.codex\" codex login` while no \
                 grading session runs",
                needed / 60.0
            )
        })
    }

    /// Whether the last reading stops launches only because the stored Claude sign-in is about to expire.
    fn only_the_sign_in_stops(&self) -> bool {
        let Some(reading) = &self.gate.reading else {
            return false;
        };
        let moment = self.effects.now();
        let mut renewed = reading.clone();
        if let Value::Object(object) = &mut renewed {
            object.insert("claude_sign_in_expires_at".into(), Value::Null);
        }
        subscription_meters::sign_in_expiring(reading, moment)
            && matches!(self.gate.verdict(&renewed, moment), Ok((None, _)))
    }

    /// With `signInWaitSeconds`, an expiring sign-in alone holds launches without stopping the queue.
    /// Once no session runs, check every five minutes until someone renews it or the wait runs out.
    fn within_quota(&mut self) -> R<Quota> {
        let Some(mut reason) = self.quota() else {
            return Ok(Quota::Ready);
        };
        let deadline = self.effects.elapsed() + self.sign_in_wait.unwrap_or_default();
        let mut announced = false;
        while self.only_the_sign_in_stops() {
            let remaining = deadline - self.effects.elapsed();
            if remaining <= 0.0 {
                break;
            }
            if !self.active.is_empty() || !self.unmapped.is_empty() {
                return Ok(Quota::Blocked);
            }
            if !announced {
                say(&format!(
                    "Waiting for a renewed Claude sign-in: {reason}; checking every 5 minutes"
                ));
                announced = true;
            }
            self.effects.sleep(SIGN_IN_POLL_SECONDS.min(remaining));
            if self.effects.elapsed() >= deadline {
                break;
            }
            match self.quota() {
                Some(stop) => reason = stop,
                None if self.effects.elapsed() < deadline => return Ok(Quota::Renewed),
                None => break,
            }
        }
        say(&format!("Stopped at the plan's quota: {reason}"));
        self.block(QUOTA_STOPPED, reason, 4)?;
        Ok(Quota::Blocked)
    }

    fn reviews(&self, index: usize) -> &[Value] {
        self.groups
            .get(&self.batch(index))
            .map_or(&[], Vec::as_slice)
    }

    fn check_inputs(&self, index: usize) -> R<()> {
        if let Some(reference) = optional(&self.authorization.value, "cacheReplacements") {
            checked(&self.root, reference)?;
        }
        for review in self.reviews(index) {
            checked(&self.root, field(review, "review")?)?;
            checked(&self.root, field(review, "record")?)?;
        }
        Ok(())
    }

    fn step(&self, args: Vec<OsString>, log: &Path) -> R<i32> {
        self.effects
            .step(&args, log, &self.client_path)
            .map_err(|error| {
                format!(
                    "cannot run bench-tools {}: {error}",
                    args[..2].join(OsStr::new(" ")).to_string_lossy()
                )
            })
    }

    /// Settle an ended session from its receipt: a good one waits to be mapped, and any other is retried or stops the
    /// queue.
    fn settle(&mut self, index: usize, attempt: &Path, code: i32) -> R<()> {
        let receipt = attempt.join("work/dispatch.json");
        let workspace = self.relative(attempt)?;
        let astra = self.grader.model == client::ASTRA_63;
        if astra && self.row_text(index, "reservedAttempt") != workspace {
            self.pin_astra_reservation(index, attempt)?;
        }
        self.set(index, "workspace", string(workspace));
        if code != 0 {
            say(&tail(&attempt.join("dispatch.log"), 1800));
        }
        if !exists(&receipt)? {
            self.set(index, "state", string("unsettled"));
            return self.block(
                "failed",
                format!(
                    "Reserved attempt has no receipt and is never dispatched again: {}",
                    shown(attempt)
                ),
                if code == 0 { 1 } else { exit(code) },
            );
        }
        let record = read_json(&receipt)?;
        if astra {
            self.pin_astra_dispatch(index, attempt, &record)?;
        }
        let recovery = astra.then(|| astra_failure(&record)).flatten();
        let failed = code != 0
            || !matches!(field(&record, "exit_code")?, Value::Int(digits) if digits == "0")
            || !field(&record, "verdicts_present")?.truthy()
            || field(&record, "audit_violations")?.truthy()
            || recovery.is_some()
            || (astra && optional(field(&record, "usage")?, "high").is_none());
        if failed {
            if astra {
                if let Some(kind) = recovery
                    && self.prior_astra_failures(attempt)?.is_empty()
                    && self.recover_astra(index, attempt, &record, kind)?
                {
                    return Ok(());
                }
                self.ensure_astra_archive(attempt)?;
            } else if self.retried(index, attempt, &record)? {
                return Ok(());
            }
            self.set(index, "state", string("dispatch-failed"));
            return self.block(
                "failed",
                format!("Paid attempt requires investigation: {}", shown(attempt)),
                if code == 0 { 1 } else { exit(code) },
            );
        }
        if let Some(cap) = self.cap {
            let (settled, outstanding) = self.ledger()?;
            let held = outstanding
                .iter()
                .copied()
                .collect::<Option<Vec<_>>>()
                .ok_or("an unbounded reservation is outstanding under a dollar cap")?;
            if settled.plus(sum(&held)) > cap {
                self.set(index, "state", string("budget-stopped"));
                return self.block(
                    "budget-stopped",
                    "Metered usage reached the total cap".into(),
                    3,
                );
            }
        }
        let identity = session_identity(attempt, &record)?;
        for (name, value) in &identity {
            let shared = self.rows.iter().enumerate().any(|(other, row)| {
                other != index
                    && row
                        .get(name)
                        .is_some_and(|seen| dumps(seen) == dumps(value))
            });
            if shared {
                return Err(format!(
                    "{name} {} is not unique to {}",
                    value.py_str(),
                    shown(attempt)
                ));
            }
        }
        for (name, value) in identity {
            self.set(index, name, value);
        }
        self.unmapped.push_back((index, attempt.to_path_buf()));
        Ok(())
    }

    /// Map the batch that has waited longest; false when none waits.
    fn map_next(&mut self) -> R<bool> {
        let Some((index, attempt)) = self.unmapped.pop_front() else {
            return Ok(false);
        };
        let outcome = if self.deterministic.contains(&index) {
            self.file_empty(index, &attempt)
        } else {
            let result = self.file(index, &attempt);
            if self.grader.model == client::ASTRA_63
                && (result.is_err() || self.row_text(index, "state") == "mapping-failed")
                // An archive made now would lack the evidence a restart still has to pin.
                && self.row_text(index, UNPINNED_MAP_LOG).is_empty()
                && let Err(error) = self.ensure_astra_archive(&attempt)
            {
                if let Some(stop) = self.stopped.as_mut() {
                    stop.reason.push('\n');
                    stop.reason.push_str(&error);
                }
                Err(match result {
                    Ok(()) => error,
                    Err(mapping) => format!("{mapping}\n{error}"),
                })
            } else {
                result
            }
        };
        let label = self.label(index);
        self.guarded(&label, outcome)?;
        Ok(true)
    }

    /// Map a settled session's verdicts.
    fn file(&mut self, index: usize, attempt: &Path) -> R<()> {
        let (run, target) = self.batch(index);
        let work = resolved(&attempt.join("work"))?;
        let receipt = attempt.join("work/dispatch.json");
        let record = read_json(&receipt)?;
        for (name, value) in session_identity(attempt, &record)? {
            if self.rows[index]
                .get(name)
                .is_none_or(|seen| dumps(seen) != dumps(&value))
            {
                return Err(format!("{name} changed before mapping {}", shown(attempt)));
            }
        }
        let spending = match self.ledger() {
            Ok((settled, outstanding)) if self.cap.is_none() => format!(
                "known priced usage ${settled}; {} unsettled sessions",
                outstanding.len()
            ),
            Ok((settled, _)) => format!("cumulative ${settled}"),
            // A different batch's incomplete reservation stops launches, not a paid worker's mapping.
            Err(_) if self.stopped.is_some() && self.grader.model == client::ASTRA_63 => {
                "queue total unknown".to_string()
            }
            Err(error) => return Err(error),
        };
        let astra = self.grader.model == client::ASTRA_63;
        let dispatch = digest(&receipt)?;
        let cost = field(field(&record, "usage")?, "high")?.clone();
        let map_log = if astra {
            let last = latest_map_log(attempt)?.map(|(number, _)| number).max(
                self.astra_archives
                    .get(attempt)
                    .and_then(|archive| archive.last_map),
            );
            match last {
                None => attempt.join("map.log"),
                Some(number) => {
                    let next = number.checked_add(1).ok_or("map retry number overflow")?;
                    attempt.join(format!("map.retry-{next}.log"))
                }
            }
        } else {
            unused_log(&attempt.join("map.log"))?
        };
        let code = self.step(
            vec![
                "grade".into(),
                "map".into(),
                "--root".into(),
                self.root.clone().into(),
                "--work".into(),
                work.clone().into(),
                "--key".into(),
                attempt.join("key.json").into(),
            ],
            &map_log,
        )?;
        let blocked = code == i32::from(crate::grade::BLOCKED_CHECK_EXIT);
        if code != 0 && !blocked {
            self.set(index, "state", string("mapping-failed"));
            say(&tail(&map_log, 2400));
            return self.block(
                "failed",
                format!("Mapping failed for {run}/{target}"),
                exit(code),
            );
        }
        if blocked {
            let refusals = std::fs::read_to_string(&map_log)
                .map_err(|error| format!("cannot read {}: {error}", shown(&map_log)))?;
            self.set(
                index,
                "blockedChecks",
                Value::Array(refusals.lines().map(string).collect()),
            );
        } else {
            self.set(index, "blockedChecks", Value::Array(Vec::new()));
        }
        let mut unpinned = None;
        if astra {
            let (pins, outcome) = map_evidence(attempt, &map_log);
            self.set(index, "mapEvidence", Value::Array(pins));
            // The grades are filed, so the row is saved as mapped and a restart pins the rest of its evidence.
            if let Err(error) = outcome {
                let name = Path::new(map_log.file_name().unwrap_or_default());
                self.set(index, UNPINNED_MAP_LOG, path_value(name));
                unpinned = Some(error);
            }
        }
        self.unset(index, "evidence");
        if unpinned.is_none() {
            self.unarchived.push_back((index, attempt.to_path_buf()));
        }
        if blocked {
            self.set(index, "blockedAttempt", string(self.relative(attempt)?));
        } else {
            self.set(index, "blockedAttempt", Value::Null);
        }
        let fingerprint = self
            .planned
            .get(&(run.clone(), target.clone()))
            .cloned()
            .unwrap_or_default();
        self.set(
            index,
            "state",
            string(if blocked { BLOCKED_CHECK } else { "mapped" }),
        );
        self.set(index, "inputFingerprint", string(fingerprint));
        self.set(index, "costUpperUsd", cost);
        self.set(index, "dispatchSha256", string(dispatch));
        self.completed += 1;
        self.save_running()?;
        if let Some(error) = unpinned {
            return Err(error);
        }
        let reviews = self.rows[index]
            .get("reviews")
            .map(Value::py_str)
            .unwrap_or_default();
        let disposition = if blocked {
            "Blocked check for"
        } else {
            "Mapped"
        };
        say(&format!(
            "{disposition} {run}/{target}; {reviews} reviews; {spending}"
        ));
        Ok(())
    }

    fn pin_astra_dispatch(&mut self, index: usize, attempt: &Path, record: &Value) -> R<()> {
        let hash = digest(&attempt.join("work/dispatch.json"))?;
        let pin = self.astra_history(attempt)?.join("dispatch.sha256");
        if !exists(&pin)? {
            publish_new(&pin, &hash)?;
        }
        self.set(index, "reservedDispatchSha256", string(hash));
        if let Err(error) = self.check_astra_identity(attempt, record) {
            self.ensure_astra_archive(attempt)?;
            return Err(error);
        }
        Ok(())
    }

    fn check_astra_identity(&mut self, attempt: &Path, record: &Value) -> R<()> {
        for (name, value) in session_identity(attempt, record)? {
            if !value.truthy() {
                continue;
            }
            let previous = self
                .astra_identities
                .entry((name, dumps(&value)))
                .or_insert_with(|| attempt.to_path_buf());
            if previous != attempt {
                return Err(format!("{name} reused from {}", shown(previous)));
            }
        }
        Ok(())
    }

    fn astra_archive(&self, attempt: &Path) -> R<PathBuf> {
        let relative = attempt
            .strip_prefix(self.directory.join("batches"))
            .map_err(|_| format!("attempt outside queue: {}", shown(attempt)))?;
        Ok(self.archives.join(relative))
    }

    fn check_astra_archive(&mut self, attempt: &Path, root: &Path, archived: &Path) -> R<()> {
        let reservation = attempt.join("reservation.json");
        let verify = |expected: &str| -> R<()> {
            if !exists(&reservation)? || digest(&reservation)? != expected {
                return Err(format!(
                    "missing or changed Astra reservation: {}",
                    shown(&reservation)
                ));
            }
            Ok(())
        };
        let pin = archived.join("reservation.json");
        if exists(&pin)? {
            verify(&digest(&pin)?)?;
        }
        let receipt = archived.join("evidence.json");
        if !exists(&receipt)? {
            if exists(&archived.join("evidence.tar.gz"))? {
                return Err(format!(
                    "archive without evidence receipt: {}",
                    shown(archived)
                ));
            }
            return Ok(());
        }
        let saved = read_json(&receipt)?;
        let mut paid = root != self.archives || exists(&reservation)?;
        let mut last = None;
        for file in list(&saved, "files")? {
            match text(file, "path")? {
                "reservation.json" => verify(text(file, "sha256")?)?,
                "work/dispatch.json" => paid = true,
                name => last = last.max(map_log_number(name)),
            }
        }
        if paid && !exists(&attempt.join("work/dispatch.json"))? {
            return Err(format!(
                "cannot verify prior Astra recovery: archived dispatch differs from queue history at {}",
                shown(&receipt)
            ));
        }
        if root != self.archives && !self.astra_archives.contains_key(attempt) {
            return Err(format!(
                "remap without original archive: {}",
                shown(archived)
            ));
        }
        let evidence = archive_snapshot(&self.root, attempt, root)?;
        if self
            .astra_archives
            .get(attempt)
            .is_none_or(|previous| previous.last_map < last)
        {
            self.astra_archives.insert(
                attempt.to_owned(),
                AstraArchive {
                    last_map: last,
                    evidence,
                },
            );
        }
        Ok(())
    }

    fn check_astra_reservations(&mut self) -> R<()> {
        let mut roots = vec![self.archives.clone()];
        for path in entries(&self.archives.join("remaps"))? {
            let Some(retry) = path
                .file_name()
                .and_then(OsStr::to_str)
                .and_then(|name| name.strip_prefix("retry-"))
            else {
                continue;
            };
            if !path.is_dir() || retry.parse::<usize>().is_err() {
                return Err(format!("invalid remap directory: {}", shown(&path)));
            }
            roots.push(path);
        }
        for index in 0..self.rows.len() {
            let batch = self.batch_directory(index);
            let mut attempts: Vec<_> = entries(&batch)?
                .into_iter()
                .filter(|path| is_attempt(path))
                .collect();
            attempts.sort_by_key(|path| attempt_number(path));
            for (position, attempt) in attempts.iter().enumerate() {
                if attempt != &batch.join(format!("attempt-{}", position + 1)) {
                    return Err(format!(
                        "missing or invalid Astra attempt before {}",
                        shown(attempt)
                    ));
                }
                let predecessor = position + 1 < attempts.len();
                let dispatched = exists(&attempt.join("work/dispatch.json"))?;
                if ((predecessor || dispatched) && !exists(&attempt.join("reservation.json"))?)
                    || (dispatched
                        && !exists(&self.astra_history(attempt)?.join("reservation.sha256"))?)
                {
                    return Err(format!(
                        "missing or changed Astra reservation: {}",
                        shown(attempt)
                    ));
                }
                if predecessor && !dispatched && !exists(&attempt.join("budget-resolution.json"))? {
                    return Err(format!(
                        "cannot verify prior Astra recovery: {}",
                        shown(attempt)
                    ));
                }
            }
            let (run, target) = self.batch(index);
            for root in &roots {
                let directory = root.join(run_name(&run)).join(&target);
                for archived in entries(&directory)?
                    .into_iter()
                    .filter(|path| is_attempt(path))
                {
                    let attempt = batch.join(archived.file_name().ok_or("missing attempt name")?);
                    self.check_astra_archive(&attempt, root, &archived)?;
                }
            }
        }
        Ok(())
    }

    fn verify_astra_mapping(&mut self, index: usize) -> R<()> {
        let key = match self.row_text(index, "state").as_str() {
            "mapped" => "workspace",
            BLOCKED_CHECK => "blockedAttempt",
            _ => return Ok(()),
        };
        let mapped = self.root.join(self.row_text(index, key));
        let paid = self.row_text(index, "assessor") != crate::grade::DETERMINISTIC_EMPTY;
        if paid
            && self.row_text(index, "dispatchSha256") != digest(&mapped.join("work/dispatch.json"))?
        {
            return Err(format!("changed mapped dispatch: {}", shown(&mapped)));
        }
        if !paid {
            if let Some(evidence) = self.rows[index].get("evidence") {
                let saved = read_json(&checked(&self.root, evidence)?)?;
                checked(&self.root, field(&saved, "archive")?)?;
            }
            return Ok(());
        }
        let unpinned = self.row_text(index, UNPINNED_MAP_LOG);
        if !unpinned.is_empty() {
            let (pins, outcome) = map_evidence(&mapped, &mapped.join(unpinned));
            outcome?;
            let saved = self.rows[index].get("mapEvidence");
            let kept = |saved: &Value| {
                pins.iter().any(|pin| {
                    text(pin, "path") == text(saved, "path")
                        && (optional(saved, "sha256").is_none() || pin.py_eq(saved))
                })
            };
            if !saved
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .all(kept)
            {
                return Err(format!(
                    "mapping evidence is missing or changed since the batch was mapped: {}",
                    shown(&mapped)
                ));
            }
            self.set(index, "mapEvidence", Value::Array(pins));
            self.unset(index, UNPINNED_MAP_LOG);
        }
        let pinned = self.rows[index].get("evidence");
        let expected = self.rows[index].get("mapEvidence");
        if let Some(archive) = self.astra_archives.get(&mapped) {
            let receipt = read_json(&checked(&self.root, &archive.evidence)?)?;
            if let Some(reference) = pinned {
                if !archive.evidence.py_eq(reference) {
                    return Err(format!("changed mapped archive: {}", shown(&mapped)));
                }
                return check_map_evidence(expected, &receipt);
            }
            if expected.is_some() && check_map_evidence(expected, &receipt).is_ok() {
                self.set(index, "evidence", archive.evidence.clone());
                return Ok(());
            }
        }
        if pinned.is_some() {
            return Err(format!("missing mapped archive: {}", shown(&mapped)));
        }
        let (_, name) = latest_map_log(&mapped)?
            .ok_or_else(|| format!("missing mapping log: {}", shown(&mapped)))?;
        let (local, outcome) = map_evidence(&mapped, &mapped.join(name));
        outcome?;
        if !expected.is_some_and(|pins| pins.py_eq(&Value::Array(local))) {
            return Err(format!(
                "cannot verify successful mapping: {}",
                shown(&mapped)
            ));
        }
        Ok(())
    }

    fn astra_history(&self, path: &Path) -> R<PathBuf> {
        let relative = path
            .strip_prefix(self.directory.join("batches"))
            .map_err(|_| format!("path outside queue: {}", shown(path)))?;
        Ok(self
            .archives
            .join(".astra-queues")
            .join(format!("{}.history", self.authorization.sha256))
            .join(relative))
    }

    fn previous_astra_dispatch(&self, index: usize, attempt: &Path) -> R<Option<Value>> {
        let mut previous = None;
        for path in entries(&self.batch_directory(index))? {
            let Some(number) = attempt_number(&path) else {
                continue;
            };
            if Some(number) < attempt_number(attempt)
                && exists(&path.join("work/dispatch.json"))?
                && previous.as_deref().and_then(attempt_number) < Some(number)
            {
                previous = Some(path);
            }
        }
        previous
            .map(|path| {
                let file = path.join("work/dispatch.json");
                Ok(Value::Object(
                    [
                        ("path".into(), string(self.relative(&file)?)),
                        ("sha256".into(), string(digest(&file)?)),
                    ]
                    .into_iter()
                    .collect(),
                ))
            })
            .transpose()
    }

    fn verify_astra_pins(&self, index: usize) -> R<()> {
        let batch = self.batch_directory(index);
        for history in entries(&self.astra_history(&batch)?)?
            .into_iter()
            .filter(|path| is_attempt(path))
        {
            let attempt = batch.join(history.file_name().ok_or("missing attempt name")?);
            for (name, source) in [
                ("reservation", "reservation.json"),
                ("dispatch", "work/dispatch.json"),
            ] {
                let pin = history.join(format!("{name}.sha256"));
                if name == "dispatch" && !exists(&pin)? {
                    continue;
                }
                let expected = std::fs::read_to_string(&pin)
                    .map_err(|error| format!("cannot read {}: {error}", shown(&pin)))?;
                let file = attempt.join(source);
                if !exists(&file)? || digest(&file)? != expected {
                    return Err(format!("missing or changed Astra {name}: {}", shown(&file)));
                }
            }
        }
        for attempt in entries(&batch)?.into_iter().filter(|path| is_attempt(path)) {
            let reservation = attempt.join("reservation.json");
            if exists(&reservation)?
                && let Some(previous) = optional(&read_json(&reservation)?, "previousDispatch")
            {
                checked(&self.root, previous)
                    .map_err(|error| format!("cannot verify previous Astra dispatch: {error}"))?;
            }
        }
        Ok(())
    }

    fn pin_astra_reservation(&mut self, index: usize, attempt: &Path) -> R<()> {
        let hash = digest(&attempt.join("reservation.json"))?;
        self.set(index, "reservedAttempt", string(self.relative(attempt)?));
        self.set(index, "reservationSha256", string(hash));
        self.unset(index, "reservedDispatchSha256");
        Ok(())
    }

    fn verify_last_astra_reservation(&self, index: usize) -> R<()> {
        // A prepared workspace can be newer than the last paid attempt.
        let reserved = self.row_text(index, "reservedAttempt");
        let attempt = if !reserved.is_empty() {
            self.root.join(reserved)
        } else if matches!(
            self.row_text(index, "state").as_str(),
            "dispatching" | "dispatch-failed" | "unsettled" | DISPATCH_PANICKED
        ) {
            self.root.join(self.row_text(index, "workspace"))
        } else {
            return Ok(());
        };
        let reservation = attempt.join("reservation.json");
        if attempt.parent() != Some(self.batch_directory(index).as_path())
            || attempt_number(&attempt).is_none()
            || !exists(&reservation)?
            || (self.rows[index].get("reservationSha256").is_some()
                && self.row_text(index, "reservationSha256") != digest(&reservation)?)
        {
            return Err(format!(
                "missing or changed Astra reservation: {}",
                shown(&attempt)
            ));
        }
        if let Some(expected) = self.rows[index].get("reservedDispatchSha256")
            && expected.as_str() != Some(digest(&attempt.join("work/dispatch.json"))?.as_str())
        {
            return Err(format!(
                "changed reserved Astra dispatch: {}",
                shown(&attempt)
            ));
        }
        Ok(())
    }

    fn verify_astra_history(&mut self) -> R<()> {
        if exists(
            &self
                .archives
                .join(".astra-queues")
                .join(&self.authorization.sha256),
        )? {
            self.bind_astra_queue()?;
        }
        self.check_astra_reservations()?;
        for index in 0..self.rows.len() {
            self.verify_astra_mapping(index)?;
            self.verify_last_astra_reservation(index)?;
            self.verify_astra_pins(index)?;
        }
        self.ledger()?;
        for index in 0..self.rows.len() {
            let attempt = self.latest_attempt(index)?;
            if attempt_number(&attempt) == Some(1) {
                continue;
            }
            self.reconcile_panicked_dispatch(index, &attempt)?;
            let last_reserved = if exists(&attempt.join("reservation.json"))? {
                attempt_number(&attempt)
            } else {
                attempt_number(&attempt).and_then(|number| number.checked_sub(1))
            };
            for (prior, kind) in self.prior_astra_failures(&attempt)? {
                if attempt_number(&prior) < last_reserved
                    && (!self.astra_recovery || !astra_retry_recorded(&prior, kind)?)
                {
                    return Err(format!(
                        "cannot verify prior Astra recovery: {}",
                        shown(&prior)
                    ));
                }
            }
            for prior in entries(&self.batch_directory(index))?
                .into_iter()
                .filter(|path| is_attempt(path))
            {
                if prior != attempt
                    && (!self.astra_archives.contains_key(&prior)
                        || astra_recovery_recorded(&prior)?)
                    && exists(&prior.join("work/dispatch.json"))?
                {
                    self.ensure_astra_archive(&prior)?;
                }
            }
        }
        Ok(())
    }

    fn bind_astra_queue(&self) -> R<()> {
        let claims = self.archives.join(".astra-queues");
        std::fs::create_dir_all(&claims)
            .map_err(|error| format!("cannot create {}: {error}", shown(&claims)))?;
        let claim = claims.join(&self.authorization.sha256);
        let local = self.directory.join("astra-queue.json");
        if !exists(&local)? {
            let identity: Object = [
                (
                    "directory".to_string(),
                    string(self.relative(&self.directory)?),
                ),
                ("id".to_string(), string(hex_id()?)),
            ]
            .into_iter()
            .collect();
            create_new(&local, &indented(&Value::Object(identity)))?;
        }
        let identity = read_json(&local)?;
        if !exists(&claim)? {
            create_new(&claim, &indented(&identity))?;
        }
        if text(&identity, "directory")? != self.relative(&self.directory)?
            || !read_json(&claim)?.py_eq(&identity)
        {
            return Err("Astra authorization already belongs to a different queue".into());
        }
        Ok(())
    }

    /// Once an operator opens `next` after a panicked dispatch, record what `settle` would have recorded for it.
    fn reconcile_panicked_dispatch(&mut self, index: usize, next: &Path) -> R<()> {
        let attempt = self.root.join(self.row_text(index, "workspace"));
        let receipt = attempt.join("work/dispatch.json");
        if self.row_text(index, "state") != DISPATCH_PANICKED
            || attempt_number(&attempt) >= attempt_number(next)
            || !exists(&receipt)?
        {
            return Ok(());
        }
        let record = read_json(&receipt)?;
        self.pin_astra_dispatch(index, &attempt, &record)?;
        if let Some(kind) = astra_failure(&record)
            && self.prior_astra_failures(&attempt)?.is_empty()
        {
            self.record_astra_recovery(&attempt, &record, kind)?;
        }
        Ok(())
    }

    fn recover_astra(
        &mut self,
        index: usize,
        attempt: &Path,
        record: &Value,
        kind: &str,
    ) -> R<bool> {
        if !self.record_astra_recovery(attempt, record, kind)? {
            return Ok(false);
        }
        say(&format!("Retrying {} ({kind})", self.label(index)));
        self.queue_replacement(index, attempt)?;
        Ok(true)
    }

    fn record_astra_recovery(&self, attempt: &Path, record: &Value, kind: &str) -> R<bool> {
        let eligible = self.astra_recovery
            && !field(record, "audit_violations")?.truthy()
            && !optional(record, "subagents").is_some_and(Value::truthy)
            && list(record, "models_observed")?
                .iter()
                .all(|model| model.as_str() == Some(client::ASTRA_63));
        if !eligible {
            return Ok(false);
        }
        let disposition = attempt.join("disposition.json");
        let receipt = attempt.join("work/dispatch.json");
        if !exists(&disposition)? {
            let pin = self.astra_evidence_pin(attempt)?;
            // Listed before the rollouts are checked, so the pin can't omit one that is lost in between.
            let files = if exists(&pin)? {
                None
            } else {
                let path = PyPath::new(pytext::os_bytes(attempt.as_os_str()));
                let files = grading_reports::attempt_inventory(&path)
                    .map_err(|failure| format!("{}: {}", shown(attempt), failure.line()))?;
                Some(files)
            };
            let rollouts = client::rollout_pins(&attempt.join("work"))?;
            if !optional(record, "rollouts").is_some_and(|saved| saved.py_eq(&rollouts)) {
                return Err(format!(
                    "the failed session's rollouts differ from its dispatch receipt; restore the originals in {}",
                    shown(attempt)
                ));
            }
            // The pin comes first, so no recorded recovery lacks one.
            if let Some(files) = files {
                publish_new(&pin, &files_digest(&files))?;
            }
            let decision: Object = [
                ("decision", string("retry")),
                ("kind", string(kind)),
                ("dispatchSha256", string(digest(&receipt)?)),
                ("at", string(iso_now(self.effects.now()))),
                ("by", string("bench-tools regrade run")),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect();
            create_new(&disposition, &indented(&Value::Object(decision)))?;
        }
        if !astra_retry_recorded(attempt, kind)? {
            return Ok(false);
        }
        self.ensure_astra_archive(attempt)?;
        Ok(true)
    }

    fn astra_evidence_pin(&self, attempt: &Path) -> R<PathBuf> {
        Ok(self.astra_history(attempt)?.join("evidence.sha256"))
    }

    fn ensure_astra_archive(&self, attempt: &Path) -> R<()> {
        let directory = self.astra_archive(attempt)?;
        let receipt = directory.join("evidence.json");
        let rebuilt = !exists(&receipt)?;
        let evidence = self.effects.archive(&self.root, attempt, &self.archives)?;
        let archived = read_json(&checked(&self.root, &evidence)?)?;
        checked(&self.root, field(&archived, "archive")?)?;
        if !astra_recovery_recorded(attempt)? {
            return Ok(());
        }
        let pin = self.astra_evidence_pin(attempt)?;
        let expected = exists(&pin)?
            .then(|| std::fs::read_to_string(&pin))
            .transpose()
            .map_err(|error| format!("cannot read {}: {error}", shown(&pin)))?;
        if Some(files_digest(list(&read_json(&receipt)?, "files")?)) != expected {
            if rebuilt {
                for name in ["evidence.json", "evidence.tar.gz"] {
                    let path = directory.join(name);
                    std::fs::remove_file(&path)
                        .map_err(|error| format!("cannot remove {}: {error}", shown(&path)))?;
                }
            }
            return Err(format!(
                "the recovery's evidence is incomplete or changed; restore the original archive at {} and its pin {}",
                shown(&directory),
                shown(&pin)
            ));
        }
        Ok(())
    }

    fn prior_astra_failures(&self, attempt: &Path) -> R<Vec<(PathBuf, &'static str)>> {
        let mut failures = Vec::new();
        for prior in entries(attempt.parent().ok_or("attempt has no batch directory")?)? {
            if attempt_number(&prior).is_none_or(|number| Some(number) >= attempt_number(attempt)) {
                continue;
            }
            let receipt = prior.join("work/dispatch.json");
            let kind = if exists(&receipt)? {
                astra_failure(&read_json(&receipt)?)
            } else {
                None
            };
            if retry_recorded(&prior)? {
                let kind = kind.ok_or_else(|| {
                    format!("cannot verify prior Astra recovery: {}", shown(&prior))
                })?;
                if !astra_retry_recorded(&prior, kind)? {
                    return Err(format!("changed Astra recovery receipt: {}", shown(&prior)));
                }
            }
            if let Some(kind) = kind {
                failures.push((prior, kind));
            }
        }
        Ok(failures)
    }

    fn check_astra_replacement(&self, index: usize, attempt: &Path) -> R<()> {
        if self.grader.model != client::ASTRA_63 || attempt_number(attempt) == Some(1) {
            return Ok(());
        }
        let failures = self.prior_astra_failures(attempt)?;
        let exhausted = || {
            format!(
                "no Astra recovery authorization remains for {}",
                shown(attempt)
            )
        };
        let recovery = match failures.as_slice() {
            [] => None,
            [(prior, kind)] if self.astra_recovery && astra_retry_recorded(prior, kind)? => {
                self.ensure_astra_archive(prior)?;
                Some(prior)
            }
            _ => return Err(exhausted()),
        };
        let mut latest: Option<PathBuf> = None;
        for path in entries(&self.batch_directory(index))? {
            let Some(number) = attempt_number(&path) else {
                continue;
            };
            if Some(number) >= attempt_number(attempt) || !exists(&path.join("reservation.json"))? {
                continue;
            }
            if !exists(&path.join("work/dispatch.json"))? {
                if !exists(&path.join("budget-resolution.json"))? {
                    return Err(exhausted());
                }
                self.ledger()?;
                continue;
            }
            if latest
                .as_deref()
                .and_then(attempt_number)
                .is_none_or(|previous| number > previous)
            {
                latest = Some(path);
            }
        }
        if let Some(latest) = latest
            && Some(&latest) != recovery
            && (self.row_text(index, "blockedAttempt") != self.relative(&latest)?
                || self.row_text(index, "dispatchSha256")
                    != digest(&latest.join("work/dispatch.json"))?)
        {
            return Err(exhausted());
        }
        Ok(())
    }

    /// Whether a failed session is one known to pass and gets its next attempt: the session exited with an error,
    /// left no verdicts and no access violation, and its output shows an overloaded or failing provider, a dropped
    /// connection or the plan's usage limit, within the authorization's retries. The failed attempt and its charge or
    /// reservation stay; its `disposition.json` records the evidence.
    fn retried(&mut self, index: usize, attempt: &Path, record: &Value) -> R<bool> {
        let disposition = attempt.join("disposition.json");
        if exists(&disposition)? {
            if !retry_recorded(attempt)? {
                return Ok(false);
            }
        } else {
            let errored =
                matches!(field(record, "exit_code")?, Value::Int(digits) if digits != "0");
            if !errored
                || field(record, "verdicts_present")?.truthy()
                || field(record, "audit_violations")?.truthy()
            {
                return Ok(false);
            }
            let work = resolved(&attempt.join("work"))?;
            let mut output = String::new();
            for name in ["stdout.txt", "stdout.jsonl", "stderr.txt"] {
                let path = work.join(name);
                if path.is_file() {
                    let read = std::fs::read(&path)
                        .map_err(|error| format!("cannot read {}: {error}", shown(&path)))?;
                    output += &transient::last_characters(&String::from_utf8_lossy(&read), 20_000);
                }
            }
            let Some((kind, evidence)) = transient::classify(&output) else {
                return Ok(false);
            };
            let (mut tried, mut total) = (0, 0);
            for reservation in reservations(&self.directory)? {
                let earlier = reservation.parent().unwrap_or(&self.directory);
                if retry_recorded(earlier)? {
                    total += 1;
                    tried += usize::from(earlier.parent() == attempt.parent());
                }
            }
            let label = format!(
                "{} {}",
                self.label(index),
                shown(Path::new(attempt.file_name().unwrap_or_default()))
            );
            if tried >= self.retries_per_batch || total >= self.max_retries {
                say(&format!(
                    "{label} failed ({kind}) and the retries are spent"
                ));
                return Ok(false);
            }
            let recorded: Object = [
                ("decision", "retry".to_string()),
                ("kind", kind.to_string()),
                ("evidence", transient::first_characters(&evidence, 600)),
                ("at", iso_now(self.effects.now())),
                ("by", "bench-tools regrade run".to_string()),
                (
                    "note",
                    "The failure is one known to pass; the batch gets its next attempt and this attempt's charge \
                     or reservation stays in the total."
                        .to_string(),
                ),
            ]
            .into_iter()
            .map(|(name, value)| (name.to_string(), string(value)))
            .collect();
            create_new(&disposition, &indented(&Value::Object(recorded)))?;
            if kind == transient::USAGE_LIMIT {
                self.gate.reading = None;
            }
            say(&format!(
                "Retrying {label} ({kind}): {}",
                transient::first_characters(&evidence, 200)
            ));
        }
        self.queue_replacement(index, attempt)?;
        Ok(true)
    }

    fn queue_replacement(&mut self, index: usize, attempt: &Path) -> R<()> {
        let number = attempt_number(attempt)
            .ok_or_else(|| format!("{} is not a numbered attempt", shown(attempt)))?;
        let next = attempt.with_file_name(format!("attempt-{}", number + 1));
        std::fs::create_dir_all(&next)
            .map_err(|error| format!("cannot create {}: {error}", shown(&next)))?;
        self.set(index, "state", string("pending"));
        self.prepared.remove(&index);
        self.queue.push_back(index);
        self.save_running()
    }

    /// Record an archive a background step made, once its receipt and archive still hash to their pins.
    fn archived(&mut self, index: usize, attempt: &Path, outcome: R<Value>) -> R<()> {
        let evidence = outcome?;
        let receipt = read_json(&checked(&self.root, &evidence)?)?;
        checked(&self.root, field(&receipt, "archive")?)?;
        if self.relative(attempt)? == self.row_text(index, "workspace") {
            check_map_evidence(self.rows[index].get("mapEvidence"), &receipt)?;
            self.set(index, "evidence", evidence);
        }
        self.save_running()
    }

    fn preflight(&mut self, workers: usize) -> R<()> {
        let mut runs: Vec<(String, bool, Vec<String>)> = Vec::new();
        for index in self.queue.clone() {
            self.check_inputs(index)?;
            if self.deterministic.contains(&index) {
                continue;
            }
            let (run, target) = self.batch(index);
            let plain = self.plain_targets.contains(&target);
            match runs
                .iter_mut()
                .find(|(name, p, _)| *name == run && *p == plain)
            {
                Some((_, _, targets)) => targets.push(target),
                None => runs.push((run, plain, vec![target])),
            }
        }
        // Each process loads the current inventory and may build a toolchain. Bound their
        // memory even when a larger host requests more concurrent grader sessions.
        let width = workers.clamp(1, MAX_PREFLIGHT_WORKERS);
        let total = runs
            .iter()
            .map(|(_, _, targets)| targets.len())
            .sum::<usize>();
        let per_step = total.div_ceil(width);
        let mut groups = Vec::new();
        for (run, plain, targets) in runs {
            let parts = targets.len().div_ceil(per_step);
            let mut split = vec![Vec::new(); parts];
            for (i, target) in targets.into_iter().enumerate() {
                split[i % parts].push(target);
            }
            for targets in split {
                groups.push((run.clone(), plain, targets));
            }
        }
        let logs = self.directory.join("preflight");
        std::fs::create_dir_all(&logs)
            .map_err(|error| format!("cannot create {}: {error}", shown(&logs)))?;
        let (next, failed) = (AtomicUsize::new(0), AtomicBool::new(false));
        let mut outcomes = std::thread::scope(|scope| {
            let controller = &*self;
            let work = || {
                let mut outcomes = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some((run, plain, targets)) = groups.get(index) else {
                        break;
                    };
                    let name = if width == 1 {
                        format!("{}.log", run_name(run))
                    } else {
                        format!("{index}-{}.log", run_name(run))
                    };
                    let outcome = unused_log(&logs.join(name))
                        .and_then(|log| controller.preflight_step(run, *plain, targets, &log));
                    if !matches!(outcome, Ok(0)) {
                        failed.store(true, Ordering::SeqCst);
                    }
                    outcomes.push((index, outcome));
                    if failed.load(Ordering::SeqCst) {
                        break;
                    }
                }
                outcomes
            };
            let slots: Vec<_> = (0..width).map(|_| scope.spawn(work)).collect();
            slots
                .into_iter()
                .flat_map(|slot| slot.join().unwrap())
                .collect::<Vec<_>>()
        });
        outcomes.sort_by_key(|(index, _)| *index);
        for (index, outcome) in outcomes {
            let code = outcome?;
            if code != 0 {
                return self.block(
                    "failed",
                    format!("Queue preflight failed for {}", groups[index].0),
                    exit(code),
                );
            }
        }
        Ok(())
    }

    fn preflight_step(&self, run: &str, plain: bool, targets: &[String], log: &Path) -> R<i32> {
        let scratch = self.workspaces.join(hex_id()?);
        let mut args: Vec<OsString> = vec![
            "grade".into(),
            "preflight".into(),
            "--run".into(),
            run.into(),
            "--work-root".into(),
            scratch.join("work").into(),
            "--key-root".into(),
            scratch.join("keys").into(),
            "--model".into(),
            self.grader.model.clone().into(),
            "--expected-cli-version".into(),
            self.cli_version.clone().into(),
            "--probe-cache".into(),
            self.directory.join("client-probe").into(),
        ];
        args.extend(self.context.iter().cloned());
        if !plain {
            args.extend(self.replacements.iter().cloned());
        }
        for target in targets {
            args.extend(["--target".into(), target.into()]);
        }
        if self.cap.is_none() {
            args.push("--allow-unbounded".into());
        }
        self.step(args, log)
    }

    /// What the cap allows the row now.
    fn quote(&self, index: usize) -> R<Quote> {
        let (settled, outstanding) = self.ledger()?;
        let mut items = 0;
        for review in self.reviews(index) {
            items += count(review, "items")?;
        }
        let budget = match self.cap {
            None => None,
            Some(cap) => {
                let held = outstanding
                    .iter()
                    .copied()
                    .collect::<Option<Vec<_>>>()
                    .ok_or("an unbounded reservation is outstanding under a dollar cap")?;
                let used = settled.plus(sum(&held)).plus(Usd::ONE.times(held.len()));
                allowance(cap, used, items)
            }
        };
        Ok(Quote {
            budget,
            settled,
            outstanding,
            items,
        })
    }

    /// False, with the queue stopped for its budget, when the cap allows a row no reservation.
    fn fundable(&mut self, budget: Option<Usd>, settled: Usd) -> R<bool> {
        let Some(cap) = self.cap.filter(|_| budget.is_none()) else {
            return Ok(true);
        };
        say(&format!(
            "Stopped at ${settled}: total authorization ${cap}"
        ));
        self.block(
            "budget-stopped",
            "Insufficient reserved budget for another batch".into(),
            3,
        )?;
        Ok(false)
    }

    fn workspace(&self, attempt: &Path) -> R<PathBuf> {
        let pointer = attempt.join("work");
        if !exists(&pointer)? && !pointer.is_symlink() {
            std::os::unix::fs::symlink(self.workspaces.join(hex_id()?), &pointer)
                .map_err(|error| format!("cannot create {}: {error}", shown(&pointer)))?;
        }
        resolved(&pointer)
    }

    fn dispatch_arguments(&self, work: &Path, key: &Path, budget: Option<Usd>) -> R<Vec<OsString>> {
        let mut args: Vec<OsString> = vec![
            "grade".into(),
            "dispatch".into(),
            "--work".into(),
            work.into(),
            "--key".into(),
            key.into(),
            "--model".into(),
            self.grader.model.clone().into(),
            "--effort".into(),
            self.grader.effort.clone().into(),
            "--expected-cli-version".into(),
            self.cli_version.clone().into(),
        ];
        match budget {
            None if self.grader.kind().unbounded_policy().is_none() => {
                return Err("unbounded dispatch requires a Codex, Antigravity or Pi grader".into());
            }
            None => args.push("--allow-unbounded".into()),
            Some(budget) => args.extend(["--max-budget-usd".into(), budget.cents().into()]),
        }
        args.extend(["--timeout".into(), self.grader.timeout.to_string().into()]);
        if let Some(timeout) = self.grader.inactivity_timeout {
            args.extend(["--inactivity-timeout".into(), timeout.to_string().into()]);
        }
        args.extend([
            "--probe-cache".into(),
            self.directory.join("client-probe").into(),
        ]);
        Ok(args)
    }

    /// The `grade prepare` step the row's latest attempt still needs, once its workspace pointer exists; `None` when
    /// the attempt already has its key.
    fn stage(&mut self, index: usize) -> R<Option<Job>> {
        let (run, target) = self.batch(index);
        self.check_inputs(index)?;
        let attempt = self.latest_attempt(index)?;
        self.check_astra_replacement(index, &attempt)?;
        std::fs::create_dir_all(&attempt)
            .map_err(|error| format!("cannot create {}: {error}", shown(&attempt)))?;
        let work = self.workspace(&attempt)?;
        let key = attempt.join("key.json");
        let workspace = self.relative(&attempt)?;
        self.set(index, "workspace", string(workspace));
        if exists(&key)? {
            self.prepared.insert(index);
            return Ok(None);
        }
        let plain = self.plain_targets.contains(&target);
        let step = if self.deterministic.contains(&index) {
            "prepare-empty"
        } else {
            "prepare"
        };
        let mut args: Vec<OsString> = vec![
            "grade".into(),
            step.into(),
            "--run".into(),
            run.into(),
            "--target".into(),
            target.into(),
            "--work".into(),
            work.into(),
            "--key".into(),
            key.into(),
        ];
        args.extend(self.context.iter().cloned());
        if !plain {
            args.extend(self.replacements.iter().cloned());
        }
        Ok(Some(Job {
            log: attempt.join("prepare.log"),
            attempt,
            args,
        }))
    }

    /// Settle a background `grade prepare`; a failed one stops new launches.
    fn prepared_with(&mut self, index: usize, code: std::io::Result<i32>) -> R<()> {
        self.preparing.remove(&index);
        let code =
            code.map_err(|error| format!("cannot run bench-tools grade prepare: {error}"))?;
        if code != 0 {
            let label = self.label(index);
            self.set(index, "state", string("prepare-failed"));
            return self.block("failed", format!("Prepare failed for {label}"), exit(code));
        }
        self.prepared.insert(index);
        Ok(())
    }

    /// Reserve the dispatch of a row whose latest attempt is prepared.
    fn launch(&mut self, index: usize, events: &mpsc::Receiver<Event>) -> R<Launched> {
        let Quote {
            budget,
            settled,
            outstanding,
            items,
        } = self.quote(index)?;
        if self.cap.is_some()
            && !self.active.is_empty()
            && budget.is_none_or(|budget| budget < desired(items))
        {
            return Ok(Launched::Waits);
        }
        if !self.fundable(budget, settled)? {
            return Ok(Launched::Left(None));
        }
        match self.within_quota()? {
            Quota::Ready => {}
            Quota::Blocked => return Ok(Launched::Waits),
            Quota::Renewed => return Ok(Launched::Recheck(None)),
        }
        let (run, target) = self.batch(index);
        self.check_inputs(index)?;
        let attempt = self.latest_attempt(index)?;
        let work = resolved(&attempt.join("work"))?;
        let key = attempt.join("key.json");
        let prepared = read_json(&key)?;
        if optional(&prepared, "input_fingerprint").and_then(Value::as_str)
            != self.planned.get(&(run, target)).map(String::as_str)
        {
            return Err(format!(
                "prepared inputs differ from the authorized plan: {}",
                shown(&attempt)
            ));
        }
        if !self.plain_targets.contains(&self.batch(index).1)
            && let Some(reference) = optional(&self.authorization.value, "cacheReplacements")
        {
            checked(&self.root, reference)?;
            let consumed = ["runner_deviation", "provisioning", "manifest", "sha256"]
                .iter()
                .try_fold(&prepared, |value, key| optional(value, key))
                .and_then(Value::as_str);
            if consumed != Some(text(reference, "sha256")?) {
                return Err(format!(
                    "prepared cache replacement differs from authorization: {}",
                    shown(&attempt)
                ));
            }
        }
        let mut args = self.dispatch_arguments(&work, &key, budget)?;
        if digest(&self.authorization.path)? != self.authorization.sha256 {
            return Err("authorization changed before reservation".into());
        }
        let reserved_before = reserved_total(&outstanding);
        let mut reservation: Object = [
            (
                "maxBudgetUsd".to_string(),
                budget.map_or(Value::Null, Usd::json),
            ),
            (
                "spentBeforeUpperUsd".to_string(),
                reserved_before.map_or(Value::Null, |_| settled.json()),
            ),
            (
                "reservedBeforeUsd".to_string(),
                reserved_before.map_or(Value::Null, Usd::json),
            ),
            (
                "authorizationSha256".to_string(),
                string(&self.authorization.sha256),
            ),
        ]
        .into_iter()
        .collect();
        // A worker may have finished during the meter or input checks. A successful
        // preparation only readies another row, so it needn't cost another meter read.
        for event in events.try_iter() {
            if !matches!(event, Event::Prepared(_, Some(Ok(0)))) {
                return Ok(Launched::Recheck(Some(event)));
            }
            self.finish(event)?;
        }
        if reserved_before.is_none() {
            reservation.insert("knownSpentBeforeUpperUsd".into(), settled.json());
        }
        if self.grader.model == client::ASTRA_63 {
            reservation.insert("model".into(), string(&self.grader.model));
            reservation.insert("effort".into(), string(&self.grader.effort));
            reservation.insert("reservationId".into(), string(hex_id()?));
            let history = self.astra_history(&attempt)?;
            args.extend(["--astra-queue-history".into(), history.into()]);
            if let Some(previous) = self.previous_astra_dispatch(index, &attempt)? {
                reservation.insert("previousDispatch".into(), previous);
            }
        }
        let reservation = dumps(&Value::Object(reservation));
        if self.grader.model == client::ASTRA_63 {
            if !exists(&self.directory.join("status.json"))? {
                self.save_running()?;
            }
            self.bind_astra_queue()?;
            let archive = self.astra_archive(&attempt)?;
            self.astra_history_failed = true;
            if self.astra_archives.contains_key(&attempt)
                || exists(&archive.join("evidence.tar.gz"))?
                || exists(&archive.join("evidence.json"))?
            {
                return Err(format!("attempt already archived: {}", shown(&attempt)));
            }
            std::fs::create_dir_all(&archive)
                .map_err(|error| format!("cannot create {}: {error}", shown(&archive)))?;
            publish_new(&archive.join("reservation.json"), &reservation)?;
            let history = self.astra_history(&attempt)?;
            std::fs::create_dir_all(&history)
                .map_err(|error| format!("cannot create {}: {error}", shown(&history)))?;
            publish_new(
                &history.join("reservation.sha256"),
                &sha256::hex_digest(reservation.as_bytes()),
            )?;
            publish_new(&attempt.join("reservation.json"), &reservation)?;
            self.pin_astra_reservation(index, &attempt)?;
        } else {
            create_new(&attempt.join("reservation.json"), &reservation)?;
        }
        self.astra_history_failed = false;
        self.set(index, "state", string("dispatching"));
        self.active.insert(attempt.clone(), index);
        let peak = self
            .invocation
            .get("peakActive")
            .map(Value::py_str)
            .and_then(|peak| peak.parse::<usize>().ok())
            .unwrap_or(0)
            .max(self.active.len());
        self.invocation.insert("peakActive".into(), int(peak));
        self.save_running()?;
        Ok(Launched::Left(Some(Job {
            log: attempt.join("dispatch.log"),
            attempt,
            args,
        })))
    }

    /// File a prepared empty batch's deterministic verdicts: no reservation, quota reading or session.
    fn file_empty(&mut self, index: usize, attempt: &Path) -> R<()> {
        let (run, target) = self.batch(index);
        self.check_inputs(index)?;
        let work = resolved(&attempt.join("work"))?;
        let key = attempt.join("key.json");
        let fingerprint = self
            .planned
            .get(&(run.clone(), target.clone()))
            .cloned()
            .unwrap_or_default();
        if optional(&read_json(&key)?, "input_fingerprint").and_then(Value::as_str)
            != Some(fingerprint.as_str())
        {
            return Err(format!(
                "prepared inputs differ from the authorized plan: {}",
                shown(attempt)
            ));
        }
        let map_log = unused_log(&attempt.join("map.log"))?;
        let code = self.step(
            vec![
                "grade".into(),
                "map-empty".into(),
                "--root".into(),
                self.root.clone().into(),
                "--work".into(),
                work.into(),
                "--key".into(),
                key.into(),
            ],
            &map_log,
        )?;
        if code != 0 {
            self.set(index, "state", string("mapping-failed"));
            say(&tail(&map_log, 2400));
            return self.block(
                "failed",
                format!("Mapping failed for {run}/{target}"),
                exit(code),
            );
        }
        self.set(index, "blockedChecks", Value::Array(Vec::new()));
        self.set(index, "blockedAttempt", Value::Null);
        self.set(index, "assessor", string(crate::grade::DETERMINISTIC_EMPTY));
        self.set(index, "state", string("mapped"));
        self.set(index, "inputFingerprint", string(fingerprint));
        self.unset(index, "evidence");
        self.unarchived.push_back((index, attempt.to_path_buf()));
        self.completed += 1;
        self.save_running()?;
        say(&format!(
            "Mapped {run}/{target} without a grader: every review is admitted, parsed and empty"
        ));
        Ok(())
    }

    fn limited(&self, limit: Option<usize>, extra: usize) -> bool {
        limit.is_some_and(|limit| limit > 0 && self.completed + extra >= limit)
    }

    /// Settle every reserved attempt a stopped run left and queue every row with no reservation.
    fn resume(&mut self, limit: Option<usize>, workers: usize) -> R<()> {
        if self.grader.model == client::ASTRA_63
            && let Err(error) = self.verify_astra_history()
        {
            self.astra_history_failed = true;
            return self.block("failed", error, 2);
        }
        for reservation in reservations(&self.directory)? {
            let saved = read_json(&reservation)?;
            if self.grader.model == client::ASTRA_63 {
                let attempt = reservation
                    .parent()
                    .ok_or("missing reservation directory")?;
                let receipt = attempt.join("work/dispatch.json");
                if exists(&receipt)?
                    && let Err(error) = self.check_astra_identity(attempt, &read_json(&receipt)?)
                {
                    return self.block("failed", error, 2);
                }
            }
            if text(&saved, "authorizationSha256")? != self.authorization.sha256 {
                return Err(format!(
                    "reserved attempt authorization changed: {}",
                    shown(&reservation)
                ));
            }
        }
        for index in 0..self.rows.len() {
            if self.rows[index].get("evidence").is_some() {
                continue;
            }
            let field = match self.row_text(index, "state").as_str() {
                BLOCKED_CHECK => "blockedAttempt",
                "mapped" => "workspace",
                _ => continue,
            };
            let attempt = self.root.join(self.row_text(index, field));
            self.unarchived.push_back((index, attempt));
        }
        if !self.unarchived.is_empty() {
            self.run_steps(None, 0)?;
            if self.stopped.is_some() {
                return Ok(());
            }
        }
        for index in 0..self.rows.len() {
            if self.row_text(index, "state") == "mapped"
                || (self.row_text(index, "state") == BLOCKED_CHECK
                    && self.row_text(index, "blockedAttempt")
                        == self.relative(&self.latest_attempt(index)?)?)
            {
                continue;
            }
            let attempt = self.latest_attempt(index)?;
            if self.row_text(index, "state") == DISPATCH_PANICKED {
                let previous = attempt_number(Path::new(&self.row_text(index, "workspace")))
                    .ok_or_else(|| {
                        format!("{}: missing panicked attempt number", self.label(index))
                    })?;
                if attempt_number(&attempt).is_none_or(|latest| latest <= previous) {
                    self.block(
                        "failed",
                        format!(
                            "{}: dispatch panicked, investigate {}",
                            self.label(index),
                            shown(&attempt)
                        ),
                        1,
                    )?;
                    continue;
                }
                // An operator opened the next attempt. Account for the previous
                // reservation normally before quoting a budget for its replacement.
                self.set(index, "state", string("pending"));
            }
            if !exists(&attempt.join("reservation.json"))? {
                self.queue.push_back(index);
            } else if !self.limited(limit, 0) {
                let outcome = self.settle(index, &attempt, 0);
                let label = self.label(index);
                self.guarded(&label, outcome)?;
                self.map_next()?;
            }
        }
        if self.queue.is_empty() || self.stopped.is_some() || self.limited(limit, 0) {
            return Ok(());
        }
        for &index in &self.queue {
            if eligible_for_empty(&self.root, self.reviews(index).iter()) {
                self.deterministic.insert(index);
            }
        }
        let Some(&first_paid) = self
            .queue
            .iter()
            .find(|index| !self.deterministic.contains(*index))
        else {
            return Ok(());
        };
        let quoted = self.quote(first_paid);
        let funded = match quoted {
            Ok(quote) => self.fundable(quote.budget, quote.settled),
            Err(error) => Err(error),
        };
        if self.guarded("Queue budget", funded)? == Some(true)
            && !matches!(self.within_quota()?, Quota::Blocked)
        {
            let started = self.effects.elapsed();
            let outcome = self.preflight(workers);
            let seconds = self.effects.elapsed() - started;
            self.invocation.insert(
                "preflightSeconds".into(),
                Value::Float((seconds * 1000.0).round() / 1000.0),
            );
            self.guarded("Queue preflight", outcome)?;
        }
        Ok(())
    }

    /// Batches whose session runs or that wait to be mapped.
    fn unfinished(&self) -> usize {
        self.active.len() + self.unmapped.len()
    }

    /// Stage the rows at the head of the queue, as many as `workers` and the limit allow, so each has a prepared
    /// workspace waiting when a dispatch slot frees; idle grader slots may prepare their first workspaces together.
    /// Batches waiting to be mapped still hold a workspace, so they leave less room ahead and at most twice
    /// `workers` exist.
    fn prefetch(&mut self, limit: Option<usize>, workers: usize) -> R<Vec<(usize, Job)>> {
        let unfinished = self.unfinished();
        let room = match limit.filter(|limit| *limit > 0) {
            Some(limit) => limit.saturating_sub(self.completed + unfinished),
            None => usize::MAX,
        };
        let idle = workers
            .min(MAX_PREFLIGHT_WORKERS)
            .saturating_sub(unfinished + self.prepared.len());
        let prepare_width = BACKGROUND_STEPS.max(idle);
        let room = room.min(workers.saturating_mul(2).saturating_sub(unfinished));
        let ahead: Vec<usize> = self.queue.iter().copied().take(workers.min(room)).collect();
        let mut jobs = Vec::new();
        for index in ahead {
            if self.stopped.is_some() || self.preparing.len() >= prepare_width {
                break;
            }
            if self.preparing.contains(&index) || self.prepared.contains(&index) {
                continue;
            }
            let outcome = self.stage(index);
            let label = self.label(index);
            if let Some(Some(job)) = self.guarded(&label, outcome)? {
                self.preparing.insert(index);
                jobs.push((index, job));
            }
        }
        Ok(jobs)
    }

    /// Return each reserved dispatch immediately so the coordinator starts it before
    /// checking the next row, which may surface a worker failure.
    fn next_dispatch(
        &mut self,
        limit: Option<usize>,
        workers: usize,
        events: &mpsc::Receiver<Event>,
    ) -> R<Option<Job>> {
        while let Some(&index) = self.queue.front() {
            if self.stopped.is_some()
                || self.limited(limit, self.unfinished())
                || !self.prepared.contains(&index)
            {
                break;
            }
            if self.deterministic.contains(&index) {
                self.queue.pop_front();
                self.prepared.remove(&index);
                let attempt = self.latest_attempt(index)?;
                self.unmapped.push_back((index, attempt));
                continue;
            }
            if self.active.len() >= workers || workers == 1 && !self.unmapped.is_empty() {
                break;
            }
            let outcome = self.launch(index, events);
            let label = self.label(index);
            match self.guarded(&label, outcome)? {
                Some(Launched::Waits) => break,
                Some(Launched::Recheck(first)) => self.finish_ready(first, events)?,
                Some(Launched::Left(job)) => {
                    self.queue.pop_front();
                    self.prepared.remove(&index);
                    return Ok(job);
                }
                None => {
                    self.queue.pop_front();
                }
            }
        }
        Ok(None)
    }

    fn panicked(&mut self, index: usize, step: &str) -> R<()> {
        let reason = format!("{}: {step} panicked", self.label(index));
        let _ = writeln!(std::io::stderr(), "regrading stopped: {reason}");
        self.block("failed", reason, 2)
    }

    fn finish(&mut self, event: Event) -> R<()> {
        match event {
            Event::Prepared(index, code) => {
                let Some(code) = code else {
                    self.preparing.remove(&index);
                    self.set(index, "state", string("prepare-failed"));
                    return self.panicked(index, "prepare");
                };
                let outcome = self.prepared_with(index, code);
                let label = self.label(index);
                self.guarded(&label, outcome)?;
            }
            Event::Dispatched(attempt, code) => {
                let Some(index) = self.active.remove(&attempt) else {
                    return Ok(());
                };
                let Some(code) = code else {
                    self.set(index, "state", string(DISPATCH_PANICKED));
                    return self.panicked(index, "dispatch");
                };
                let outcome = code
                    .map_err(|error| format!("dispatch did not run: {error}"))
                    .and_then(|code| self.settle(index, &attempt, code));
                let label = self.label(index);
                self.guarded(&label, outcome)?;
            }
            Event::Archived(index, attempt, evidence) => {
                self.archiving -= 1;
                let Some(evidence) = evidence else {
                    return self.panicked(index, "archive");
                };
                let outcome = self.archived(index, &attempt, evidence);
                let label = self.label(index);
                self.guarded(&label, outcome)?;
            }
        }
        Ok(())
    }

    fn finish_ready(&mut self, first: Option<Event>, events: &mpsc::Receiver<Event>) -> R<()> {
        for event in first.into_iter().chain(events.try_iter()) {
            self.finish(event)?;
        }
        Ok(())
    }

    /// Run the queue: the coordinator alone reserves, maps and writes status, while background threads prepare the
    /// next batches, run the reserved dispatches and archive mapped attempts. It maps one batch at a time, and between
    /// mappings it handles every finished step and refills the free slots. It returns once nothing is left in flight,
    /// so every archive has been made and checked.
    fn run_steps(&mut self, limit: Option<usize>, workers: usize) -> R<()> {
        let effects = self.effects;
        let (sender, events) = mpsc::channel::<Event>();
        std::thread::scope(|scope| -> R<()> {
            let mut first = None;
            loop {
                loop {
                    self.finish_ready(first.take(), &events)?;
                    for (index, job) in self.prefetch(limit, workers)? {
                        let (sender, path) = (sender.clone(), self.client_path.clone());
                        scope.spawn(move || {
                            let code = background(|| effects.step(&job.args, &job.log, &path));
                            let _ = sender.send(Event::Prepared(index, code));
                        });
                    }
                    let Some(job) = self.next_dispatch(limit, workers, &events)? else {
                        break;
                    };
                    let (sender, path) = (sender.clone(), self.client_path.clone());
                    scope.spawn(move || {
                        let code = background(|| effects.step(&job.args, &job.log, &path));
                        let _ = sender.send(Event::Dispatched(job.attempt, code));
                    });
                }
                while self.archiving < BACKGROUND_STEPS
                    && let Some((index, attempt)) = self.unarchived.pop_front()
                {
                    self.archiving += 1;
                    let sender = sender.clone();
                    let (root, archives) = (self.root.clone(), self.archives.clone());
                    scope.spawn(move || {
                        let evidence = background(|| effects.archive(&root, &attempt, &archives));
                        let _ = sender.send(Event::Archived(index, attempt, evidence));
                    });
                }
                if let Ok(event) = events.try_recv() {
                    first = Some(event);
                } else if !self.map_next()? {
                    if self.active.is_empty() && self.preparing.is_empty() && self.archiving == 0 {
                        return Ok(());
                    }
                    first = Some(events.recv().map_err(|error| error.to_string())?);
                }
            }
        })
    }

    fn drive(&mut self, limit: Option<usize>, workers: usize) -> R<u8> {
        self.run_steps(limit, workers)?;
        if let Some(code) = self.stopped.as_ref().map(|stop| stop.code) {
            self.save_running()?;
            return Ok(code);
        }
        if self
            .rows
            .iter()
            .any(|row| row.get("state").and_then(Value::as_str) == Some(BLOCKED_CHECK))
        {
            self.save(
                BLOCKED_CHECK,
                Some("Batches await access or the user's ruling on blocked checks"),
            )?;
            return Ok(crate::grade::BLOCKED_CHECK_EXIT);
        }
        if self.limited(limit, 0) {
            self.save("limited", Some("Requested batch limit reached"))?;
            return Ok(0);
        }
        self.save("mapped", Some("Awaiting the declared evaluator audit"))?;
        Ok(0)
    }
}

fn session_identity(attempt: &Path, record: &Value) -> R<[(&'static str, Value); 2]> {
    let context = read_json(&attempt.join("work/clean-context.json"))?;
    Ok([
        ("sessionId", field(record, "session_id")?.clone()),
        ("contextId", field(&context, "context_id")?.clone()),
    ])
}

/// Whether `attempt` holds a `disposition.json` that gave its batch another attempt.
fn retry_recorded(attempt: &Path) -> R<bool> {
    let path = attempt.join("disposition.json");
    Ok(exists(&path)?
        && optional(&read_json(&path)?, "decision").and_then(Value::as_str) == Some("retry"))
}

fn astra_failure(record: &Value) -> Option<&'static str> {
    if optional(record, "termination").and_then(Value::as_str) == Some("signal") {
        None
    } else if optional(record, "malformed_verdict_edit").is_some_and(Value::truthy) {
        Some(astra::MALFORMED_EDIT)
    } else if optional(record, "termination").and_then(Value::as_str) == Some(astra::INACTIVITY) {
        Some(astra::INACTIVITY)
    } else {
        None
    }
}

fn astra_recovery_recorded(attempt: &Path) -> R<bool> {
    Ok(retry_recorded(attempt)?
        && astra_failure(&read_json(&attempt.join("work/dispatch.json"))?).is_some())
}

fn astra_retry_recorded(attempt: &Path, kind: &str) -> R<bool> {
    let path = attempt.join("disposition.json");
    if !exists(&path)? {
        return Ok(false);
    }
    let disposition = read_json(&path)?;
    let saved = |name| optional(&disposition, name).and_then(Value::as_str);
    Ok(saved("decision") == Some("retry")
        && saved("kind") == Some(kind)
        && saved("dispatchSha256") == Some(digest(&attempt.join("work/dispatch.json"))?.as_str()))
}

/// Pin the mapping log and any pruning receipt before the archive's background worker starts: the files found, and the
/// first error. A file that could not be read has a null hash, so a restart still requires it.
fn map_evidence(attempt: &Path, log: &Path) -> (Vec<Value>, R<()>) {
    let pruning = attempt.join("work/workspace-pruned.json");
    let mut outcome = Ok(());
    let mut files = vec![log];
    match exists(&pruning) {
        Ok(false) => {}
        Ok(true) => files.push(&pruning),
        Err(error) => outcome = Err(error),
    }
    let mut pins = Vec::new();
    for path in files {
        let hash = match redacted_digest(path) {
            Ok(hash) => string(hash),
            Err(error) => {
                outcome = outcome.and(Err(error));
                Value::Null
            }
        };
        let name = path.strip_prefix(attempt).unwrap_or(path);
        pins.push(Value::Object(
            [
                ("path".to_string(), path_value(name)),
                ("sha256".to_string(), hash),
            ]
            .into_iter()
            .collect(),
        ));
    }
    (pins, outcome)
}

/// The hash of the redacted bytes the archive holds.
fn redacted_digest(path: &Path) -> R<String> {
    let rules = crate::redaction::Rules::load().map_err(|error| error.0)?;
    let raw =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", shown(path)))?;
    let redacted = crate::redaction::redact(&raw, &rules);
    Ok(sha256::hex_digest(redacted.data.as_deref().unwrap_or(&raw)))
}

/// The digest of an archive's listed files, which a rebuild from the same evidence reproduces. The retry decision is
/// left out because it is written after the pin and checked against the dispatch receipt.
fn files_digest(files: &[Value]) -> String {
    let files = files
        .iter()
        .filter(|file| text(file, "path") != Ok("disposition.json"))
        .cloned()
        .collect();
    sha256::hex_digest(dumps(&Value::Array(files)).as_bytes())
}

fn check_map_evidence(expected: Option<&Value>, receipt: &Value) -> R<()> {
    if let Some(pins) = expected {
        let files = list(receipt, "files")?;
        let pins = pins.as_array().ok_or("invalid mapping evidence")?;
        if pins.is_empty()
            || !pins
                .iter()
                .all(|pin| files.iter().any(|file| file.py_eq(pin)))
        {
            return Err("archive does not contain the pinned mapping evidence".into());
        }
    }
    Ok(())
}

fn map_log_number(name: &str) -> Option<usize> {
    match name {
        "map.log" => Some(0),
        _ => name
            .strip_prefix("map.retry-")?
            .strip_suffix(".log")?
            .parse()
            .ok(),
    }
}

fn latest_map_log(attempt: &Path) -> R<Option<(usize, String)>> {
    Ok(entries(attempt)?
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            Some((map_log_number(name)?, name.to_owned()))
        })
        .max())
}

fn archive_snapshot(root: &Path, attempt: &Path, archives: &Path) -> R<Value> {
    let bytes = |path: &Path| PyPath::new(pytext::os_bytes(path.as_os_str()));
    grading_reports::archive_attempt(&bytes(root), &bytes(attempt), &bytes(archives))
        .map_err(|failure| format!("archiving {} failed: {}", shown(attempt), failure.line()))
}

/// Archive an attempt's evidence and return the reference to its latest mapping receipt.
fn archive(root: &Path, attempt: &Path, archives: &Path) -> R<Value> {
    let original = archive_snapshot(root, attempt, archives)?;
    if let Some((retry, log)) = latest_map_log(attempt)? {
        let saved = read_json(&checked(root, &original)?)?;
        if !list(&saved, "files")?
            .iter()
            .any(|file| text(file, "path") == Ok(&log))
        {
            // The audit counts the original session once. Keep later mapping evidence separately.
            return archive_snapshot(
                root,
                attempt,
                &archives.join("remaps").join(format!("retry-{retry}")),
            );
        }
    }
    Ok(original)
}

/// The current input fingerprint of each planned batch. Stale saved grades are refused here, before any dispatch,
/// because no batch can be mapped beside them.
fn input_fingerprints(
    effects: &dyn Effects,
    batches: &[Batch],
    current: &[Batch],
) -> R<HashMap<Batch, String>> {
    let selected = effects.fingerprints()?;
    let mut rows = HashMap::new();
    for row in selected
        .as_array()
        .ok_or("current fingerprints are not a list")?
    {
        rows.insert(batch_of(row)?, row);
    }
    let unknown: Vec<String> = batches
        .iter()
        .filter(|key| !rows.contains_key(*key))
        .map(|(run, target)| format!("{run}/{target}"))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "planned batch is not selected: {}",
            unknown.join(", ")
        ));
    }
    let missing: Vec<String> = current
        .iter()
        .filter(|key| optional(rows[*key], "state").and_then(Value::as_str) != Some("current"))
        .map(|(run, target)| format!("{run}/{target}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "planned current batches need grading; plan and authorize the queue again: {}",
            missing.join(", ")
        ));
    }
    batches
        .iter()
        .map(|key| {
            Ok((
                key.clone(),
                text(rows[key], "input_fingerprint")?.to_string(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests;
