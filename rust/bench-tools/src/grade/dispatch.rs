//! One prepared batch's grader session, and the client half of a queue's preflight.
//!
//! `dispatch` runs one grader session in the workspace with the private key and the pinned client version,
//! native tools off and only the six confined grading tools allowed. Before it reads a credential or starts the
//! client it checks the workspace and the batch's inputs against the key (`check_prepared` with dispatching, then
//! the current record), the client, its credentials and pricing, the effort the client offers for the model, the
//! sandbox and the client's tool enforcement.
//! The grading tools run this executable, which must be the one the key pins. The session leaves `dispatch.json`
//! with the session, observed models, access audit and priced usage, and with a run directory a charge line in
//! that run's `charges.jsonl`. It succeeds only for a clean, priced, single-model session that left `verdicts.json`.

use super::client::Kind;
use super::{Options, Runner, check_current_record, check_prepared, client, preflight_inputs};
use crate::current_grading::{self as current, Failure, R};
use crate::grading_tools::{self, Host, Refusal, Tools};
use crate::pyjson::{self, Dumps, Object, Value};
use crate::pytext::{self, PyPath};
use crate::{attempt_audit, clean_context, interrupt, review_isolation, sha256, usage};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const ALLOWED_TOOLS: [&str; 6] = [
    "mcp__grading__inspect",
    "mcp__grading__run",
    "mcp__grading__write_verdicts",
    "mcp__grading__edit_verdicts",
    "mcp__grading__write_scratch",
    "mcp__grading__validate",
];
const PROBE_FAILED: &str =
    "pinned client enforcement probe failed; dispatch refused before payment";
const LOGS: [&str; 2] = ["command-audit.jsonl", "policy-audit.jsonl"];

mod antigravity;
pub(crate) mod astra;
pub mod deciding;
mod pi;

/// The grader client a dispatch or preflight checks.
pub struct Client {
    pub probe_cache: Option<PathBuf>,
    pub model: String,
    pub expected_cli_version: String,
    /// Authorizes a client that has no per-session dollar limit (Codex, Antigravity or Pi).
    pub allow_unbounded: bool,
}

/// `bench-tools grade dispatch`'s options.
pub struct Dispatch {
    pub work: PathBuf,
    pub key: PathBuf,
    pub client: Client,
    pub effort: String,
    pub max_budget_usd: Option<f64>,
    /// The run directory whose `charges.jsonl` gets the charge, with its step label.
    pub charge: Option<(PathBuf, String)>,
    pub timeout: u64,
    pub inactivity_timeout: Option<u64>,
    pub astra_queue_history: Option<PathBuf>,
}

fn inconsistent<T>(message: impl Into<String>) -> R<T> {
    Err(Failure::Inconsistent(message.into().into_bytes()))
}

fn input(message: String) -> Failure {
    Failure::Input(message)
}

fn text(value: &str) -> Value {
    Value::Str(value.to_string())
}

fn path_text(path: &Path) -> Value {
    Value::Str(path.to_string_lossy().into_owned())
}

fn strings<'a>(items: impl IntoIterator<Item = &'a str>) -> Value {
    Value::Array(items.into_iter().map(text).collect())
}

fn object(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn insert(value: &mut Value, key: &str, entry: Value) {
    if let Value::Object(entries) = value {
        entries.insert(key.to_string(), entry);
    }
}

fn get<'v>(value: &'v Value, key: &str) -> Option<&'v Value> {
    value.as_object().and_then(|entries| entries.get(key))
}

fn json(value: &Value) -> String {
    pyjson::dumps(value, &Dumps::default())
}

fn indented(value: &Value) -> String {
    pyjson::dumps(
        value,
        &Dumps {
            indent: Some(2),
            ..Dumps::default()
        },
    )
}

fn shown(error: &std::io::Error, path: &Path) -> String {
    pytext::os_error(error, pytext::os_bytes(path.as_os_str()))
}

fn read_bytes(path: &Path) -> R<Vec<u8>> {
    std::fs::read(path).map_err(|error| {
        input(format!(
            "cannot read {}: {}",
            path.display(),
            shown(&error, path)
        ))
    })
}

fn write_file(path: &Path, contents: impl AsRef<[u8]>) -> R<()> {
    std::fs::write(path, contents).map_err(|error| input(shown(&error, path)))
}

/// A file only this process creates, readable by its owner alone.
fn exclusive(path: &Path, mode: u32) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
}

/// Budget checks can read a receipt as soon as its name appears.
pub fn publish_receipt(work: &Path, record: &Value) -> R<()> {
    let path = work.join("dispatch.json");
    let staged = work.join(crate::evidence::random_name(".dispatch-"));
    let mut file = exclusive(&staged, 0o666).map_err(|error| input(shown(&error, &staged)))?;
    writeln!(file, "{}", indented(record))
        .and_then(|()| std::fs::rename(&staged, &path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&staged);
            input(shown(&error, &path))
        })
}

