//! Read the pinned clients' subscription meters and say when a reading stops a queue. No model is called.

use crate::normalize_review::utc_now;
use crate::pyjson::{self, Dumps, Duplicates, Object, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const SIGN_IN_MARGIN_SECONDS: f64 = 1800.0;
const PROVIDER_SECONDS: u64 = 30;
/// The Gemini 5-hour window refills within hours, so it stops a queue only when a review started now could run out
/// of quota partway through, not at the queue's `quota_stop_percent`.
pub const GEMINI_FIVE_HOUR_STOP_PERCENT: f64 = 90.0;

/// A client whose meters are read: its executable and the version its pin names.
pub struct Pinned {
    pub name: String,
    pub path: PathBuf,
    pub version: String,
}

/// No reading says how much of each pinned client's quota is used. `sign_in` marks a stored Claude sign-in that is
/// missing or is not JSON; `transient`, a Claude usage endpoint that still answered HTTP 429 or 5xx, or could not be
/// reached, after every retry.
#[derive(Debug)]
pub struct Unreadable {
    pub message: String,
    pub sign_in: bool,
    pub transient: bool,
    /// Expiry in Unix seconds of the credential Claude rejected with HTTP 401.
    pub rejected_expiry: Option<f64>,
}

fn unreadable(message: impl Into<String>) -> Unreadable {
    Unreadable {
        message: message.into(),
        sign_in: false,
        transient: false,
        rejected_expiry: None,
    }
}

/// The waits before each retry of a Claude usage read that got HTTP 429 or 5xx or did not reach the endpoint.
pub const RETRY_SECONDS: [f64; 4] = [5.0, 15.0, 45.0, 90.0];
/// The longest `Retry-After` a retry waits for; a longer one is a pause for the queue, not a retry.
const RETRY_AFTER_MAX_SECONDS: f64 = 300.0;

/// Why one call failed: `Transient` may succeed if tried again, after `retry_after` seconds when the server said.
enum Call {
    Transient {
        message: String,
        retry_after: Option<f64>,
    },
    Unauthorized(String, Option<f64>),
    Failed(String),
}

/// `call`'s answer, trying a transient failure again after each wait of `RETRY_SECONDS`, or the provider's
/// `Retry-After` when that is longer, up to `RETRY_AFTER_MAX_SECONDS`.
fn retried<T>(
    mut call: impl FnMut() -> Result<T, Call>,
    sleep: &dyn Fn(f64),
) -> Result<T, Unreadable> {
    let mut waits = RETRY_SECONDS.iter();
    loop {
        match call() {
            Ok(answer) => return Ok(answer),
            Err(Call::Failed(message)) => return Err(unreadable(message)),
            Err(Call::Unauthorized(message, rejected_expiry)) => {
                return Err(Unreadable {
                    rejected_expiry,
                    ..unreadable(message)
                });
            }
            Err(Call::Transient {
                message,
                retry_after,
            }) => {
                let Some(wait) = waits.next() else {
                    return Err(Unreadable {
                        message: format!("{message}, after {} retries", RETRY_SECONDS.len()),
                        sign_in: false,
                        transient: true,
                        rejected_expiry: None,
                    });
                };
                sleep(retry_after.map_or(*wait, |seconds| {
                    seconds.min(RETRY_AFTER_MAX_SECONDS).max(*wait)
                }));
            }
        }
    }
}

fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    value
        .as_object()
        .and_then(|object| object.get(key))
        .unwrap_or(&NULL)
}

/// `value` as the JSON object a provider should have sent; one it left out or sent empty is empty.
fn json_object<'a>(value: &'a Value, what: &str) -> Result<Option<&'a Object>, String> {
    if !value.truthy() {
        return Ok(None);
    }
    value
        .as_object()
        .map(Some)
        .ok_or_else(|| format!("{what} is not an object"))
}

fn member<'a>(value: &'a Value, key: &str, what: &str) -> Result<&'a Value, String> {
    static NULL: Value = Value::Null;
    Ok(json_object(value, what)?
        .and_then(|object| object.get(key))
        .unwrap_or(&NULL))
}

fn stored_sign_in(home: &std::path::Path) -> Result<Value, Unreadable> {
    let path = home.join(".claude/.credentials.json");
    std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            pyjson::loads(&text, Duplicates::KeepLast).map_err(|error| error.to_string())
        })
        .map_err(|error| Unreadable {
            message: format!("cannot read {}: {error}", path.display()),
            sign_in: true,
            transient: false,
            rejected_expiry: None,
        })
}

fn credentials(env: &[(String, String)]) -> Result<Value, Unreadable> {
    let home = env
        .iter()
        .find(|(name, _)| name == "HOME")
        .map(|(_, value)| PathBuf::from(value))
        .ok_or_else(|| {
            unreadable("HOME is not set, so the stored Claude sign-in cannot be found")
        })?;
    stored_sign_in(&home)
}

pub(crate) fn stored_expiry(env: &[(String, String)]) -> Option<f64> {
    let credentials = credentials(env).ok()?;
    expiry_seconds(get(get(&credentials, "claudeAiOauth"), "expiresAt"))
}

/// In a debug build, `.claude/usage-reading.json` in the home stands in for the usage endpoint's answer, so a test
/// can run a whole command with a fake sign-in. Installs are release builds, which always ask the endpoint.
fn stand_in_reading(env: &[(String, String)]) -> Option<String> {
    let (_, home) = env
        .iter()
        .find(|(name, _)| cfg!(debug_assertions) && name == "HOME")?;
    std::fs::read_to_string(Path::new(home).join(".claude/usage-reading.json")).ok()
}

