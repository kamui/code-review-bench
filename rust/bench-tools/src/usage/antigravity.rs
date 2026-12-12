//! `usage antigravity`: sum and price the billed requests of Antigravity CLI `transcript_full.jsonl` logs.
//!
//! Antigravity CLI writes one `transcript_full.jsonl` per conversation (root and each subagent) under
//! `$HOME/.gemini/antigravity-cli/brain/<conversation_id>/.system_generated/logs/transcript_full.jsonl`.
//! Each billed model response is a `PLANNER_RESPONSE` record with `step_index`, `model` (e.g.
//! `gemini-4-neon-high`), `input_tokens` (uncached input), `cache_read_tokens` (cached input), and
//! `output_tokens` (which includes thinking tokens). Repeated records for the same `step_index` count once,
//! the last one winning. An optional `stdout.jsonl` stream supplies per-step `thinking_tokens` for the root
//! conversation when present.

use super::{Count, Outcome, checked_sum, count, int, thousands};
use crate::pyjson::{self, Duplicates, Object, Value};
use crate::pytext::{self, PyPath};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

const PROGRAM: &str = "bench-tools usage";

const EFFORT_SUFFIXES: [&str; 5] = ["xhigh", "high", "medium", "low", "max"];

/// Split an Antigravity model slug (e.g. `gemini-4-neon-high`) into `(base_model, Some(effort))`.
/// Slugs without a known effort suffix keep the full slug and return `None` for effort.
pub fn split_model_effort(slug: &str) -> (String, Option<String>) {
    for effort in EFFORT_SUFFIXES {
        let suffix = format!("-{effort}");
        if let Some(base) = slug.strip_suffix(&suffix)
            && !base.is_empty()
        {
            return (base.to_string(), Some(effort.to_string()));
        }
    }
    (slug.to_string(), None)
}

#[derive(Clone, Copy, Debug)]
pub struct Prices {
    pub input: f64,
    pub output: f64,
    pub cached_mult: f64,
}

pub enum Source {
    Paths(Vec<Vec<u8>>),
    Brain { brain_dir: Vec<u8> },
}

pub enum Output {
    Text,
    Json,
    Row(String),
}

pub struct Options {
    pub source: Source,
    pub stdout: Option<Vec<u8>>,
    pub prices: Prices,
    pub report: Option<Vec<u8>>,
    pub output: Output,
}

struct Request {
    step_index: u64,
    input: Count,
    cache_read: Count,
    output: Count,
    thinking: u64,
    tool_calls: u64,
}

struct Conversation {
    path: PyPath,
    requests: Vec<Request>,
    models: BTreeSet<String>,
    first: Option<i64>,
    last: Option<i64>,
}

#[derive(Default)]
struct Summary {
    turns: u64,
    tool_calls: u64,
    text_only_turns: u64,
    input: u64,
    cache_write: u64,
    cache_read: u64,
    output: u64,
    thinking: u64,
    models: BTreeSet<String>,
    wall_seconds: Option<u64>,
    cost: f64,
}

pub fn run(options: &Options) -> Outcome {
    match meter(options) {
        Ok(outcome) => outcome,
        Err(message) => Outcome::failure(2, &format!("{PROGRAM}: {message}")),
    }
}

/// Discover every `transcript_full.jsonl` under `brain_dir`, sorted by path.
pub fn discover_transcripts(brain_dir: &Path) -> Result<Vec<PyPath>, String> {
    let entries = match std::fs::read_dir(brain_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!("{}: {error}", brain_dir.display()));
        }
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", brain_dir.display()))?;
        let candidate = entry
            .path()
            .join(".system_generated/logs/transcript_full.jsonl");
        if candidate.is_file() {
            found.push(PyPath::new(candidate.as_os_str().as_encoded_bytes()));
        }
    }
    found.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
    Ok(found)
}

fn conversation_id_of(path: &PyPath) -> Option<String> {
    // .../<conversation_id>/.system_generated/logs/transcript_full.jsonl
    let p = path.to_path_buf();
    let logs = p.parent()?;
    let sys = logs.parent()?;
    let conv = sys.parent()?;
    conv.file_name()
        .and_then(|name| name.to_str())
        .map(String::from)
}