fn first(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

fn version_in(stdout: &[u8]) -> Option<String> {
    regex::Regex::new(r"\d+\.\d+\.\d+")
        .ok()?
        .find(&String::from_utf8_lossy(stdout))
        .map(|found| found.as_str().to_string())
}

fn now() -> String {
    crate::normalize_review::utc_now()
}

fn already_dispatched(work: &Path) -> R<()> {
    if work.join("home").exists() || work.join("dispatch.json").exists() {
        return inconsistent(format!(
            "{} was already dispatched; prepare a new directory",
            work.display()
        ));
    }
    Ok(())
}

/// The key, once the batch passes every check its paid session relies on.
fn checked_batch(runner: &Runner, work: &Path, key_path: &Path) -> R<Value> {
    if !work.join("command-policy.json").is_file() || !work.join("validator/inputs.json").is_file()
    {
        return inconsistent(
            "legacy workspace has no enforcement/validator; prepare a fresh versioned workspace",
        );
    }
    let key = current::read_json(&PyPath::new(pytext::os_bytes(key_path.as_os_str())))?;
    let problems = check_prepared(
        &runner.checkout,
        &PyPath::new(pytext::os_bytes(work.as_os_str())),
        &key,
        true,
        &runner.executable,
    )?;
    if !problems.is_empty() {
        return inconsistent(problems.join("\n"));
    }
    check_current_record(&key)?;
    Ok(key)
}

/// The problems the dispatching check finds once the session is over; a check that cannot run is one of them.
fn problems_after(runner: &Runner, work: &Path, key: &Value) -> Vec<String> {
    match check_prepared(
        &runner.checkout,
        &PyPath::new(pytext::os_bytes(work.as_os_str())),
        key,
        true,
        &runner.executable,
    ) {
        Ok(problems) => problems,
        Err(Failure::Inconsistent(message)) => String::from_utf8_lossy(&message)
            .lines()
            .map(str::to_string)
            .collect(),
        Err(Failure::Input(message) | Failure::Crash(message)) => vec![format!(
            "bench-tools grade check-prepared failed (exit 2): {}",
            first(&crate::pysemantics::relabel(&message), 300)
        )],
    }
}

fn rate_for(runner: &Runner, model: &str) -> R<Option<Value>> {
    client::rate_for(&runner.checkout.to_path_buf(), model).map_err(input)
}

/// Check the client, its sign-in and its price entry before anything is paid for, returning its version.
fn client_preflight(runner: &Runner, grader: &Client) -> R<String> {
    let (model, expected) = (grader.model.as_str(), grader.expected_cli_version.as_str());
    let home = client::user_home();
    let kind = Kind::of(model);
    if kind != Kind::Claude && !grader.allow_unbounded {
        let label = kind.label();
        return inconsistent(format!(
            "{label} grading requires --allow-unbounded; the client has no verified per-session dollar limit and \
             cannot use a bounded reservation"
        ));
    }
    if kind == Kind::Antigravity {
        if rate_for(runner, model)?.is_none() {
            return inconsistent(format!(
                "no price entry for {model}; dispatch refused before a model call"
            ));
        }
        return client::antigravity::preflight(expected).or_else(inconsistent);
    }
    if kind == Kind::Pi {
        client::pi::split(model).or_else(inconsistent)?;
        if rate_for(runner, model)?.is_none() {
            return inconsistent(format!(
                "no rates.json entry for {model}; dispatch refused before payment"
            ));
        }
        return client::pi::preflight(expected, &home, model).or_else(inconsistent);
    }
    if kind == Kind::Codex {
        if model == client::ASTRA_63 && expected != client::ASTRA_63_CLI {
            return inconsistent(format!(
                "Astra 6.3 requires Codex CLI {}",
                client::ASTRA_63_CLI
            ));
        }
        if codex_efforts(runner, model)?.is_none() {
            return inconsistent(format!(
                "Codex model {model} has no pinned grading tool profile"
            ));
        }
        if rate_for(runner, model)?.is_none() {
            return inconsistent(format!(
                "no price entry for {model}; dispatch refused before a model call"
            ));
        }
        return client::codex_preflight(expected, &home).or_else(inconsistent);
    }
    if rate_for(runner, model)?.is_none() {
        return inconsistent(format!(
            "no {} entry for {model}; dispatch refused before payment",
            client::rate_catalog(model)
        ));
    }
    client::claude_preflight(expected, &home).or_else(inconsistent)
}

/// The efforts the pinned Codex catalog offers `model`, or `None` when it has no tool profile for the model.
fn codex_efforts(runner: &Runner, model: &str) -> R<Option<Vec<String>>> {
    client::catalog_efforts(&runner.checkout.to_path_buf(), model).map_err(input)
}

/// Refuse an effort the client does not offer for the model, before the probe, the fresh home or the session.
/// Run after `client_preflight`, which pins the client whose offer this reads.
fn check_effort(runner: &Runner, grader: &Client, effort: &str) -> R<()> {
    let model = grader.model.as_str();
    let supported = match Kind::of(model) {
        Kind::Codex => codex_efforts(runner, model)?.unwrap_or_default(),
        Kind::Antigravity => vec![client::PRODUCTION_EFFORT.into()],
        Kind::Claude => client::claude_efforts(Path::new("claude")).or_else(inconsistent)?,
        Kind::Pi => client::pi::efforts(model).or_else(inconsistent)?,
    };
    if supported.iter().any(|offered| offered == effort) {
        return Ok(());
    }
    inconsistent(format!(
        "effort {} is not supported for {model}; supported: {}; dispatch refused before payment",
        pytext::repr_str(effort),
        supported.join(", ")
    ))
}

/// The client's enforcement probe without a model call.
fn client_probe(runner: &Runner, model: &str) -> R<Value> {
    let probed = match Kind::of(model) {
        Kind::Codex => client::probe_codex(
            &runner.checkout.to_path_buf(),
            &runner.executable,
            model,
            None,
        ),
        Kind::Antigravity => client::antigravity::probe(&runner.executable),
        Kind::Claude => client::probe_claude(&runner.executable),
        Kind::Pi => client::pi::probe(&runner.executable, model),
    };
    probed.or_else(|_| inconsistent(PROBE_FAILED))
}

/// How long a cached client probe receipt stands in for a fresh probe.
const PROBE_CACHE_SECONDS: u64 = 12 * 3600;

fn probe_client_digest(kind: Kind, executable: &Path) -> R<String> {
    let resolved = review_isolation::resolve(executable);
    if kind == Kind::Pi {
        let package = client::pi::package_of(&resolved).map_err(input)?;
        return client::pi::tree_sha256(&package).map_err(input);
    }
    Ok(sha256::hex_digest(&read_bytes(&resolved)?))
}

fn probe_identity(runner: &Runner, model: &str) -> R<Value> {
    let kind = Kind::of(model);
    let Some(executable) = review_isolation::which(kind.name()) else {
        return inconsistent(PROBE_FAILED);
    };
    let file_digest =
        |path: &Path| -> R<Value> { Ok(Value::Str(sha256::hex_digest(&read_bytes(path)?))) };
    let mut identity = vec![
        (
            "client_sha256",
            Value::Str(probe_client_digest(kind, &executable)?),
        ),
        ("bench_tools_sha256", file_digest(&runner.executable)?),
        ("model", text(model)),
    ];
    if kind == Kind::Codex {
        identity.push((
            "catalog_sha256",
            Value::Str(sha256::hex_digest(
                &client::catalog_bytes(&runner.checkout.to_path_buf(), model).map_err(input)?,
            )),
        ));
    }
    Ok(object(identity))
}

fn epoch_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The receipt `probe` gives, reused from `cache` when a receipt there has the same `identity` and was probed less
/// than `PROBE_CACHE_SECONDS` before the locked lookup. The receipt carries `cache`: the identity, when it was probed, how long
/// that probe took and whether this dispatch reused it. One dispatch probes at a time, so the others reuse its receipt.
fn cached_probe(
    cache: &Path,
    identity: &Value,
    clock: impl FnOnce() -> u64,
    probe: impl FnOnce() -> R<Value>,
) -> R<Value> {
    std::fs::create_dir_all(cache).map_err(|error| input(shown(&error, cache)))?;
    let lock_path = cache.join("probe.lock");
    let lock = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&lock_path)
        .map_err(|error| input(shown(&error, &lock_path)))?;
    let _held = nix::fcntl::Flock::lock(lock, nix::fcntl::FlockArg::LockExclusive)
        .map_err(|(_, error)| input(format!("cannot lock {}: {error}", lock_path.display())))?;
    let path = cache.join(format!(
        "{}.json",
        sha256::hex_digest(json(identity).as_bytes())
    ));
    let saved = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| pyjson::loads(&text, pyjson::Duplicates::Refuse).ok());
    let at = clock();
    let fresh = saved.as_ref().is_some_and(|saved| {
        let probed = get(saved, "probed_at_epoch").and_then(|at| at.py_str().parse::<u64>().ok());
        get(saved, "identity").map(json) == Some(json(identity))
            && probed.is_some_and(|probed| probed <= at && at - probed < PROBE_CACHE_SECONDS)
            && get(saved, "probed_at")
                .and_then(Value::as_str)
                .is_some_and(|time| !time.is_empty())
            && matches!(get(saved, "probe_seconds"), Some(Value::Float(seconds)) if *seconds >= 0.0)
            && get(saved, "receipt").is_some_and(|receipt| {
                let checks: &[&str] =
                    if get(identity, "model").and_then(Value::as_str) == Some(client::NEON) {
                        &["agent_discovered", "mcp_exercised_directly"]
                    } else {
                        &[
                            "all_tools_completed",
                            "ambient_markers_absent",
                            "inspection_completed",
                        ]
                    };
                checks
                    .iter()
                    .all(|key| matches!(get(receipt, key), Some(Value::Bool(true))))
                    && matches!(get(receipt, "paid_calls"), Some(Value::Int(n)) if n == "0")
                    && get(receipt, "tools")
                        .and_then(Value::as_array)
                        .is_some_and(|tools| !tools.is_empty())
            })
    });
    let (mut receipt, entry, reused) = match saved {
        Some(saved) if fresh => {
            let receipt = get(&saved, "receipt").cloned().expect("checked fresh");
            (receipt, saved, true)
        }
        _ => {
            let started = Instant::now();
            let receipt = probe()?;
            let entry = object(vec![
                ("identity", identity.clone()),
                ("probed_at_epoch", Value::Int(at.to_string())),
                ("probed_at", Value::Str(now())),
                (
                    "probe_seconds",
                    Value::Float(started.elapsed().as_secs_f64()),
                ),
                ("receipt", receipt.clone()),
            ]);
            let partial = path.with_extension("json.partial");
            write_file(&partial, format!("{}\n", indented(&entry)))?;
            std::fs::rename(&partial, &path).map_err(|error| input(shown(&error, &path)))?;
            (receipt, entry, false)
        }
    };
    let mut pinned = object(vec![("reused", Value::Bool(reused))]);
    for field in ["identity", "probed_at", "probe_seconds"] {
        insert(
            &mut pinned,
            field,
            get(&entry, field).cloned().unwrap_or(Value::Null),
        );
    }
    if reused {
        eprintln!(
            "client probe reused from {}; saved {} seconds",
            get(&entry, "probed_at")
                .map(Value::py_str)
                .unwrap_or_default(),
            get(&entry, "probe_seconds")
                .map(Value::py_str)
                .unwrap_or_default()
        );
    }
    insert(&mut receipt, "cache", pinned);
    Ok(receipt)
}