fn claude(pinned: &Pinned, env: &[(String, String)], usage: &mut Object) -> Result<(), Unreadable> {
    let credentials = credentials(env)?;
    let oauth = get(&credentials, "claudeAiOauth");
    let token = get(oauth, "accessToken")
        .as_str()
        .ok_or_else(|| unreadable("the stored Claude sign-in has no claudeAiOauth.accessToken"))?;
    let version = pinned.version.split_whitespace().next().unwrap_or("");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(PROVIDER_SECONDS)))
        .http_status_as_error(false)
        .build()
        .into();
    let body = retried(
        || {
            if let Some(reading) = stand_in_reading(env) {
                return Ok(reading);
            }
            let mut response = agent
                .get("https://api.anthropic.com/api/oauth/usage")
                .header("Authorization", format!("Bearer {token}"))
                .header("anthropic-beta", "oauth-2025-04-20")
                .header("User-Agent", format!("claude-code/{version}"))
                .call()
                .map_err(|error| Call::Transient {
                    message: error.to_string(),
                    retry_after: None,
                })?;
            let status = response.status();
            if !status.is_success() {
                let message = format!(
                    "HTTP Error {}: {}",
                    status.as_u16(),
                    status.canonical_reason().unwrap_or_default()
                );
                return Err(if status.as_u16() == 429 || status.is_server_error() {
                    Call::Transient {
                        message,
                        retry_after: response
                            .headers()
                            .get("retry-after")
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| value.trim().parse::<f64>().ok())
                            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0),
                    }
                } else if status.as_u16() == 401 {
                    Call::Unauthorized(message, expiry_seconds(get(oauth, "expiresAt")))
                } else {
                    Call::Failed(message)
                });
            }
            response
                .body_mut()
                .read_to_string()
                .map_err(|error| Call::Failed(error.to_string()))
        },
        &|seconds| std::thread::sleep(Duration::from_secs_f64(seconds)),
    )?;
    let reading = pyjson::loads(&body, Duplicates::KeepLast)
        .map_err(|error| unreadable(error.to_string()))?;
    json_object(&reading, "the Claude usage response").map_err(unreadable)?;
    usage.insert(
        "claude".into(),
        Value::Object(
            ["five_hour", "seven_day"]
                .into_iter()
                .map(|key| (key.to_string(), get(&reading, key).clone()))
                .collect(),
        ),
    );
    usage.insert("claude_limits".into(), limits(get(&reading, "limits")));
    usage.insert(
        "claude_sign_in_expires_at".into(),
        get(oauth, "expiresAt").clone(),
    );
    Ok(())
}

/// The members of each `limits` entry that say which limit it is, how much of it is used and when it resets.
fn limits(reading: &Value) -> Value {
    let kept = |value: &Value, keys: &[&str]| {
        Value::Object(
            keys.iter()
                .filter_map(|key| {
                    value
                        .as_object()
                        .and_then(|object| object.get(key))
                        .map(|found| (key.to_string(), found.clone()))
                })
                .collect(),
        )
    };
    Value::Array(
        reading
            .as_array()
            .unwrap_or(&[])
            .iter()
            .filter(|entry| entry.as_object().is_some())
            .map(|entry| {
                let mut out = kept(entry, &["kind", "percent", "utilization", "resets_at"]);
                let model = get(get(entry, "scope"), "model");
                if model.as_object().is_some()
                    && let Value::Object(fields) = &mut out
                {
                    fields.insert(
                        "scope".into(),
                        Value::Object(
                            [("model".to_string(), kept(model, &["id", "display_name"]))]
                                .into_iter()
                                .collect(),
                        ),
                    );
                }
                out
            })
            .collect(),
    )
}

struct Server {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Server {
    fn send(&mut self, row: &Value) -> Result<(), String> {
        let stdin = self.child.stdin.as_mut().ok_or("app-server has no input")?;
        let mut line = pyjson::dumps(row, &Dumps::default());
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.flush())
            .map_err(|error| error.to_string())
    }

    fn receive(&self, identifier: i64) -> Result<Value, String> {
        let deadline = Instant::now() + Duration::from_secs(PROVIDER_SECONDS);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err("app-server usage timeout".into());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("app-server closed before returning usage".into());
                }
            };
            let row =
                pyjson::loads(&line, Duplicates::KeepLast).map_err(|error| error.to_string())?;
            let Some(object) = json_object(&row, "an app-server message")? else {
                continue;
            };
            if object
                .get("id")
                .is_some_and(|id| id.py_eq(&Value::Int(identifier.to_string())))
            {
                if object.get("error").is_some() {
                    return Err("app-server could not return usage".into());
                }
                return object
                    .get("result")
                    .cloned()
                    .ok_or_else(|| "'result'".to_string());
            }
        }
    }

    fn end(mut self) -> Result<(), String> {
        let pid = nix::unistd::Pid::from_raw(i32::try_from(self.child.id()).unwrap_or(i32::MAX));
        let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if self
                .child
                .try_wait()
                .map_err(|error| error.to_string())?
                .is_some()
            {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        Err("app-server did not exit within 10 seconds of the reading".into())
    }
}

