use super::get;
use crate::pyjson::{self, Duplicates, Value};
use std::fs::File;
use std::io::{self, Read};
use std::time::{Duration, Instant};

pub(crate) const DEFAULT_INACTIVITY_SECONDS: u64 = 600;
pub(crate) const INACTIVITY: &str = "inactivity-timeout";
pub(crate) const MALFORMED_EDIT: &str = "malformed-verdict-edit";
pub(super) const OVERALL_TIMEOUT: &str = "overall-timeout";
const MAX_EVENT_BYTES: usize = 1024 * 1024;

pub(super) struct Watchdog {
    stdout: File,
    line: Vec<u8>,
    oversized: bool,
    start: Instant,
    last_progress: Instant,
    inactivity: Duration,
    overall: Duration,
}

impl Watchdog {
    pub(super) fn new(stdout: File, now: Instant, inactivity: Duration, overall: Duration) -> Self {
        Self {
            stdout,
            line: Vec::new(),
            oversized: false,
            start: now,
            last_progress: now,
            inactivity,
            overall,
        }
    }

    pub(super) fn termination(&mut self, now: Instant) -> io::Result<Option<&'static str>> {
        if now.duration_since(self.start) >= self.overall {
            return Ok(Some(OVERALL_TIMEOUT));
        }
        let mut buffer = [0; 64 * 1024];
        let read = self.stdout.read(&mut buffer)?;
        for part in buffer[..read].split_inclusive(|byte| *byte == b'\n') {
            self.oversized |= self.line.len() + part.len() > MAX_EVENT_BYTES;
            if !self.oversized {
                self.line.extend_from_slice(part);
            }
            if part.ends_with(b"\n") {
                if !self.oversized && progress(&self.line) {
                    self.last_progress = now;
                }
                self.line.clear();
                self.oversized = false;
            }
        }
        Ok((now.duration_since(self.last_progress) >= self.inactivity).then_some(INACTIVITY))
    }
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    get(value, key).and_then(Value::as_str)
}

fn progress(line: &[u8]) -> bool {
    let Some(event) = std::str::from_utf8(line)
        .ok()
        .and_then(|text| pyjson::loads(text, Duplicates::KeepLast).ok())
    else {
        return false;
    };
    match field(&event, "type") {
        Some("thread.started" | "turn.started" | "turn.completed") => true,
        Some("item.started" | "item.updated" | "item.completed") => get(&event, "item")
            .is_some_and(|item| match field(item, "type") {
                Some("agent_message" | "reasoning") => {
                    field(item, "text").is_some_and(|text| !text.trim().is_empty())
                }
                Some("mcp_tool_call" | "todo_list") => true,
                _ => false,
            }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::{TempDir, system_temp};
    use std::io::Write;

    fn log() -> (TempDir, File, File) {
        let dir = TempDir::new(&system_temp(), "astra-watchdog-").unwrap();
        let path = dir.path.to_path_buf().join("stdout.jsonl");
        let writer = File::create(&path).unwrap();
        let reader = File::open(&path).unwrap();
        (dir, writer, reader)
    }

    #[test]
    fn visible_progress_extends_inactivity_without_extending_the_overall_timeout() {
        let (_dir, mut output, reader) = log();
        let start = Instant::now();
        let secs = Duration::from_secs;
        let mut watchdog = Watchdog::new(reader, start, secs(10), secs(25));
        writeln!(output, r#"{{"type":"turn.started"}}"#).unwrap();
        assert_eq!(watchdog.termination(start).unwrap(), None);
        write!(
            output,
            r#"{{"type":"item.completed","item":{{"type":"reasoning","#
        )
        .unwrap();
        assert_eq!(watchdog.termination(start + secs(8)).unwrap(), None);
        writeln!(output, r#""text":"Examining the call"}}}}"#).unwrap();
        assert_eq!(watchdog.termination(start + secs(9)).unwrap(), None);
        assert_eq!(watchdog.termination(start + secs(18)).unwrap(), None);
        writeln!(
            output,
            r#"{{"type":"item.completed","item":{{"type":"mcp_tool_call"}}}}"#
        )
        .unwrap();
        assert_eq!(watchdog.termination(start + secs(18)).unwrap(), None);
        assert_eq!(
            watchdog.termination(start + secs(25)).unwrap(),
            Some(OVERALL_TIMEOUT)
        );
    }

    #[test]
    fn whitespace_and_incomplete_events_do_not_keep_a_session_alive() {
        let (_dir, mut output, reader) = log();
        let start = Instant::now();
        let secs = Duration::from_secs;
        let mut watchdog = Watchdog::new(reader, start, secs(10), secs(25));
        writeln!(output, r#"{{"type":"thread.started"}}"#).unwrap();
        assert_eq!(watchdog.termination(start).unwrap(), None);
        writeln!(
            output,
            r#"{{"type":"item.updated","item":{{"type":"reasoning","text":" \t "}}}}"#
        )
        .unwrap();
        write!(output, r#"{{"type":"item.completed","item":"#).unwrap();
        output.write_all(&vec![b' '; MAX_EVENT_BYTES + 1]).unwrap();
        assert_eq!(watchdog.termination(start + secs(9)).unwrap(), None);
        assert_eq!(
            watchdog.termination(start + secs(10)).unwrap(),
            Some(INACTIVITY)
        );
    }
}