/// Read per-(conversation_id, step_index) thinking_tokens from an optional Antigravity `stdout.jsonl`.
fn read_stdout_thinking(path: Option<&[u8]>) -> Result<HashMap<(String, u64), u64>, String> {
    let mut map = HashMap::new();
    let Some(raw) = path else {
        return Ok(map);
    };
    let p = PyPath::new(raw);
    if !p.is_file() {
        return Ok(map);
    }
    let text = pytext::read_text(&p).map_err(|error| match error {
        pytext::ReadError::Os(message) => message,
        pytext::ReadError::Decode(message) => format!("{}: {message}", p.display()),
    })?;
    for line in text.lines() {
        if pytext::strip(line).is_empty() {
            continue;
        }
        let Ok(Value::Object(record)) = pyjson::loads(line, Duplicates::KeepLast) else {
            continue;
        };
        if record.get("event").and_then(Value::as_str) != Some("step_update") {
            continue;
        }
        let Some(Value::Object(su)) = record.get("step_update") else {
            continue;
        };
        if su.get("state").and_then(Value::as_str) != Some("DONE")
            || su.get("step_type").and_then(Value::as_str) != Some("agent_response")
        {
            continue;
        }
        let Some(conv) = su.get("conversation_id").and_then(Value::as_str) else {
            continue;
        };
        let Some(step) = su.get("step_index").and_then(|v| match v {
            Value::Int(d) => d.parse::<u64>().ok(),
            _ => None,
        }) else {
            continue;
        };
        if let Some(Value::Object(usage)) = su.get("usage")
            && let Count::Known(thinking) = count(usage.get("thinking_tokens"))
        {
            map.insert((conv.to_string(), step), thinking);
        }
    }
    Ok(map)
}

fn read_conversation(
    path: PyPath,
    thinking_map: &HashMap<(String, u64), u64>,
) -> Result<Conversation, String> {
    let text = pytext::read_text(&path).map_err(|error| match error {
        pytext::ReadError::Os(message) => message,
        pytext::ReadError::Decode(message) => format!("{}: {message}", path.display()),
    })?;
    let conv_id = conversation_id_of(&path).unwrap_or_default();
    let shown = path.display();
    let mut conv = Conversation {
        path,
        requests: Vec::new(),
        models: BTreeSet::new(),
        first: None,
        last: None,
    };
    let mut by_step: HashMap<u64, usize> = HashMap::new();
    for (index, line) in text.split_inclusive('\n').enumerate() {
        if pytext::strip(line).is_empty() {
            continue;
        }
        let location = format!("{shown}:{}", index + 1);
        let record = match pyjson::loads(line, Duplicates::KeepLast) {
            Ok(Value::Object(record)) => record,
            Ok(_) => return Err(format!("{location}: transcript line is not an object")),
            Err(pyjson::ParseError::Syntax { message, .. }) => {
                return Err(format!("{location}: malformed JSON ({message})"));
            }
            Err(error) => return Err(format!("{location}: malformed JSON ({error})")),
        };
        if let Some(time) = record
            .get("created_at")
            .and_then(Value::as_str)
            .and_then(super::timestamp_micros)
        {
            conv.first = Some(conv.first.map_or(time, |old| old.min(time)));
            conv.last = Some(conv.last.map_or(time, |old| old.max(time)));
        }
        if record.get("type").and_then(Value::as_str) != Some("PLANNER_RESPONSE") {
            continue;
        }
        if record.get("status").and_then(Value::as_str) != Some("DONE") {
            continue;
        }
        let step_index = match record.get("step_index") {
            Some(Value::Int(digits)) => digits
                .parse::<u64>()
                .map_err(|_| format!("{location}: invalid step_index"))?,
            _ => return Err(format!("{location}: PLANNER_RESPONSE missing step_index")),
        };
        match record.get("model") {
            Some(Value::Str(slug)) if !slug.is_empty() => {
                let (base, _) = split_model_effort(slug);
                conv.models.insert(base);
            }
            None | Some(Value::Null | Value::Str(_)) => {}
            Some(_) => return Err(format!("{location}: model must be a string")),
        }
        let tool_calls = match record.get("tool_calls") {
            None | Some(Value::Null) => 0,
            Some(Value::Array(items)) => items.len() as u64,
            Some(_) => return Err(format!("{location}: tool_calls must be a list")),
        };
        let cache_read = match record.get("cache_read_tokens") {
            None | Some(Value::Null) => Count::Known(0),
            other => count(other),
        };
        let req = Request {
            step_index,
            input: count(record.get("input_tokens")),
            cache_read,
            output: count(record.get("output_tokens")),
            thinking: thinking_map
                .get(&(conv_id.clone(), step_index))
                .copied()
                .unwrap_or(0),
            tool_calls,
        };
        match by_step.get(&step_index) {
            Some(&at) => conv.requests[at] = req,
            None => {
                by_step.insert(step_index, conv.requests.len());
                conv.requests.push(req);
            }
        }
    }
    Ok(conv)
}