/// The client probe, from `cache` when one is given.
fn probe_with(runner: &Runner, model: &str, cache: Option<&Path>) -> R<Value> {
    match cache {
        None => client_probe(runner, model),
        Some(cache) => cached_probe(
            cache,
            &probe_identity(runner, model)?,
            epoch_seconds,
            || client_probe(runner, model),
        ),
    }
}

/// The sandbox probe and the client probe, as the session's enforcement record.
fn enforcement(
    runner: &Runner,
    work: &Path,
    key_path: &Path,
    model: &str,
    cache: Option<&Path>,
) -> R<Value> {
    let tools = Tools {
        work: work.to_path_buf(),
        policy: current::read_json(&PyPath::new(pytext::os_bytes(
            work.join("command-policy.json").as_os_str(),
        )))?,
        protected: vec![key_path.to_path_buf(), client::user_home()],
        bench_tools: Some(runner.executable.clone()),
        host: Host::current(),
    };
    let mut enforcement = match grading_tools::probe(&tools) {
        Ok(receipt) => receipt,
        Err(Refusal::Denied(message)) => return inconsistent(message),
        Err(Refusal::Failed) => {
            return Err(input("the grading sandbox could not be probed".to_string()));
        }
    };
    let probe = probe_with(runner, model, cache)?;
    insert(&mut enforcement, "client_probe", probe);
    Ok(enforcement)
}

/// The command policy and the hashes of the tool logs the session left.
fn record_logs(enforcement: &mut Value, work: &Path, key: &Value) -> R<()> {
    let policy = get(key, "command_policy_sha256")
        .cloned()
        .unwrap_or(Value::Null);
    insert(enforcement, "command_policy_sha256", policy);
    let mut logs = Object::default();
    for name in LOGS {
        let path = work.join(name);
        if path.is_file() {
            logs.insert(
                name.to_string(),
                text(&sha256::hex_digest(&read_bytes(&path)?)),
            );
        }
    }
    insert(enforcement, "logs", Value::Object(logs));
    Ok(())
}

fn append_charge(run: &Path, charge: &Value) -> R<()> {
    let path = run.join("charges.jsonl");
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .and_then(|mut file| file.write_all(format!("{}\n", json(charge)).as_bytes()))
        .map_err(|error| input(shown(&error, &path)))
}

/// Run `dispatch` and return the line it prints on success; the reasons it failed are its inconsistency.
pub fn dispatch(runner: &Runner, options: &Dispatch) -> R<Vec<u8>> {
    if options.inactivity_timeout.is_some()
        && (options.client.model != client::ASTRA_63 || options.inactivity_timeout == Some(0))
    {
        return inconsistent(
            "--inactivity-timeout must be positive and is only supported for Astra",
        );
    }
    if options.astra_queue_history.is_some() && options.client.model != client::ASTRA_63 {
        return inconsistent("only Astra queues record preflight decisions");
    }
    let reasons_or_line = match Kind::of(&options.client.model) {
        kind @ (Kind::Codex | Kind::Antigravity) => dispatch_subscription(runner, options, kind)?,
        Kind::Claude => dispatch_claude(runner, options)?,
        Kind::Pi => pi::dispatch(runner, options)?,
    };
    match reasons_or_line {
        Ok(line) => Ok(format!("{line}\n").into_bytes()),
        Err(reasons) => Err(Failure::Inconsistent(reasons.join("\n").into_bytes())),
    }
}

fn resolved_work(work: &Path) -> PathBuf {
    review_isolation::resolve(work)
}

/// The workspace's transcripts, root sessions and subagents, each sorted.
fn transcripts(work: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let projects = work.join("home/.claude/projects");
    let listed = |directory: &Path| -> Result<Vec<PathBuf>, String> {
        match std::fs::read_dir(directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(shown(&error, directory)),
            Ok(entries) => entries
                .map(|entry| {
                    entry
                        .map(|entry| entry.path())
                        .map_err(|error| shown(&error, directory))
                })
                .collect(),
        }
    };
    let (mut roots, mut subagents) = (Vec::new(), Vec::new());
    for project in listed(&projects)? {
        if !project.is_dir() {
            continue;
        }
        for entry in listed(&project)? {
            if entry
                .extension()
                .is_some_and(|extension| extension == "jsonl")
            {
                roots.push(entry);
            } else if entry.is_dir() {
                for agent in listed(&entry.join("subagents"))? {
                    let name = agent.file_name().unwrap_or_default().to_string_lossy();
                    if name.starts_with("agent-") && name.ends_with(".jsonl") {
                        subagents.push(agent);
                    }
                }
            }
        }
    }
    roots.sort();
    subagents.sort();
    Ok((roots, subagents))
}

/// The assistant models the transcripts name, sorted, without the client's synthetic messages.
fn models_in(paths: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut models = std::collections::BTreeSet::new();
    for path in paths {
        let raw = std::fs::read(path).map_err(|error| shown(&error, path))?;
        let raw = String::from_utf8(raw).map_err(|_| format!("{}: not UTF-8", path.display()))?;
        for line in raw.lines() {
            let Ok(record) = pyjson::loads(line, pyjson::Duplicates::KeepLast) else {
                continue;
            };
            if get(&record, "type").and_then(Value::as_str) != Some("assistant") {
                continue;
            }
            if let Some(model) = get(&record, "message")
                .and_then(|message| get(message, "model"))
                .and_then(Value::as_str)
                .filter(|model| !model.is_empty() && *model != "<synthetic>")
            {
                models.insert(model.to_string());
            }
        }
    }
    Ok(models.into_iter().collect())
}

fn rounded(value: &Value) -> Option<Value> {
    match value {
        Value::Int(_) => Some(value.clone()),
        Value::Float(number) => Some(Value::Float(usage::round_to(*number, 6))),
        _ => None,
    }
}

/// The priced total and bounds of the transcripts at the rate entry, or why they could not be priced.
fn meter(paths: &[PathBuf], rate: &Value) -> Result<Value, String> {
    metered(paths, rate).map(|(totals, _)| totals)
}