fn codex(pinned: &Pinned, env: &[(String, String)], usage: &mut Object) -> Result<(), String> {
    let mut child = Command::new(&pinned.path)
        .arg("app-server")
        .env_clear()
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("{}: {error}", pinned.path.display()))?;
    let stdout = child.stdout.take().ok_or("app-server has no output")?;
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let mut server = Server { child, lines };
    let parse =
        |text: &str| pyjson::loads(text, Duplicates::KeepLast).map_err(|error| error.to_string());
    let read = (|| {
        server.send(&parse(
            r#"{"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "bench-meter", "version": "1.0"}}}"#,
        )?)?;
        server.receive(1)?;
        server.send(&parse(r#"{"method": "initialized", "params": {}}"#)?)?;
        server.send(&parse(
            r#"{"id": 2, "method": "account/rateLimits/read", "params": {}}"#,
        )?)?;
        let result = server.receive(2)?;
        json_object(&result, "the app-server usage result")?;
        Ok::<_, String>(Value::Object(
            ["ordinaryUsageAllowed", "rateLimits"]
                .into_iter()
                .map(|key| (key.to_string(), get(&result, key).clone()))
                .collect(),
        ))
    })();
    let ended = server.end();
    usage.insert("codex".into(), read?);
    ended
}

/// The Gemini model group from `antigravity usage --json`: the one group whose description lists a model named
/// `Gemini …`. Antigravity orders its groups as it likes, so the group is found by name, not by position.
fn gemini_group(output: &str) -> Result<Value, String> {
    let reading = pyjson::loads(output, Duplicates::KeepLast)
        .map_err(|error| format!("antigravity usage --json is not JSON: {error}"))?;
    let status = get(&reading, "status");
    if status.as_str() != Some("SUCCESS") {
        return Err(format!(
            "antigravity usage reported status {}",
            status.py_str()
        ));
    }
    let groups = get(get(get(&reading, "command"), "data"), "groups")
        .as_array()
        .ok_or("the Antigravity usage reading has no list of model groups")?;
    let lists_gemini = |group: &&Value| {
        get(group, "description")
            .as_str()
            .and_then(|description| description.strip_prefix("Models within this group: "))
            .is_some_and(|models| models.split(", ").any(|model| model.starts_with("Gemini ")))
    };
    match groups
        .iter()
        .filter(lists_gemini)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [group] => Ok((*group).clone()),
        [] => Err("no Antigravity model group lists a Gemini model".into()),
        many => Err(format!(
            "{} Antigravity model groups list a Gemini model",
            many.len()
        )),
    }
}

static METER_HOMES: AtomicU64 = AtomicU64::new(0);