fn meter(options: &Options) -> Result<Outcome, String> {
    let paths = match &options.source {
        Source::Paths(paths) => paths.iter().map(|raw| PyPath::new(raw)).collect(),
        Source::Brain { brain_dir } => {
            discover_transcripts(PyPath::new(brain_dir).to_path_buf().as_path())?
        }
    };
    let thinking_map = read_stdout_thinking(options.stdout.as_deref())?;
    let conversations = paths
        .into_iter()
        .map(|path| read_conversation(path, &thinking_map))
        .collect::<Result<Vec<_>, _>>()?;
    let report_bytes = match &options.report {
        Some(raw) => Some(
            std::fs::metadata(PyPath::new(raw).to_path_buf().as_path())
                .map(|metadata| metadata.len())
                .map_err(|error| pytext::os_error(&error, raw))?,
        ),
        None => None,
    };
    let mut total = Summary {
        wall_seconds: Some(0),
        ..Summary::default()
    };
    let mut threads = Vec::new();
    for conv in &conversations {
        let part = summarize(conv, &options.prices, &mut total.cost)?;
        add(&mut total, &part)?;
        threads.push((conv, part));
    }
    if total.turns == 0 {
        return Ok(Outcome {
            code: 1,
            stdout: b"no billed request found in the given transcripts\n".to_vec(),
            stderr: Vec::new(),
        });
    }
    let stdout = match &options.output {
        Output::Row(label) => format!(
            "{}\n",
            row(label, &total, report_bytes, options.prices.output)
        )
        .into_bytes(),
        Output::Json => {
            let mut data = Object::default();
            data.insert(
                "threads".into(),
                Value::Array(
                    threads
                        .iter()
                        .map(|(conv, part)| {
                            let mut entry = Object::default();
                            entry.insert("path".into(), Value::os_text(conv.path.as_bytes()));
                            thread_fields(&mut entry, part);
                            Value::Object(entry)
                        })
                        .collect(),
                ),
            );
            data.insert("total".into(), Value::Object(total_fields(&total)));
            data.insert(
                "prices".into(),
                Value::Object(prices_fields(&options.prices)),
            );
            data.insert("report_bytes".into(), report_bytes.map_or(Value::Null, int));
            let text = pyjson::dumps(
                &Value::Object(data),
                &pyjson::Dumps {
                    indent: Some(2),
                    ..pyjson::Dumps::default()
                },
            );
            format!("{text}\n").into_bytes()
        }
        Output::Text => {
            let mut out = Vec::new();
            for (conv, part) in &threads {
                out.extend_from_slice(conv.path.as_bytes());
                out.extend_from_slice(text_line(part).as_bytes());
            }
            out.extend_from_slice(b"TOTAL");
            out.extend_from_slice(text_line(&total).as_bytes());
            out
        }
    };
    Ok(Outcome::success(stdout))
}

fn summarize(
    conv: &Conversation,
    prices: &Prices,
    running_total: &mut f64,
) -> Result<Summary, String> {
    let shown = conv.path.display();
    let mut part = Summary {
        turns: conv.requests.len() as u64,
        models: conv.models.clone(),
        wall_seconds: match (conv.first, conv.last) {
            (Some(first), Some(last)) => {
                Some(u64::try_from((last - first) / 1_000_000).unwrap_or(0))
            }
            _ => None,
        },
        ..Summary::default()
    };
    for request in &conv.requests {
        let location = format!("{shown}: step {}", request.step_index);
        let input = require(&request.input, "input_tokens", &location)?;
        let cache_read = require(&request.cache_read, "cache_read_tokens", &location)?;
        let output = require(&request.output, "output_tokens", &location)?;
        part.input = checked_sum(part.input, input)?;
        part.cache_read = checked_sum(part.cache_read, cache_read)?;
        part.output = checked_sum(part.output, output)?;
        part.thinking = checked_sum(part.thinking, request.thinking)?;
        part.tool_calls = checked_sum(part.tool_calls, request.tool_calls)?;
        part.text_only_turns += u64::from(request.tool_calls == 0);
    }
    part.cost = (part.input as f64 * prices.input
        + part.cache_read as f64 * prices.input * prices.cached_mult
        + part.output as f64 * prices.output)
        / 1_000_000.0;
    if !part.cost.is_finite() {
        return Err(format!("{shown}: cost must be finite"));
    }
    *running_total += part.cost;
    Ok(part)
}