/// `meter`'s totals beside the whole usage report they come from.
fn metered(paths: &[PathBuf], rate: &Value) -> Result<(Value, Value), String> {
    let price =
        |field: &str| client::price(rate, field).map_err(|key| format!("rate entry lacks {key}"));
    let input = price("input")?;
    let prices = usage::claude::Prices {
        input,
        output: price("output")?,
        read_mult: client::multiplier(price("cache_read")?, input),
        write_5m_mult: client::multiplier(price("cache_write_5m")?, input),
        write_1h_mult: client::multiplier(price("cache_write_1h")?, input),
    };
    let outcome = usage::claude::run(&usage::claude::Options {
        transcripts: paths
            .iter()
            .map(|path| pytext::os_bytes(path.as_os_str()).to_vec())
            .collect(),
        receipts: Vec::new(),
        prices,
        model_prices: Vec::new(),
        report: None,
        timing: None,
        by_kind: false,
        output: usage::claude::Output::Json,
    });
    if outcome.code != 0 {
        return Err(format!(
            "metering failed (bench-tools usage claude exit {}): {}",
            outcome.code,
            first(&String::from_utf8_lossy(&outcome.stderr), 300)
        ));
    }
    let report = pyjson::loads(
        &String::from_utf8_lossy(&outcome.stdout),
        pyjson::Duplicates::KeepLast,
    )
    .map_err(|error| format!("metering failed: {error}"))?;
    let total = get(&report, "total").ok_or("metering failed: no total")?;
    let priced = get(total, "cost")
        .and_then(rounded)
        .ok_or("metering failed: no priced total")?;
    let bound = |name: &str| {
        get(total, "cost_bounds")
            .and_then(|bounds| get(bounds, name))
            .and_then(rounded)
            .unwrap_or_else(|| priced.clone())
    };
    let totals = object(vec![
        ("priced_total_usd", priced.clone()),
        ("low", bound("low")),
        ("high", bound("high")),
    ]);
    Ok((totals, report))
}

/// The read audit of the workspace, or why it could not run.
fn audit(work: &Path) -> Vec<String> {
    let audited = attempt_audit::run(&attempt_audit::Options {
        arm: "review-code".to_string(),
        attempt: pytext::os_bytes(work.as_os_str()).to_vec(),
        clone: work.join("clone").to_string_lossy().into_owned(),
        allowed: Vec::new(),
        allowed_prefix: Vec::new(),
        isolation_settings: None,
        allow_network: false,
        mount_sandbox: None,
        network_gate: None,
        target: None,
        packet: None,
        json: true,
    });
    let report = audited.and_then(|(stdout, _)| {
        pyjson::loads(&stdout, pyjson::Duplicates::KeepLast).map_err(|error| error.to_string())
    });
    match report {
        Ok(report) => get(&report, "violations")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|violation| {
                violation
                    .as_str()
                    .map_or_else(|| json(violation), str::to_string)
            })
            .collect(),
        Err(error) => vec![format!(
            "read audit could not run (exit 2): {}",
            first(&format!("{}: {error}", attempt_audit::PROGRAM), 300)
        )],
    }
}

/// The run, arm and attempt names the key lists, which nothing the client is shown may name.
fn identities(key: &Value) -> R<Vec<&str>> {
    let Some(identifying) = get(key, "identifying") else {
        return inconsistent(
            "the key lists no identities to check the client's start directory against; prepare a fresh workspace",
        );
    };
    Ok(identifying
        .as_array()
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .collect())
}

fn named<'k>(identities: &[&'k str], path: &Path) -> Vec<&'k str> {
    let shown = path.to_string_lossy();
    identities
        .iter()
        .copied()
        .filter(|identity| shown.contains(identity))
        .collect()
}

/// The directory the client starts in, once it names none of the key's identities.
fn start_directory(key: &Value) -> R<PathBuf> {
    let identities = identities(key)?;
    let start = clean_context::neutral_directory().or_else(inconsistent)?;
    let named: Vec<String> = named(&identities, &start)
        .iter()
        .map(|identity| {
            format!(
                "client start directory names {}; set TMPDIR to a neutral directory",
                pytext::repr_str(identity)
            )
        })
        .collect();
    if !named.is_empty() {
        let _ = std::fs::remove_dir(&start);
        return inconsistent(named.join("\n"));
    }
    Ok(start)
}

/// The copied sign-in and the client's start directory, removed however the dispatch ends.
struct SignIn {
    credentials: PathBuf,
    start: Option<PathBuf>,
}

impl Drop for SignIn {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.credentials);
        if let Some(start) = &self.start {
            let _ = std::fs::remove_dir_all(start);
        }
    }
}

/// A client session leading its own process group, which is killed whole unless the client exited.
struct Group {
    child: Child,
    exited: bool,
}

impl Drop for Group {
    fn drop(&mut self) {
        if !self.exited {
            if let Ok(id) = i32::try_from(self.child.id()) {
                let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
            }
            let _ = self.child.wait();
        }
    }
}

fn stopped(signal: Signal) -> Failure {
    input(format!("stopped by {signal}"))
}

fn hold(runner: &Runner) -> R<interrupt::Held> {
    interrupt::hold(&runner.executable)
        .map_err(|error| input(format!("cannot hold the stop signals: {error}")))
}

/// `client` from `PATH`, started so that it begins with no stop signals held.
fn released(held: &interrupt::Held, client: &str) -> R<Command> {
    let program = review_isolation::which(client)
        .ok_or_else(|| input(format!("cannot run {client}: not found on PATH")))?;
    Ok(held.released(&program, client))
}

/// Run the `client` session with stdin from `stdin` and its output into new files, killing its process group
/// once `timeout` passes or a held signal arrives.
fn session(
    held: &interrupt::Held,
    client: &str,
    command: &mut Command,
    stdin: &Path,
    stdout: File,
    stderr: File,
    timeout: u64,
) -> R<Option<i32>> {
    let deadline = Instant::now() + Duration::from_secs(timeout);
    session_until(held, client, command, stdin, stdout, stderr, || {
        Instant::now() >= deadline
    })?
    .exit()
}

/// `session`, killing the process group once `expired` says so.
fn session_until(
    held: &interrupt::Held,
    client: &str,
    command: &mut Command,
    stdin: &Path,
    stdout: File,
    stderr: File,
    expired: impl FnMut() -> bool,
) -> R<Ended<i32>> {
    let failed = |error: std::io::Error| input(format!("cannot run {client}: {error}"));
    if let Some(signal) = held.received() {
        return Err(stopped(signal));
    }
    let child = command
        .stdin(File::open(stdin).map_err(failed)?)
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .process_group(0)
        .spawn()
        .map_err(failed)?;
    let mut group = Group {
        child,
        exited: false,
    };
    let ended = poll(
        || held.received(),
        || group.child.try_wait(),
        expired,
        || std::thread::sleep(Duration::from_millis(20)),
    )
    .map_err(failed)?;
    match ended {
        Ended::Exited(status) => {
            group.exited = true;
            pause_after_session();
            Ok(Ended::Exited(crate::child::exit_code(status)))
        }
        Ended::Stopped(signal) => Ok(Ended::Stopped(signal)),
        Ended::TimedOut => Ok(Ended::TimedOut),
    }
}