/// Run `antigravity usage --json` in a fresh home that holds only a copy of the sign-in `token`, which is deleted
/// with the home once the CLI has answered or failed.
fn antigravity(pinned: &Pinned, token: &Path, usage: &mut Object) -> Result<(), String> {
    let home = std::env::temp_dir().join(format!(
        "bench-meter-antigravity-{}-{}",
        std::process::id(),
        METER_HOMES.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&home)
        .map_err(|error| format!("{}: {error}", home.display()))?;
    let read = antigravity_in(pinned, token, &home);
    let removed = std::fs::remove_dir_all(&home)
        .map_err(|error| format!("cannot remove {}: {error}", home.display()));
    match (read, removed) {
        (Ok(group), Ok(())) => {
            usage.insert("antigravity".into(), group);
            Ok(())
        }
        (Err(read), Err(removed)) => Err(format!("{read}; {removed}")),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
    }
}

fn antigravity_in(pinned: &Pinned, token: &Path, home: &Path) -> Result<Value, String> {
    let directory = home.join(".gemini/antigravity-cli");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let copy = directory.join("antigravity-oauth-token");
    std::fs::copy(token, &copy)
        .and_then(|_| std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o600)))
        .map_err(|error| format!("cannot copy the Antigravity sign-in: {error}"))?;
    let path = |relative: &str| home.join(relative).display().to_string();
    let mut child = Command::new(&pinned.path)
        .args(["usage", "--json"])
        .env_clear()
        .envs([
            ("HOME", home.display().to_string()),
            ("XDG_CONFIG_HOME", path(".config")),
            ("XDG_DATA_HOME", path(".local/share")),
            ("XDG_CACHE_HOME", path(".cache")),
            ("TMPDIR", home.display().to_string()),
            ("LANG", "C.UTF-8".into()),
            ("LC_ALL", "C.UTF-8".into()),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("{}: {error}", pinned.path.display()))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("antigravity usage has no output")?;
    let (sender, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = sender.send(stdout.read_to_string(&mut text).map(|_| text));
    });
    let deadline = Instant::now() + Duration::from_secs(PROVIDER_SECONDS);
    let late = || format!("antigravity usage did not finish within {PROVIDER_SECONDS} seconds");
    let answered = output
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| late())
        .and_then(|text| text.map_err(|error| error.to_string()))
        .and_then(|text| {
            loop {
                match child.try_wait().map_err(|error| error.to_string())? {
                    Some(status) if status.success() => break Ok(text),
                    Some(status) => {
                        break Err(format!("antigravity usage --json exited with {status}"));
                    }
                    None if Instant::now() >= deadline => break Err(late()),
                    None => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
    if answered.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    gemini_group(&answered?)
}

struct GeminiWindow {
    used_percent: f64,
    reset_time: String,
}

/// The weekly and 5-hour windows of the stored Gemini group, or `None` when the reading has no Antigravity part.
fn gemini(usage: &Value) -> Result<Option<(GeminiWindow, GeminiWindow)>, String> {
    let group = get(usage, "antigravity");
    if matches!(group, Value::Null) {
        return Ok(None);
    }
    let buckets = member(group, "buckets", "the Gemini reading")?
        .as_array()
        .ok_or("the Gemini reading has no list of buckets")?;
    let window = |name: &str| {
        let mut named = buckets
            .iter()
            .filter(|bucket| get(bucket, "window").as_str() == Some(name));
        let (Some(bucket), None) = (named.next(), named.next()) else {
            return Err(format!("the Gemini reading has no single {name} bucket"));
        };
        let remaining = match get(bucket, "remaining_fraction") {
            Value::Int(digits) => digits.parse::<f64>().ok(),
            Value::Float(number) => Some(*number),
            _ => None,
        }
        .filter(|fraction| (0.0..=1.0).contains(fraction))
        .ok_or_else(|| format!("the Gemini {name} bucket has no remaining_fraction from 0 to 1"))?;
        let reset_time = get(bucket, "reset_time")
            .as_str()
            .ok_or_else(|| format!("the Gemini {name} bucket has no reset_time"))?;
        Ok(GeminiWindow {
            used_percent: (1.0 - remaining) * 100.0,
            reset_time: reset_time.to_string(),
        })
    };
    Ok(Some((window("weekly")?, window("5h")?)))
}

fn finite(value: &Value) -> Option<f64> {
    match value {
        Value::Int(digits) => digits.parse::<f64>().ok(),
        Value::Float(number) if number.is_finite() => Some(*number),
        _ => None,
    }
}

/// The percentages each client's usage windows report; a window that reports no finite number is left out.
pub fn used(usage: &Value) -> Result<(Vec<f64>, Vec<f64>), String> {
    let mut claude = Vec::new();
    if let Some(windows) = json_object(get(usage, "claude"), "the Claude reading")? {
        for (name, window) in windows.iter() {
            claude.extend(finite(member(
                window,
                "utilization",
                &format!("the Claude usage window {name}"),
            )?));
        }
    }
    let limits = member(get(usage, "codex"), "rateLimits", "the ChatGPT reading")?;
    let mut codex = Vec::new();
    for key in ["primary", "secondary"] {
        let window = member(limits, key, "the ChatGPT rate limits")?;
        codex.extend(finite(member(
            window,
            "usedPercent",
            &format!("the ChatGPT usage window {key}"),
        )?));
    }
    Ok((claude, codex))
}

/// A reading of each pinned client's meters, stamped `at`; `env` is the environment the Codex app-server runs in,
/// and its `HOME` holds the stored Claude sign-in; Antigravity's sign-in is found in it as its skill runner finds it.
pub fn read(clients: &[Pinned], env: &[(String, String)]) -> Result<Value, Unreadable> {
    checked(clients, meters(clients, env)?)
}

/// The meters as each pinned client reports them, before any check that they say how much quota is used.
pub fn meters(clients: &[Pinned], env: &[(String, String)]) -> Result<Value, Unreadable> {
    let mut usage = Object::default();
    usage.insert("at".into(), Value::Str(utc_now()));
    for client in clients.iter().filter(|client| client.name == "claude") {
        claude(client, env, &mut usage)?;
    }
    for client in clients.iter().filter(|client| client.name == "codex") {
        codex(client, env, &mut usage).map_err(unreadable)?;
    }
    for client in clients.iter().filter(|client| client.name == "antigravity") {
        crate::skill_runner::antigravity::oauth_token_source(env)
            .and_then(|token| antigravity(client, &token, &mut usage))
            .map_err(unreadable)?;
    }
    Ok(Value::Object(usage))
}

/// The reading, once it reports a usage window with a finite number for every pinned client that has a meter.
pub fn checked(clients: &[Pinned], usage: Value) -> Result<Value, Unreadable> {
    let (claude, codex) = used(&usage).map_err(unreadable)?;
    let gemini = gemini(&usage).map_err(unreadable)?;
    let silent: Vec<&str> = clients
        .iter()
        .map(|client| client.name.as_str())
        .filter(|name| match *name {
            "claude" => claude.is_empty(),
            "codex" => codex.is_empty(),
            "antigravity" => gemini.is_none(),
            _ => true,
        })
        .collect();
    if !silent.is_empty() {
        return Err(unreadable(format!(
            "no usage window was reported for {}",
            silent.join(", ")
        )));
    }
    Ok(usage)
}

pub fn sign_in_expiring(usage: &Value, moment: f64) -> bool {
    sign_in_expires_within(usage, moment, SIGN_IN_MARGIN_SECONDS)
}

/// Whether the stored Claude sign-in the reading names expires within `margin` seconds of `moment`.
pub fn sign_in_expires_within(usage: &Value, moment: f64, margin: f64) -> bool {
    expiry_seconds(get(usage, "claude_sign_in_expires_at"))
        .is_some_and(|expires| expires - moment < margin || expires <= moment)
}

fn expiry_seconds(value: &Value) -> Option<f64> {
    finite(value).map(|expires| expires / 1000.0)
}

/// Where each meter stops a queue: `quota` for every usage window without its own stop, `five_hour` and `weekly` for
/// the Claude windows of those names, and `sign_in_margin`, the seconds the stored Claude sign-in must still last.
#[derive(Clone, Copy, Debug)]
pub struct Stops {
    pub quota: f64,
    pub five_hour: f64,
    pub weekly: f64,
    pub sign_in_margin: f64,
}

impl Stops {
    /// One stop for every window, and the half hour a sign-in must last.
    pub fn uniform(quota: f64) -> Self {
        Self {
            quota,
            five_hour: quota,
            weekly: quota,
            sign_in_margin: SIGN_IN_MARGIN_SECONDS,
        }
    }
}

/// Whether a limit scoped to the model named `name` covers the model id `model`: `Fable` covers `claude-fable-5-1`.
fn covers(name: &str, model: &str) -> bool {
    let name = name.trim().to_lowercase().replace([' ', '.'], "-");
    !name.is_empty() && format!("-{}-", model.to_lowercase()).contains(&format!("-{name}-"))
}

/// The reason a limit the plan scopes to `model`, such as its weekly Fable limit, stops a launch on that model: it
/// reports a percentage at or over `threshold`. The overall meters are `quota_stop`'s.
pub fn model_limit_stop(usage: &Value, threshold: f64, model: &str) -> Option<String> {
    get(usage, "claude_limits")
        .as_array()
        .unwrap_or(&[])
        .iter()
        .find_map(|entry| {
            let scope = get(get(entry, "scope"), "model");
            let name = ["display_name", "id"]
                .into_iter()
                .filter_map(|key| get(scope, key).as_str())
                .find(|name| covers(name, model))?;
            let percent = finite(get(entry, "percent")).or_else(|| finite(get(entry, "utilization")))?;
            (percent >= threshold).then(|| {
                format!(
                    "the plan's {name} limit ({}) reads {percent}%, at or over the quota stop, so no {model} review \
                     starts; it resets at {}",
                    get(entry, "kind").py_str(),
                    get(entry, "resets_at").py_str()
                )
            })
        })
}

/// The reason the reading stops the queue; `work` names what must not be running when the sign-in is renewed.
pub fn quota_stop(
    usage: &Value,
    threshold: f64,
    moment: f64,
    work: &str,
) -> Result<Option<String>, String> {
    quota_stops(usage, &Stops::uniform(threshold), moment, work)
}

/// `quota_stop` with a stop of its own for each Claude window and for the sign-in.
pub fn quota_stops(
    usage: &Value,
    stops: &Stops,
    moment: f64,
    work: &str,
) -> Result<Option<String>, String> {
    let (_, codex) = used(usage)?;
    let threshold = stops.quota;
    if let Some(windows) = json_object(get(usage, "claude"), "the Claude reading")? {
        for (name, window) in windows.iter() {
            let stop = match name.as_str() {
                "five_hour" => stops.five_hour,
                "seven_day" => stops.weekly,
                _ => threshold,
            };
            if finite(get(window, "utilization")).is_some_and(|percent| percent >= stop) {
                return Ok(Some("Claude usage reached the quota stop".into()));
            }
        }
    }
    if sign_in_expires_within(usage, moment, stops.sign_in_margin) {
        let within = if stops.sign_in_margin == SIGN_IN_MARGIN_SECONDS {
            "half an hour".to_string()
        } else {
            format!("{:.0} minutes", stops.sign_in_margin / 60.0)
        };
        return Ok(Some(format!(
            "the stored Claude sign-in expires within {within}; renew it while no {work} runs"
        )));
    }
    let reading = get(usage, "codex");
    if !matches!(reading, Value::Null)
        && !member(reading, "ordinaryUsageAllowed", "the ChatGPT reading")?.truthy()
    {
        return Ok(Some("ChatGPT ordinary usage is unavailable".into()));
    }
    if codex.iter().any(|percent| *percent >= threshold) {
        return Ok(Some("ChatGPT usage reached the quota stop".into()));
    }
    if let Some((weekly, five_hour)) = gemini(usage)? {
        if weekly.used_percent >= threshold {
            return Ok(Some(format!(
                "Gemini weekly usage reached the quota stop; the weekly window resets at {}",
                weekly.reset_time
            )));
        }
        if five_hour.used_percent >= GEMINI_FIVE_HOUR_STOP_PERCENT {
            return Ok(Some(format!(
                "the Gemini 5-hour window is nearly used up; it resets at {}",
                five_hour.reset_time
            )));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(text: &str) -> Value {
        pyjson::loads(text, Duplicates::KeepLast).unwrap()
    }

    #[test]
    fn used_keeps_each_finite_window_and_refuses_a_window_that_is_not_an_object() {
        let usage = reading(
            r#"{"claude": {"five_hour": {"utilization": 12}, "seven_day": {"utilization": null}, "extra": {}},
                "codex": {"rateLimits": {"primary": {"usedPercent": 40.5}, "secondary": {"usedPercent": true}}}}"#,
        );
        assert_eq!(used(&usage).unwrap(), (vec![12.0], vec![40.5]));
        assert_eq!(
            used(&reading(r#"{"claude": {"five_hour": 3}}"#)).unwrap_err(),
            "the Claude usage window five_hour is not an object"
        );
    }

    #[test]
    fn the_stop_follows_claude_then_the_sign_in_then_chatgpt() {
        let at = |text: &str| quota_stop(&reading(text), 95.0, 1_000_000.0, "review").unwrap();
        assert_eq!(
            at(r#"{"claude": {"five_hour": {"utilization": 95}}, "claude_sign_in_expires_at": 1}"#)
                .as_deref(),
            Some("Claude usage reached the quota stop")
        );
        assert_eq!(
            at(r#"{"claude": {"five_hour": {"utilization": 94.9}}, "claude_sign_in_expires_at": 1000000000}"#).as_deref(),
            Some("the stored Claude sign-in expires within half an hour; renew it while no review runs")
        );
        assert_eq!(
            at(
                r#"{"claude": {"five_hour": {"utilization": 1}}, "claude_sign_in_expires_at": 1801000000}"#
            ),
            None
        );
        assert_eq!(
            at(r#"{"codex": {"ordinaryUsageAllowed": false, "rateLimits": {"primary": {"usedPercent": 1}}}}"#).as_deref(),
            Some("ChatGPT ordinary usage is unavailable")
        );
        assert_eq!(
            at(r#"{"codex": {"ordinaryUsageAllowed": true, "rateLimits": {"secondary": {"usedPercent": 99}}}}"#).as_deref(),
            Some("ChatGPT usage reached the quota stop")
        );
    }

    #[test]
    fn a_limit_scoped_to_a_model_stops_only_that_model_and_keeps_only_what_says_how_much_is_used() {
        let kept = limits(&reading(
            r#"[{"kind": "weekly_scoped", "percent": 90, "resets_at": "2026-11-28T09:00:00Z", "account": "x",
                 "scope": {"model": {"display_name": "Fable", "org": "y"}, "other": 1}},
                {"kind": "weekly_all", "utilization": 40.5}, "not an entry"]"#,
        ));
        assert!(kept.py_eq(&reading(
            r#"[{"kind": "weekly_scoped", "percent": 90, "resets_at": "2026-11-28T09:00:00Z",
                 "scope": {"model": {"display_name": "Fable"}}},
                {"kind": "weekly_all", "utilization": 40.5}]"#
        )));
        let usage = |limits: &Value| {
            let mut usage = Object::default();
            usage.insert("claude_limits".into(), limits.clone());
            Value::Object(usage)
        };
        let at = |model: &str, threshold: f64| model_limit_stop(&usage(&kept), threshold, model);
        assert_eq!(
            at("claude-fable-5-1", 90.0).as_deref(),
            Some(
                "the plan's Fable limit (weekly_scoped) reads 90%, at or over the quota stop, so no claude-fable-5-1 \
                 review starts; it resets at 2026-11-28T09:00:00Z"
            )
        );
        assert_eq!(at("claude-fable-5-1", 90.1), None);
        assert_eq!(
            at("claude-opus-5-5", 10.0),
            None,
            "the overall limit has no model scope"
        );
        assert_eq!(at("claude-fablefish-1", 10.0), None);
        let named = reading(
            r#"[{"kind": "weekly_scoped", "utilization": 99.5, "scope": {"model": {"id": "Opus 5.5"}}},
                {"kind": "weekly_scoped", "percent": null, "scope": {"model": {"display_name": "Sonnet"}}}]"#,
        );
        assert!(model_limit_stop(&usage(&named), 95.0, "claude-opus-5-5").is_some());
        assert_eq!(
            model_limit_stop(&usage(&named), 0.0, "claude-sonnet-5-5"),
            None
        );
        assert_eq!(
            model_limit_stop(&reading("{}"), 0.0, "claude-fable-5-1"),
            None
        );
    }

    #[test]
    fn a_rate_limited_or_failing_endpoint_is_retried_with_backoff_and_then_reported_transient() {
        use std::cell::RefCell;
        let slept = RefCell::new(Vec::new());
        let sleep = |seconds: f64| slept.borrow_mut().push(seconds);
        let answers = RefCell::new(vec![
            Err(Call::Transient {
                message: "HTTP Error 429: Too Many Requests".into(),
                retry_after: Some(2.0),
            }),
            Err(Call::Transient {
                message: "HTTP Error 503: Service Unavailable".into(),
                retry_after: Some(120.0),
            }),
            Err(Call::Transient {
                message: "HTTP Error 429: Too Many Requests".into(),
                retry_after: Some(3600.0),
            }),
            Ok("{}".to_string()),
        ]);
        let call = || answers.borrow_mut().remove(0);
        assert_eq!(retried(call, &sleep).unwrap(), "{}");
        assert_eq!(
            *slept.borrow(),
            [5.0, 120.0, 300.0],
            "Retry-After counts up to 300 s"
        );
        slept.borrow_mut().clear();
        let refused = retried::<String>(
            || {
                Err(Call::Transient {
                    message: "HTTP Error 429: Too Many Requests".into(),
                    retry_after: None,
                })
            },
            &sleep,
        )
        .unwrap_err();
        assert_eq!(*slept.borrow(), RETRY_SECONDS);
        assert!(refused.transient && !refused.sign_in);
        assert_eq!(
            refused.message,
            "HTTP Error 429: Too Many Requests, after 4 retries"
        );
        slept.borrow_mut().clear();
        let failed = retried::<String>(
            || {
                Err(Call::Unauthorized(
                    "HTTP Error 401: Unauthorized".into(),
                    Some(60.0),
                ))
            },
            &sleep,
        )
        .unwrap_err();
        assert!(slept.borrow().is_empty() && !failed.transient);
        assert_eq!(failed.rejected_expiry, Some(60.0));
    }

    #[test]
    fn each_claude_window_and_the_sign_in_can_have_a_stop_of_its_own() {
        let usage = reading(
            r#"{"claude": {"five_hour": {"utilization": 61}, "seven_day": {"utilization": 80}},
                "claude_sign_in_expires_at": 2400000}"#,
        );
        let stops = |five_hour: f64, weekly: f64, margin: f64| Stops {
            quota: 95.0,
            five_hour,
            weekly,
            sign_in_margin: margin,
        };
        let at = |stops: Stops| quota_stops(&usage, &stops, 0.0, "review").unwrap();
        assert_eq!(at(stops(95.0, 95.0, 1800.0)), None);
        assert_eq!(
            at(stops(61.0, 95.0, 1800.0)).as_deref(),
            Some("Claude usage reached the quota stop")
        );
        assert_eq!(
            at(stops(95.0, 80.0, 1800.0)).as_deref(),
            Some("Claude usage reached the quota stop")
        );
        assert_eq!(
            at(stops(95.0, 95.0, 2700.0)).as_deref(),
            Some(
                "the stored Claude sign-in expires within 45 minutes; renew it while no review runs"
            )
        );
        assert_eq!(
            quota_stop(&usage, 95.0, 0.0, "review").unwrap(),
            at(Stops::uniform(95.0))
        );
    }

    const GEMINI: &str = r#"{"description": "Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen, Orchestrator (Neon), Orchestrator (Carbon), Orchestrator (Argon)",
        "buckets": [{"window": "weekly", "remaining_fraction": 1, "reset_time": "2026-12-13T09:21:53Z"},
                    {"window": "5h", "remaining_fraction": 1, "reset_time": "2026-12-06T14:21:53Z"}]}"#;
    const CLAUDE: &str = r#"{"description": "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5",
        "buckets": [{"window": "weekly", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z"},
                    {"window": "5h", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z"}]}"#;

    fn usage_output(groups: &[&str]) -> String {
        format!(
            r#"{{"status": "SUCCESS", "response": "Gemini\tweekly\t100%", "command": {{"data": {{"description": "Model quota", "groups": [{}]}}}}}}"#,
            groups.join(", ")
        )
    }

    fn gemini_reading(weekly: &str, five_hour: &str) -> Value {
        reading(&format!(
            r#"{{"antigravity": {{"description": "Models within this group: Gemini 4 Neon",
                "buckets": [{{"window": "5h", "remaining_fraction": {five_hour}, "reset_time": "2026-12-06T14:21:53Z"}},
                            {{"window": "weekly", "remaining_fraction": {weekly}, "reset_time": "2026-12-13T09:21:53Z"}}]}}}}"#
        ))
    }

    fn pin(name: &str) -> Pinned {
        Pinned {
            name: name.into(),
            path: name.into(),
            version: "1.5.22".into(),
        }
    }

    #[test]
    fn the_gemini_group_is_the_one_that_lists_a_gemini_model_wherever_it_stands() {
        let gemini = reading(GEMINI);
        for groups in [[GEMINI, CLAUDE], [CLAUDE, GEMINI]] {
            assert!(gemini_group(&usage_output(&groups)).unwrap().py_eq(&gemini));
        }
        assert_eq!(
            gemini_group(&usage_output(&[CLAUDE])).unwrap_err(),
            "no Antigravity model group lists a Gemini model"
        );
        assert_eq!(
            gemini_group(&usage_output(&[GEMINI, CLAUDE, GEMINI])).unwrap_err(),
            "2 Antigravity model groups list a Gemini model"
        );
        assert_eq!(
            gemini_group(r#"{"status": "ERROR"}"#).unwrap_err(),
            "antigravity usage reported status ERROR"
        );
        assert_eq!(
            gemini_group(r#"{"status": "SUCCESS", "command": {}}"#).unwrap_err(),
            "the Antigravity usage reading has no list of model groups"
        );
    }

    #[test]
    fn gemini_weekly_usage_stops_at_the_quota_and_the_five_hour_window_only_when_nearly_used_up() {
        let at = |weekly: &str, five_hour: &str| {
            quota_stop(
                &gemini_reading(weekly, five_hour),
                40.0,
                1_000_000.0,
                "review",
            )
            .unwrap()
        };
        assert_eq!(
            at("0.6", "1").as_deref(),
            Some(
                "Gemini weekly usage reached the quota stop; the weekly window resets at 2026-12-13T09:21:53Z"
            )
        );
        assert_eq!(at("0.61", "0.5"), None);
        assert_eq!(at("0.61", "0.11"), None);
        assert_eq!(
            at("0.61", "0.1").as_deref(),
            Some("the Gemini 5-hour window is nearly used up; it resets at 2026-12-06T14:21:53Z")
        );
        assert_eq!(
            at("1", "0")
                .as_deref()
                .map(|why| why.starts_with("the Gemini 5-hour")),
            Some(true)
        );
    }

    #[test]
    fn an_antigravity_queue_needs_a_whole_gemini_reading_while_an_unknown_client_stays_silent() {
        let error = |usage: Value| checked(&[pin("antigravity")], usage).unwrap_err().message;
        assert_eq!(
            error(reading(r#"{"at": "2026-12-06T09:00:00Z"}"#)),
            "no usage window was reported for antigravity"
        );
        assert_eq!(
            error(gemini_reading("1.5", "1")),
            "the Gemini weekly bucket has no remaining_fraction from 0 to 1"
        );
        assert_eq!(
            error(gemini_reading("0.5", "null")),
            "the Gemini 5h bucket has no remaining_fraction from 0 to 1"
        );
        assert_eq!(
            error(reading(
                r#"{"antigravity": {"buckets": [{"window": "weekly", "remaining_fraction": 1, "reset_time": "x"}]}}"#
            )),
            "the Gemini reading has no single 5h bucket"
        );
        let usage = gemini_reading("1", "1");
        assert!(checked(&[pin("antigravity")], usage.clone()).is_ok());
        assert_eq!(
            checked(&[pin("antigravity"), pin("other")], usage)
                .unwrap_err()
                .message,
            "no usage window was reported for other"
        );
    }

    #[test]
    fn the_gemini_reading_runs_in_a_fresh_home_holding_only_the_sign_in_and_removes_it() {
        let root = std::env::temp_dir().join(format!("meters-antigravity-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source_home = root.join("source-home");
        let token = source_home.join(".gemini/antigravity-cli/antigravity-oauth-token");
        std::fs::create_dir_all(token.parent().unwrap()).unwrap();
        std::fs::write(&token, "sign-in").unwrap();
        let homes = root.join("homes");
        let output = root.join("output.json");
        std::fs::write(&output, usage_output(&[CLAUDE, GEMINI])).unwrap();
        let client = root.join("antigravity");
        let source = root.join("antigravity.sh");
        // See the Codex test: the client is copied in a child so that no writer of it stays open here (ETXTBSY).
        let install = |exit: u8| {
            std::fs::write(
                &source,
                format!(
                    "#!/bin/sh\necho \"$HOME\" >> '{homes}'\n[ \"$*\" = 'usage --json' ] || exit 9\n\
                     cd \"$HOME\" && [ \"$(find . | sort | tr '\\n' ' ')\" = '. ./.gemini ./.gemini/antigravity-cli ./.gemini/antigravity-cli/antigravity-oauth-token ' ] || exit 8\n\
                     token=.gemini/antigravity-cli/antigravity-oauth-token\n\
                     mode=$(stat -c %a \"$token\" 2>/dev/null || stat -f %Lp \"$token\") || exit 7\n\
                     [ \"$mode\" = 600 ] || exit 7\n\
                     [ \"$(cat \"$token\")\" = sign-in ] || exit 6\n\
                     cat '{output}'\nexit {exit}\n",
                    homes = homes.display(),
                    output = output.display(),
                ),
            )
            .unwrap();
            assert!(
                Command::new("cp")
                    .arg(&source)
                    .arg(&client)
                    .status()
                    .unwrap()
                    .success()
            );
            std::fs::set_permissions(&client, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let pinned = Pinned {
            name: "antigravity".into(),
            path: client.clone(),
            version: "1.5.22".into(),
        };
        install(0);
        let env = |name: &str, value: &Path| vec![(name.to_string(), value.display().to_string())];
        let usage = meters(std::slice::from_ref(&pinned), &env("HOME", &source_home)).unwrap();
        assert!(get(&usage, "antigravity").py_eq(&reading(GEMINI)));
        let elsewhere = root.join("elsewhere");
        assert_eq!(
            meters(
                std::slice::from_ref(&pinned),
                &env("BENCH_ANTIGRAVITY_OAUTH_TOKEN", &elsewhere)
            )
            .unwrap_err()
            .message,
            format!(
                "Antigravity OAuth token from BENCH_ANTIGRAVITY_OAUTH_TOKEN is missing at {}",
                elsewhere.display()
            )
        );
        for (name, value, refusal) in [
            (
                "BENCH_ANTIGRAVITY_OAUTH_TOKEN",
                "token",
                "BENCH_ANTIGRAVITY_OAUTH_TOKEN is the relative path token; give an absolute one",
            ),
            (
                "HOME",
                "home",
                r#"HOME is "home", not an absolute path, so the Antigravity sign-in cannot be found"#,
            ),
        ] {
            assert_eq!(
                meters(std::slice::from_ref(&pinned), &env(name, Path::new(value)))
                    .unwrap_err()
                    .message,
                refusal
            );
        }
        install(3);
        assert_eq!(
            antigravity(&pinned, &token, &mut Object::default()).unwrap_err(),
            "antigravity usage --json exited with exit status: 3"
        );
        let used: Vec<String> = std::fs::read_to_string(&homes)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(used.len(), 2, "a missing sign-in starts no client");
        for home in used {
            assert!(!Path::new(&home).exists(), "{home} was left behind");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_meter_home_left_behind_by_a_failed_read_is_reported_with_the_read_error() {
        if nix::unistd::geteuid().is_root() {
            return;
        }
        let root = std::env::temp_dir().join(format!("meters-kept-home-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let token = root.join("antigravity-oauth-token");
        std::fs::write(&token, "sign-in").unwrap();
        let homes = root.join("homes");
        let source = root.join("antigravity.sh");
        let client = root.join("antigravity");
        std::fs::write(
            &source,
            format!(
                "#!/bin/sh\necho \"$HOME\" > '{}'\nmkdir \"$HOME/locked\" && touch \"$HOME/locked/file\" && \
                 chmod 500 \"$HOME/locked\"\nexit 3\n",
                homes.display()
            ),
        )
        .unwrap();
        // See the Codex test: the client is copied in a child so that no writer of it stays open here (ETXTBSY).
        assert!(
            Command::new("cp")
                .arg(&source)
                .arg(&client)
                .status()
                .unwrap()
                .success()
        );
        std::fs::set_permissions(&client, std::fs::Permissions::from_mode(0o755)).unwrap();
        let pinned = Pinned {
            name: "antigravity".into(),
            path: client,
            version: "1.5.22".into(),
        };
        let error = antigravity(&pinned, &token, &mut Object::default()).unwrap_err();
        let home = PathBuf::from(std::fs::read_to_string(&homes).unwrap().trim());
        std::fs::set_permissions(home.join("locked"), std::fs::Permissions::from_mode(0o700))
            .unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(
            error.starts_with(&format!(
                "antigravity usage --json exited with exit status: 3; cannot remove {}: ",
                home.display()
            )),
            "{error}"
        );
    }

    #[test]
    fn a_missing_sign_in_is_unreadable_before_any_provider_call() {
        let home = std::env::temp_dir().join(format!("meters-home-{}", std::process::id()));
        let pinned = [Pinned {
            name: "claude".into(),
            path: "claude".into(),
            version: "9.9.9 (Claude Code)".into(),
        }];
        let error = read(&pinned, &[("HOME".into(), home.display().to_string())]).unwrap_err();
        assert!(error.sign_in, "{}", error.message);
        assert!(error.message.starts_with(&format!(
            "cannot read {}/.claude/.credentials.json: ",
            home.display()
        )));
    }

    #[test]
    fn a_codex_reading_comes_from_the_app_server_and_a_silent_window_is_unreadable() {
        let root = std::env::temp_dir().join(format!("meters-codex-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let server = root.join("codex");
        let source = root.join("codex.sh");
        // A spawn on another test thread holds a copy of this process's open files until it execs, and Linux will
        // not run a file open for writing (ETXTBSY). Copying in a child keeps every writer of the server out of here.
        let install = |limits: &str| {
            std::fs::write(
                &source,
                format!(
                    "#!/bin/sh\nread line\necho '{{\"id\": 1, \"result\": {{}}}}'\nread line\nread line\n\
                     echo '{{\"method\": \"note\"}}'\necho '{{\"id\": 2, \"result\": {{\"ordinaryUsageAllowed\": true, \"rateLimits\": {limits}}}}}'\n\
                     sleep 30\n"
                ),
            )
            .unwrap();
            assert!(
                Command::new("cp")
                    .arg(&source)
                    .arg(&server)
                    .status()
                    .unwrap()
                    .success()
            );
            std::fs::set_permissions(&server, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
        };
        let pinned = [Pinned {
            name: "codex".into(),
            path: server.clone(),
            version: "0.1.0".into(),
        }];
        install(r#"{"primary": {"usedPercent": 7}}"#);
        let usage = read(&pinned, &[]).unwrap();
        assert_eq!(used(&usage).unwrap(), (vec![], vec![7.0]));
        install("{}");
        assert_eq!(
            read(&pinned, &[]).unwrap_err().message,
            "no usage window was reported for codex"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