fn require(value: &Count, field: &str, location: &str) -> Result<u64, String> {
    match value {
        Count::Known(count) => Ok(*count),
        Count::Absent => Err(format!("{location} missing {field}")),
        Count::Invalid => Err(format!("{location} has invalid {field}")),
    }
}

fn add(total: &mut Summary, part: &Summary) -> Result<(), String> {
    total.turns = checked_sum(total.turns, part.turns)?;
    total.tool_calls = checked_sum(total.tool_calls, part.tool_calls)?;
    total.text_only_turns = checked_sum(total.text_only_turns, part.text_only_turns)?;
    total.input = checked_sum(total.input, part.input)?;
    total.cache_write = checked_sum(total.cache_write, part.cache_write)?;
    total.cache_read = checked_sum(total.cache_read, part.cache_read)?;
    total.output = checked_sum(total.output, part.output)?;
    total.thinking = checked_sum(total.thinking, part.thinking)?;
    total.models.extend(part.models.iter().cloned());
    total.wall_seconds = Some(checked_sum(
        total.wall_seconds.unwrap_or(0),
        part.wall_seconds.unwrap_or(0),
    )?);
    Ok(())
}

fn counts(part: &Summary) -> [(&'static str, u64); 8] {
    [
        ("turns", part.turns),
        ("tool_calls", part.tool_calls),
        ("text_only_turns", part.text_only_turns),
        ("input", part.input),
        ("cache_write", part.cache_write),
        ("cache_read", part.cache_read),
        ("output", part.output),
        ("thinking", part.thinking),
    ]
}

fn models(part: &Summary) -> Value {
    Value::Array(
        part.models
            .iter()
            .map(|model| Value::Str(model.clone()))
            .collect(),
    )
}

fn thread_fields(entry: &mut Object, part: &Summary) {
    for (name, value) in counts(part) {
        entry.insert(name.into(), int(value));
    }
    entry.insert("models".into(), models(part));
    entry.insert(
        "wall_seconds".into(),
        part.wall_seconds.map_or(Value::Null, int),
    );
    entry.insert("cost".into(), Value::Float(part.cost));
}

fn total_fields(total: &Summary) -> Object {
    let mut entry: Object = counts(total)
        .into_iter()
        .map(|(name, value)| (name.to_string(), int(value)))
        .collect();
    entry.insert("cost".into(), Value::Float(total.cost));
    entry.insert("models".into(), models(total));
    entry.insert("wall_seconds".into(), int(total.wall_seconds.unwrap_or(0)));
    entry
}

fn prices_fields(prices: &Prices) -> Object {
    let mut entry = Object::default();
    entry.insert("input".into(), Value::Float(prices.input));
    entry.insert("output".into(), Value::Float(prices.output));
    entry.insert("cached_mult".into(), Value::Float(prices.cached_mult));
    entry
}

fn wall(seconds: Option<u64>) -> String {
    match seconds {
        None => "—".to_string(),
        Some(total) => {
            let hours = total / 3600;
            let minutes = (total % 3600) / 60;
            let secs = total % 60;
            if hours > 0 {
                format!("{hours}:{minutes:02}:{secs:02}")
            } else {
                format!("{minutes}:{secs:02}")
            }
        }
    }
}

fn text_line(part: &Summary) -> String {
    let model = if part.models.is_empty() {
        "—".to_string()
    } else {
        part.models.iter().cloned().collect::<Vec<_>>().join(", ")
    };
    format!(
        "  model={model} turns={} tools={} input={} cache_read={} output={} thinking={} wall={} cost=${:.4}\n",
        part.turns,
        part.tool_calls,
        thousands(part.input),
        thousands(part.cache_read),
        thousands(part.output),
        thousands(part.thinking),
        wall(part.wall_seconds),
        part.cost,
    )
}

fn row(label: &str, total: &Summary, report_bytes: Option<u64>, output_price: f64) -> String {
    let model = if total.models.is_empty() {
        "—".to_string()
    } else {
        total.models.iter().cloned().collect::<Vec<_>>().join(", ")
    };
    let (report_cell, shaped_cell) = match report_bytes {
        Some(bytes) => {
            let est = bytes / 4;
            let excess = total.output.saturating_sub(est);
            let shaped = (total.cost - excess as f64 * output_price / 1_000_000.0).max(0.0);
            (thousands(est), format!("**{shaped:.2}**"))
        }
        None => ("—".to_string(), "—".to_string()),
    };
    super::table_row([
        label.to_string(),
        model,
        thousands(total.turns),
        thousands(total.tool_calls),
        thousands(total.text_only_turns),
        thousands(total.input),
        thousands(total.cache_write),
        thousands(total.cache_read),
        thousands(total.output),
        thousands(total.thinking),
        wall(total.wall_seconds),
        format!("{:.2}", total.cost),
        report_cell,
        shaped_cell,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_model_and_effort_slugs() {
        assert_eq!(
            split_model_effort("gemini-4-neon-high"),
            ("gemini-4-neon".to_string(), Some("high".to_string()))
        );
        assert_eq!(
            split_model_effort("gemini-4-neon-xhigh"),
            ("gemini-4-neon".to_string(), Some("xhigh".to_string()))
        );
        assert_eq!(
            split_model_effort("gemini-4-neon-low"),
            ("gemini-4-neon".to_string(), Some("low".to_string()))
        );
        assert_eq!(
            split_model_effort("gemini-4-neon"),
            ("gemini-4-neon".to_string(), None)
        );
    }

    #[test]
    fn meters_root_and_subagent_conversations() {
        let dir = std::env::temp_dir().join(crate::evidence::random_name("agy-usage-"));
        let root_logs = dir.join("conv-root/.system_generated/logs");
        let sub_logs = dir.join("conv-sub/.system_generated/logs");
        std::fs::create_dir_all(&root_logs).unwrap();
        std::fs::create_dir_all(&sub_logs).unwrap();
        std::fs::write(
            root_logs.join("transcript_full.jsonl"),
            concat!(
                r#"{"step_index":0,"type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T08:00:00Z","content":"hi"}"#,
                "\n",
                r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T08:00:02Z","model":"gemini-4-neon-high","input_tokens":100000,"cache_read_tokens":0,"output_tokens":1000,"tool_calls":[{"name":"run_command","args":{"CommandLine":"git diff"}}]}"#,
                "\n",
                r#"{"step_index":3,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T08:00:10Z","model":"gemini-4-neon-high","input_tokens":50000,"cache_read_tokens":200000,"output_tokens":2000}"#,
                "\n"
            ),
        )
        .unwrap();
        std::fs::write(
            sub_logs.join("transcript_full.jsonl"),
            concat!(
                r#"{"step_index":0,"type":"SYSTEM_MESSAGE","status":"DONE","created_at":"2026-12-02T08:00:03Z","content":"sub"}"#,
                "\n",
                r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T08:00:06Z","model":"gemini-4-neon-high","input_tokens":50000,"cache_read_tokens":0,"output_tokens":1000}"#,
                "\n"
            ),
        )
        .unwrap();
        let stdout_path = dir.join("stdout.jsonl");
        std::fs::write(
            &stdout_path,
            concat!(
                r#"{"event":"step_update","step_update":{"conversation_id":"conv-root","step_index":1,"state":"DONE","step_type":"agent_response","usage":{"thinking_tokens":400}}}"#,
                "\n",
                r#"{"event":"step_update","step_update":{"conversation_id":"conv-root","step_index":3,"state":"DONE","step_type":"agent_response","usage":{"thinking_tokens":800}}}"#,
                "\n"
            ),
        )
        .unwrap();
        let outcome = run(&Options {
            source: Source::Brain {
                brain_dir: dir.as_os_str().as_encoded_bytes().to_vec(),
            },
            stdout: Some(stdout_path.as_os_str().as_encoded_bytes().to_vec()),
            prices: Prices {
                input: 3.0,
                output: 15.0,
                cached_mult: 0.05,
            },
            report: None,
            output: Output::Json,
        });
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.stderr)
        );
        let parsed = pyjson::loads(
            &String::from_utf8(outcome.stdout).unwrap(),
            Duplicates::KeepLast,
        )
        .unwrap();
        let total = parsed
            .as_object()
            .unwrap()
            .get("total")
            .unwrap()
            .as_object()
            .unwrap();
        assert_eq!(total.get("turns").unwrap().py_str(), "3");
        assert_eq!(total.get("tool_calls").unwrap().py_str(), "1");
        assert_eq!(total.get("text_only_turns").unwrap().py_str(), "2");
        assert_eq!(total.get("input").unwrap().py_str(), "200000");
        assert_eq!(total.get("cache_read").unwrap().py_str(), "200000");
        assert_eq!(total.get("output").unwrap().py_str(), "4000");
        assert_eq!(total.get("thinking").unwrap().py_str(), "1200");
        // Cost: (200k * 3.0 + 200k * 0.15 + 4k * 15.0) / 1e6 = (0.60 + 0.03 + 0.06) = 0.69
        let cost: f64 = total.get("cost").unwrap().py_str().parse().unwrap();
        assert!((cost - 0.69).abs() < 1e-9, "cost={cost}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