/// In a debug build with `BENCH_PAUSE_AFTER_SESSION` naming a file, create the file once the client has exited and
/// wait until it is removed, so a test can send a signal after the session and before its record. Installs are
/// release builds, which never pause.
fn pause_after_session() {
    let Some(path) =
        std::env::var_os("BENCH_PAUSE_AFTER_SESSION").filter(|_| cfg!(debug_assertions))
    else {
        return;
    };
    let path = PathBuf::from(path);
    if std::fs::write(&path, "").is_ok() {
        while path.exists() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[derive(Debug, PartialEq)]
enum Ended<S> {
    Exited(S),
    Stopped(Signal),
    TimedOut,
}

impl Ended<i32> {
    fn exit(self) -> R<Option<i32>> {
        match self {
            Self::Exited(code) => Ok(Some(code)),
            Self::Stopped(signal) => Err(stopped(signal)),
            Self::TimedOut => Ok(None),
        }
    }
}

/// Wait for the client to exit, a held signal to arrive or the time to run out. Each round reads the signal before
/// it checks for an exit, so a client that exited before the signal arrived counts as finished and keeps its receipt.
fn poll<S>(
    mut received: impl FnMut() -> Option<Signal>,
    mut exited: impl FnMut() -> std::io::Result<Option<S>>,
    mut expired: impl FnMut() -> bool,
    mut pause: impl FnMut(),
) -> std::io::Result<Ended<S>> {
    loop {
        let signal = received();
        if let Some(status) = exited()? {
            return Ok(Ended::Exited(status));
        }
        if let Some(signal) = signal {
            return Ok(Ended::Stopped(signal));
        }
        if expired() {
            return Ok(Ended::TimedOut);
        }
        pause();
    }
}

type Outcome = Result<String, Vec<String>>;

fn dispatch_claude(runner: &Runner, options: &Dispatch) -> R<Outcome> {
    let Some(budget) = options.max_budget_usd else {
        return inconsistent("Claude dispatch requires --max-budget-usd");
    };
    let work = resolved_work(&options.work);
    let prompt = read_bytes(&work.join("prompt.md"))?;
    already_dispatched(&work)?;
    let key = checked_batch(runner, &work, &options.key)?;
    let mut cli_version = client_preflight(runner, &options.client)?;
    check_effort(runner, &options.client, &options.effort)?;
    let mut enforcement = enforcement(
        runner,
        &work,
        &options.key,
        &options.client.model,
        options.client.probe_cache.as_deref(),
    )?;
    let rate = rate_for(runner, &options.client.model)?;
    let user_home = client::user_home();
    let home = work.join("home");
    let credentials = home.join(".claude/.credentials.json");
    let session_id = clean_context::uuid4().map_err(input)?;
    let held = hold(runner)?;
    let start = start_directory(&key)?;
    let sign_in = SignIn {
        credentials: credentials.clone(),
        start: Some(start.clone()),
    };
    let ran = (|| -> R<(String, Option<i32>)> {
        clean_context::prepare(&work).map_err(input)?;
        let mcp = object(vec![(
            "mcpServers",
            object(vec![(
                "grading",
                object(vec![
                    ("command", path_text(&runner.executable)),
                    (
                        "args",
                        Value::Array(vec![
                            text("grading"),
                            text("tools"),
                            text("--work"),
                            path_text(&work),
                            text("--policy"),
                            path_text(&work.join("command-policy.json")),
                            text("--protected"),
                            path_text(&review_isolation::resolve(&options.key)),
                            text("--protected"),
                            path_text(&review_isolation::resolve(&user_home)),
                            text("--bench-tools"),
                            path_text(&runner.executable),
                        ]),
                    ),
                ]),
            )]),
        )]);
        write_file(&work.join("grading-mcp.json"), json(&mcp))?;
        let settings = object(vec![
            ("claudeMdExcludes", strings(["**"])),
            ("autoMemoryEnabled", Value::Bool(false)),
            ("disableAllHooks", Value::Bool(true)),
        ]);
        write_file(&work.join("grading-settings.json"), json(&settings))?;
        std::fs::create_dir_all(home.join(".claude"))
            .map_err(|error| input(shown(&error, &home.join(".claude"))))?;
        let tmp = work.join("tmp");
        if let Err(error) = std::fs::create_dir(&tmp)
            && !tmp.is_dir()
        {
            return Err(input(shown(&error, &tmp)));
        }
        let source = current::read_json(&PyPath::new(pytext::os_bytes(
            user_home.join(".claude/.credentials.json").as_os_str(),
        )))?;
        let oauth = get(&source, "claudeAiOauth")
            .cloned()
            .unwrap_or(Value::Null);
        exclusive(&credentials, 0o600)
            .and_then(|mut file| {
                file.write_all(json(&object(vec![("claudeAiOauth", oauth)])).as_bytes())
            })
            .map_err(|error| {
                input(format!(
                    "cannot copy the Claude credentials: {}",
                    shown(&error, &credentials)
                ))
            })?;
        clean_context::claude_account(&user_home.join(".claude.json"), &home)
            .map_err(|error| input(format!("cannot read {error}")))?;
        let environment = [
            ("HOME", home.clone().into_os_string()),
            ("CLAUDE_CONFIG_DIR", home.join(".claude").into_os_string()),
            ("TMPDIR", tmp.into_os_string()),
            ("CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS", "0".into()),
            ("ENABLE_TOOL_SEARCH", "false".into()),
        ];
        let mut version = released(&held, "claude")?;
        version
            .arg("--version")
            .current_dir(&work)
            .envs(environment.clone());
        let version = crate::child::run(&mut version, Duration::from_secs(options.timeout))
            .map_err(|error| input(format!("cannot run claude: {error}")))?;
        let reported = version_in(&version.stdout)
            .unwrap_or_else(|| String::from_utf8_lossy(&version.stdout).trim().to_string());
        let dispatched_at = now();
        write_file(
            &work.join("timing.json"),
            format!(
                "{}\n",
                indented(&object(vec![("root_dispatched_at", text(&dispatched_at))]))
            ),
        )?;
        cli_version = reported;
        let output = |name: &str| {
            File::create(work.join(name)).map_err(|error| input(shown(&error, &work.join(name))))
        };
        let (stdout, stderr) = (output("stdout.txt")?, output("stderr.txt")?);
        let mut command = released(&held, "claude")?;
        command
            .args([
                "-p",
                "--model",
                &options.client.model,
                "--effort",
                &options.effort,
            ])
            .args(["--session-id", &session_id, "--restricted", "--tools", ""])
            .args(["--strict-mcp-config", "--setting-sources", ""])
            .arg("--mcp-config")
            .arg(work.join("grading-mcp.json"))
            .arg("--settings")
            .arg(work.join("grading-settings.json"))
            .arg("--allowedTools")
            .args(ALLOWED_TOOLS)
            .args(["--max-budget-usd", &json(&Value::Float(budget))])
            .current_dir(&start)
            .envs(environment);
        let exit = session(
            &held,
            "claude",
            &mut command,
            &work.join("prompt.md"),
            stdout,
            stderr,
            options.timeout,
        )?;
        Ok((dispatched_at, exit))
    })();
    drop(sign_in);
    let (dispatched_at, exit_code) = ran?;
    let completed_at = now();

    let mut violations = audit(&work);
    violations.extend(problems_after(runner, &work, &key));
    record_logs(&mut enforcement, &work, &key)?;
    let mut usage = object(vec![
        ("priced_total_usd", Value::Null),
        ("low", Value::Null),
        ("high", Value::Null),
    ]);
    let (models, subagents, meter_problem) = match transcripts(&work) {
        Err(error) => (
            Vec::new(),
            0,
            Some(format!("cannot list the transcripts: {error}")),
        ),
        Ok((roots, subagents)) => {
            let all: Vec<PathBuf> = roots.iter().chain(&subagents).cloned().collect();
            let (models, problem) = match models_in(&all) {
                Ok(models) => (models, None),
                Err(error) => (
                    Vec::new(),
                    Some(format!("cannot read a transcript: {error}")),
                ),
            };
            let problem = problem.or_else(|| match &rate {
                None => Some(format!(
                    "no {} entry for {}: usage not priced, no charge recorded",
                    client::rate_catalog(&options.client.model),
                    options.client.model
                )),
                Some(_) if all.is_empty() => {
                    Some("no transcript to meter under home/.claude/projects".to_string())
                }
                Some(rate) => match meter(&all, rate) {
                    Ok(metered) => {
                        usage = metered;
                        None
                    }
                    Err(problem) => Some(problem),
                },
            });
            (models, subagents.len(), problem)
        }
    };
    let verdicts_present = work.join("verdicts.json").is_file();
    let priced = get(&usage, "priced_total_usd")
        .cloned()
        .unwrap_or(Value::Null);
    let record = object(vec![
        ("session_id", text(&session_id)),
        ("cli_version", text(&cli_version)),
        ("model", text(&options.client.model)),
        ("effort", text(&options.effort)),
        ("prompt_sha256", text(&sha256::hex_digest(&prompt))),
        ("dispatched_at", text(&dispatched_at)),
        ("completed_at", text(&completed_at)),
        ("exit_code", exit_value(exit_code)),
        (
            "models_observed",
            strings(models.iter().map(String::as_str)),
        ),
        ("subagents", Value::Int(subagents.to_string())),
        (
            "audit_violations",
            strings(violations.iter().map(String::as_str)),
        ),
        ("enforcement", enforcement),
        ("usage", usage),
        ("verdicts_present", Value::Bool(verdicts_present)),
    ]);
    publish_receipt(&work, &record)?;
    if let Some((run, step)) = &options.charge
        && !matches!(priced, Value::Null)
    {
        append_charge(
            run,
            &object(vec![
                ("at", text(&completed_at)),
                ("step", text(step)),
                ("usd", priced.clone()),
                ("model", text(&options.client.model)),
                ("billing", text("api-dollars")),
                ("session", text(&session_id[..8])),
            ]),
        )?;
    }
    drop(held);

    let mut reasons = Vec::new();
    match exit_code {
        None => reasons.push(format!(
            "the session did not finish within {} s",
            options.timeout
        )),
        Some(0) => {}
        Some(code) => reasons.push(format!("the session exited {code}")),
    }
    reasons.extend(
        violations
            .iter()
            .map(|violation| format!("read audit: {violation}")),
    );
    if models != [options.client.model.clone()] {
        let observed = if models.is_empty() {
            "none".to_string()
        } else {
            models.join(", ")
        };
        reasons.push(format!(
            "models observed {observed}, expected {}",
            options.client.model
        ));
    }
    if subagents > 0 {
        reasons.push(format!(
            "{subagents} subagent transcript(s): the grader must work alone"
        ));
    }
    reasons.extend(meter_problem);
    if !verdicts_present {
        reasons.push("no verdicts.json written".to_string());
    }
    if !reasons.is_empty() {
        return Ok(Err(reasons));
    }
    Ok(Ok(format!(
        "graded in {}: session {}, ${}",
        work.display(),
        &session_id[..8],
        json(&priced)
    )))
}

fn field_models(result: &Value) -> Vec<Option<&str>> {
    get(result, "models_observed")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(Value::as_str)
        .collect()
}

fn exit_value(code: Option<i32>) -> Value {
    code.map_or(Value::Null, |code| Value::Int(code.to_string()))
}

fn subscription_result(
    kind: Kind,
    evidence: Result<Value, String>,
    exit_code: Option<i32>,
) -> Value {
    let mut result = evidence.unwrap_or_else(|error| {
        object(vec![
            ("session_id", Value::Null),
            ("models_observed", Value::Array(Vec::new())),
            ("subagents", Value::Int("0".to_string())),
            (
                "audit_violations",
                strings([
                    format!("{} transcript evidence unavailable: {error}", kind.label()).as_str(),
                ]),
            ),
            (
                "usage",
                object(vec![
                    ("priced_total_usd", Value::Null),
                    ("low", Value::Null),
                    ("high", Value::Null),
                    ("billing", text("list-price-equivalent")),
                ]),
            ),
        ])
    });
    if exit_code != Some(0)
        && let Value::Object(entries) = &mut result
        && let Some(usage) = entries.get_mut("usage")
    {
        insert(usage, "high", Value::Null);
    }
    insert(&mut result, "exit_code", exit_value(exit_code));
    insert(
        &mut result,
        "budget_policy",
        text(kind.unbounded_policy().unwrap()),
    );
    insert(&mut result, "provider_call_possible", Value::Bool(true));
    result
}

/// Run the Codex session with a copied sign-in that is removed however the session ends.
fn run_codex(
    runner: &Runner,
    held: &interrupt::Held,
    work: &Path,
    options: &Dispatch,
) -> R<(Option<i32>, Option<&'static str>)> {
    let home = work.join("home");
    let credentials = home.join(".codex/auth.json");
    let user_home = client::user_home();
    clean_context::prepare(work).map_err(input)?;
    client::configure_codex(
        &runner.checkout.to_path_buf(),
        &options.client.model,
        work,
        Some(&client::Server {
            bench_tools: &runner.executable,
            protected: &[
                review_isolation::resolve(&options.key),
                review_isolation::resolve(&user_home),
            ],
            tools: &grading_tools::TOOLS,
        }),
        Some(&work.join("execution-policy.md")),
    )
    .map_err(input)?;
    let _sign_in = SignIn {
        credentials: credentials.clone(),
        start: None,
    };
    (|| {
        let source = read_bytes(&user_home.join(".codex/auth.json"))?;
        exclusive(&credentials, 0o600)
            .and_then(|mut file| file.write_all(&source))
            .map_err(|error| input(shown(&error, &credentials)))?;
        let tmp = work.join("tmp");
        if let Err(error) = std::fs::create_dir(&tmp)
            && !tmp.is_dir()
        {
            return Err(input(shown(&error, &tmp)));
        }
        let created = |name: &str| {
            exclusive(&work.join(name), 0o666)
                .map_err(|error| input(shown(&error, &work.join(name))))
        };
        let (stdout, stderr) = (created("stdout.jsonl")?, created("stderr.txt")?);
        let mut command = released(held, "codex")?;
        command
            .args(["exec", "--skip-git-repo-check", "--ignore-rules", "--json"])
            .args(["--model", &options.client.model, "-c"])
            .arg(format!(
                "model_reasoning_effort={}",
                json(&text(&options.effort))
            ))
            .arg("-")
            .current_dir(work)
            .env_clear()
            .env(
                "PATH",
                std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            )
            .env("LANG", "C.UTF-8")
            .env("HOME", &home)
            .env("CODEX_HOME", home.join(".codex"))
            .env("TMPDIR", &tmp);
        if options.client.model != client::ASTRA_63 {
            let exit = session(
                held,
                "codex",
                &mut command,
                &work.join("prompt.md"),
                stdout,
                stderr,
                options.timeout,
            )?;
            return Ok((exit, None));
        }
        let start = Instant::now();
        let inactivity = options
            .inactivity_timeout
            .unwrap_or(astra::DEFAULT_INACTIVITY_SECONDS);
        let events = File::open(work.join("stdout.jsonl"))
            .map_err(|error| input(format!("cannot monitor Codex stdout: {error}")))?;
        let mut watchdog = astra::Watchdog::new(
            events,
            start,
            Duration::from_secs(inactivity),
            Duration::from_secs(options.timeout),
        );
        let mut termination = None;
        let mut monitor_error = None;
        let exit = session_until(
            held,
            "codex",
            &mut command,
            &work.join("prompt.md"),
            stdout,
            stderr,
            || {
                match watchdog.termination(Instant::now()) {
                    Ok(Some(reason)) => termination = Some(reason),
                    Ok(None) => return false,
                    Err(error) => {
                        monitor_error = Some(error);
                        termination = Some("watchdog-error");
                    }
                }
                true
            },
        )?;
        if let Some(error) = monitor_error {
            eprintln!("cannot monitor Codex stdout: {error}");
        }
        // The held signal is re-raised after recording the interrupted session and its charge.
        match exit {
            Ended::Stopped(_) => Ok((None, Some("signal"))),
            other => Ok((other.exit()?, termination)),
        }
    })()
}

fn dispatch_subscription(runner: &Runner, options: &Dispatch, kind: Kind) -> R<Outcome> {
    let label = kind.label();
    let work = resolved_work(&options.work);
    let prompt = read_bytes(&work.join("prompt.md"))?;
    already_dispatched(&work)?;
    if options.max_budget_usd.is_some() {
        return inconsistent(format!(
            "{label} cannot enforce --max-budget-usd; use explicitly authorized unbounded mode"
        ));
    }
    let preflight = (|| -> R<_> {
        let key = checked_batch(runner, &work, &options.key)?;
        let version = client_preflight(runner, &options.client)?;
        check_effort(runner, &options.client, &options.effort)?;
        let enforcement = enforcement(
            runner,
            &work,
            &options.key,
            &options.client.model,
            options.client.probe_cache.as_deref(),
        )?;
        Ok((key, version, enforcement))
    })();
    if let Some(history) = &options.astra_queue_history {
        crate::regrade::record_astra_preflight(history, &options.key, preflight.is_ok())
            .map_err(input)?;
    }
    let (key, version, mut enforcement) = preflight?;
    let dispatched_at = now();
    if kind == Kind::Codex {
        insert(&mut enforcement, "native_tools", text("mcp-metadata-only"));
        let mut helpers = client::RESOURCE_TOOLS.to_vec();
        helpers.sort_unstable();
        insert(&mut enforcement, "native_helpers", strings(helpers));
    }
    write_file(
        &work.join("timing.json"),
        format!(
            "{}\n",
            json(&object(vec![("root_dispatched_at", text(&dispatched_at))]))
        ),
    )?;
    let rate = rate_for(runner, &options.client.model)?.unwrap_or(Value::Null);
    let held = hold(runner)?;
    let is_astra = options.client.model == client::ASTRA_63;
    let (exit_code, termination, evidence) = if kind == Kind::Antigravity {
        let prompt = std::str::from_utf8(&prompt).map_err(|e| input(e.to_string()))?;
        let exit = antigravity::run(runner, &held, &work, options, &key, prompt)?;
        (
            exit,
            None,
            client::antigravity::evidence(&work, &rate, prompt),
        )
    } else {
        let (exit, termination) = run_codex(runner, &held, &work, options)?;
        let evidence = if is_astra {
            client::astra_dispatch_evidence(&work, &rate, termination.is_some())
        } else {
            client::codex_evidence(&work, &rate)
        };
        (exit, termination, evidence)
    };
    let mut result = subscription_result(kind, evidence, exit_code);
    if is_astra
        && exit_code != Some(0)
        && let Value::Object(entries) = &mut result
        && let Some(usage) = entries.get_mut("usage")
    {
        insert(usage, "priced_total_usd", Value::Null);
    }
    let problems = problems_after(runner, &work, &key);
    if let Value::Object(entries) = &mut result
        && let Some(Value::Array(violations)) = entries.get_mut("audit_violations")
    {
        violations.extend(problems.iter().map(|problem| text(problem)));
    }
    let completed_at = now();
    record_logs(&mut enforcement, &work, &key)?;
    let verdicts_present = work.join("verdicts.json").is_file();
    let mut record = result.clone();
    if let Some(termination) = termination {
        insert(&mut record, "termination", text(termination));
    }
    if is_astra {
        let pins = client::rollout_pins(&work).unwrap_or(Value::Null);
        insert(&mut record, "rollouts", pins);
    }
    for (name, value) in [
        ("cli_version", text(&version)),
        ("model", text(&options.client.model)),
        ("effort", text(&options.effort)),
        ("prompt_sha256", text(&sha256::hex_digest(&prompt))),
        ("dispatched_at", text(&dispatched_at)),
        ("completed_at", text(&completed_at)),
        ("verdicts_present", Value::Bool(verdicts_present)),
        ("enforcement", enforcement),
    ] {
        insert(&mut record, name, value);
    }
    publish_receipt(&work, &record)?;

    let field = |name: &str| get(&result, name).cloned().unwrap_or(Value::Null);
    let priced = get(&field("usage"), "priced_total_usd")
        .cloned()
        .unwrap_or(Value::Null);
    let mut reasons = Vec::new();
    if exit_code != Some(0) {
        let shown_exit = exit_code.map_or_else(|| "None".to_string(), |code| code.to_string());
        reasons.push(format!(
            "{label} session exit {shown_exit}; timeout limit {} s",
            options.timeout
        ));
    }
    if termination == Some(astra::INACTIVITY) {
        reasons.push(format!(
            "{label} stopped after {} s without visible progress",
            options
                .inactivity_timeout
                .unwrap_or(astra::DEFAULT_INACTIVITY_SECONDS)
        ));
    }
    if field("malformed_verdict_edit").truthy() {
        reasons.push(format!(
            "{label} left a malformed edit_verdicts call unresolved"
        ));
    }
    reasons.extend(
        field("audit_violations")
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string),
    );
    let models: Vec<Option<&str>> = field_models(&result);
    let alone = models == [Some(options.client.model.as_str())] && !field("subagents").truthy();
    if !alone {
        reasons.push(format!("{label} grader did not run the pinned model alone"));
    }
    if matches!(priced, Value::Null) {
        reasons.push(format!("{label} usage was not priced"));
    }
    if !verdicts_present {
        reasons.push("no verdicts.json written".to_string());
    }
    if let Some((run, step)) = &options.charge
        && (is_astra || !matches!(priced, Value::Null))
    {
        let mut charge = object(vec![
            ("at", text(&completed_at)),
            ("step", text(step)),
            ("usd", priced.clone()),
            ("model", text(&options.client.model)),
            ("billing", text("list-price-equivalent")),
            ("session", field("session_id")),
        ]);
        if matches!(priced, Value::Null) {
            let low = get(&field("usage"), "low").cloned().unwrap_or(Value::Null);
            insert(&mut charge, "usd_low", low);
        }
        append_charge(run, &charge)?;
    }
    drop(held);
    if !reasons.is_empty() {
        return Ok(Err(reasons));
    }
    let session = field("session_id");
    Ok(Ok(format!(
        "graded in {}: {label} session {}, list-price equivalent ${}",
        work.display(),
        session.as_str().unwrap_or("None"),
        json(&priced)
    )))
}

/// `bench-tools grade preflight`: the client, its sign-in, pricing and tool enforcement, then every selected
/// batch's inputs; the lines it prints.
pub fn preflight(
    options: &Options,
    targets: &[String],
    work_root: &[u8],
    key_root: &[u8],
    grader: &Client,
    runner: &mut Runner,
    printed: &mut Vec<u8>,
) -> R<()> {
    client_preflight(runner, grader)?;
    probe_with(runner, &grader.model, grader.probe_cache.as_deref())?;
    let mut checked = Vec::new();
    let mut options = options.clone();
    options.smoke_toolchains = true;
    preflight_inputs(&options, targets, work_root, key_root, runner, &mut checked)
        .inspect_err(|_| printed.extend(&checked))?;
    let lines: Vec<&[u8]> = checked.split_inclusive(|byte| *byte == b'\n').collect();
    let Some((summary, lines)) = lines.split_last() else {
        return Err(Failure::Crash(
            "preflight-inputs printed no summary".to_string(),
        ));
    };
    for line in lines {
        printed.extend(*line);
    }
    let count = String::from_utf8_lossy(summary)
        .split_whitespace()
        .skip_while(|word| *word != "for")
        .nth(1)
        .unwrap_or("0")
        .to_string();
    printed.extend(
        format!(
            "queue preflight passed for {count} targets; local credential presence does not prove continuing \
             authentication\n"
        )
        .into_bytes(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Ended, PROBE_CACHE_SECONDS, cached_probe, get, poll};
    use crate::current_grading::Failure;
    use crate::pyjson::{self, Duplicates, Value};
    use nix::sys::signal::Signal;
    use std::cell::Cell;

    fn parse(text: &str) -> Value {
        pyjson::loads(text, Duplicates::KeepLast).unwrap()
    }

    fn identity(client: &str) -> Value {
        parse(&format!(
            r#"{{"client_sha256": "{client}", "bench_tools_sha256": "b", "model": "m"}}"#
        ))
    }

    fn reused(receipt: &Value) -> bool {
        matches!(
            get(get(receipt, "cache").unwrap(), "reused"),
            Some(Value::Bool(true))
        )
    }

    fn successful_probe(run: u32) -> Value {
        parse(&format!(
            r#"{{"tools":["validate"],"inspection_completed":true,"all_tools_completed":true,"ambient_markers_absent":true,"paid_calls":0,"run":{}}}"#,
            run
        ))
    }

    #[test]
    fn publishing_a_receipt_leaves_an_open_reader_on_the_previous_record() {
        let work = std::env::temp_dir().join(crate::evidence::random_name("dispatch-"));
        std::fs::create_dir(&work).unwrap();
        let path = work.join("dispatch.json");
        std::fs::write(&path, "{}").unwrap();
        let reader = std::fs::File::open(&path).unwrap();
        super::publish_receipt(&work, &parse(r#"{"exit_code":0}"#)).unwrap();
        assert_eq!(std::io::read_to_string(reader).unwrap(), "{}");
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            "{\n  \"exit_code\": 0\n}\n"
        );
        std::fs::remove_dir_all(work).unwrap();
    }

    #[test]
    fn changing_only_a_pi_bundle_chunk_invalidates_the_probe() {
        let root = std::env::temp_dir().join(crate::evidence::random_name("pi-probe-"));
        let package = root.join("pi-package");
        let chunk = package.join("dist/bundle/chunks/a.js");
        std::fs::create_dir_all(chunk.parent().unwrap()).unwrap();
        std::fs::write(package.join("package.json"), r#"{"version":"1.5.0"}"#).unwrap();
        let launcher = root.join("pi");
        std::os::unix::fs::symlink(package.join(super::client::pi::LAUNCHER), &launcher).unwrap();
        std::fs::write(&launcher, "launcher").unwrap();
        std::fs::write(&chunk, "first").unwrap();

        let probe = || {
            let digest = super::probe_client_digest(super::Kind::Pi, &launcher).unwrap();
            cached_probe(
                &root,
                &identity(&digest),
                || 1000,
                || Ok(successful_probe(1)),
            )
            .unwrap()
        };
        assert!(!reused(&probe()));
        assert!(reused(&probe()));
        std::fs::write(&chunk, "second").unwrap();
        let changed = probe();
        std::fs::remove_dir_all(root).unwrap();
        assert!(!reused(&changed));
    }

    #[test]
    fn a_probe_receipt_is_reused_until_it_expires_or_what_it_probed_changes() {
        let cache = std::env::temp_dir().join(format!("probe-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let probes = Cell::new(0);
        let probe = || {
            probes.set(probes.get() + 1);
            Ok(successful_probe(probes.get()))
        };
        let first = cached_probe(&cache, &identity("a"), || 1000, probe).unwrap();
        assert!(!reused(&first));
        let again = cached_probe(
            &cache,
            &identity("a"),
            || 1000 + PROBE_CACHE_SECONDS - 1,
            probe,
        )
        .unwrap();
        assert!(reused(&again));
        assert_eq!(get(&again, "run").map(Value::py_str).as_deref(), Some("1"));
        assert_eq!(
            get(get(&again, "cache").unwrap(), "identity").map(Value::py_str),
            Some(identity("a").py_str())
        );
        assert_eq!(probes.get(), 1);

        let changed = cached_probe(
            &cache,
            &identity("other"),
            || 1000 + PROBE_CACHE_SECONDS - 1,
            probe,
        )
        .unwrap();
        assert!(!reused(&changed));
        assert_eq!(probes.get(), 2);

        let at_expiry = || {
            let lock = std::fs::File::open(cache.join("probe.lock")).unwrap();
            assert!(matches!(
                lock.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
            1000 + PROBE_CACHE_SECONDS
        };
        let expired = cached_probe(&cache, &identity("a"), at_expiry, probe).unwrap();
        assert!(!reused(&expired));
        assert_eq!(
            get(&expired, "run").map(Value::py_str).as_deref(),
            Some("3")
        );
        let earlier = cached_probe(&cache, &identity("a"), || 999, probe).unwrap();
        assert!(!reused(&earlier), "a receipt from the future is not reused");
        assert_eq!(probes.get(), 4);
        for changed in [
            r#"{"client_sha256":"a","bench_tools_sha256":"new","model":"m"}"#,
            r#"{"client_sha256":"a","bench_tools_sha256":"b","model":"other"}"#,
        ] {
            assert!(!reused(
                &cached_probe(&cache, &parse(changed), || 1000, probe).unwrap()
            ));
        }
        assert_eq!(probes.get(), 6);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn neon_reuses_only_its_own_completed_probe() {
        let cache = std::env::temp_dir().join(crate::evidence::random_name("neon-probe-"));
        let identity = parse(r#"{"model":"gemini-4-neon"}"#);
        let receipt = parse(
            r#"{"tools":["validate"],"agent_discovered":true,"mcp_exercised_directly":true,"paid_calls":0}"#,
        );
        cached_probe(&cache, &identity, || 1000, || Ok(successful_probe(1))).unwrap();
        let run = || cached_probe(&cache, &identity, || 1000, || Ok(receipt.clone())).unwrap();
        assert!(!reused(&run()));
        assert!(reused(&run()));
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn concurrent_dispatches_share_one_probe_only_within_their_queue() {
        let root = std::env::temp_dir().join(crate::evidence::random_name("probe-queues-"));
        let cache = root.join("first");
        let start = std::sync::Barrier::new(2);
        let dispatch = |run| {
            start.wait();
            cached_probe(
                &cache,
                &identity("a"),
                || 1000,
                || Ok(successful_probe(run)),
            )
            .unwrap()
        };
        let (left, right) = std::thread::scope(|scope| {
            let worker = scope.spawn(|| dispatch(1));
            (dispatch(2), worker.join().unwrap())
        });
        let other = cached_probe(
            &root.join("second"),
            &identity("a"),
            || 1000,
            || Ok(successful_probe(3)),
        )
        .unwrap();
        std::fs::remove_dir_all(root).unwrap();

        assert_ne!(reused(&left), reused(&right));
        assert_eq!(
            get(&left, "run").unwrap().py_str(),
            get(&right, "run").unwrap().py_str()
        );
        for field in ["identity", "probed_at", "probe_seconds"] {
            let pinned = |receipt| get(get(receipt, "cache").unwrap(), field).unwrap().py_str();
            assert_eq!(pinned(&left), pinned(&right), "{field}");
        }
        assert!(!reused(&other));
        assert_eq!(get(&other, "run").unwrap().py_str(), "3");
    }

    #[test]
    fn a_failed_probe_leaves_nothing_to_reuse() {
        let cache = std::env::temp_dir().join(format!("probe-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let failed = cached_probe(
            &cache,
            &identity("a"),
            || 1000,
            || Err(Failure::Inconsistent(b"probe failed".to_vec())),
        );
        assert!(failed.is_err());
        let probed = Cell::new(false);
        let receipt = cached_probe(
            &cache,
            &identity("a"),
            || 1001,
            || {
                probed.set(true);
                Ok(parse(r#"{"client": "claude"}"#))
            },
        )
        .unwrap();
        assert!(probed.get() && !reused(&receipt));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_client_that_exits_just_before_a_stop_signal_counts_as_finished() {
        let checks = Cell::new(0);
        let ended = poll(
            || (checks.get() > 0).then_some(Signal::SIGINT),
            || {
                checks.set(checks.get() + 1);
                Ok((checks.get() > 1).then_some(0))
            },
            || false,
            || {},
        );
        assert_eq!(ended.unwrap(), Ended::Exited(0));
    }

    #[test]
    fn a_stop_signal_while_the_client_runs_stops_the_session() {
        let ended = poll(
            || Some(Signal::SIGTERM),
            || Ok(None::<i32>),
            || false,
            || {},
        );
        assert_eq!(ended.unwrap(), Ended::Stopped(Signal::SIGTERM));
    }

    #[test]
    fn a_client_still_running_at_the_deadline_times_out() {
        let rounds = Cell::new(0);
        let ended = poll(
            || None,
            || Ok(None::<i32>),
            || rounds.get() == 2,
            || rounds.set(rounds.get() + 1),
        );
        assert_eq!(ended.unwrap(), Ended::TimedOut);
    }
}
