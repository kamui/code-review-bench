//! Codex prints shell starts inside the issuing exec call, but records argv and cwd in the rollout
//! on completion, possibly many calls later. Only replace the JavaScript fallback when both streams
//! agree on the root thread, call count and every shell invocation, including repeated commands.
use super::{Calls, HashMap, Value, member, member_str, shlex};

pub(super) fn matched(stream: &[Value], rollout: &[Value]) -> Option<Vec<Calls>> {
    let first = stream.first()?;
    let meta = rollout.first()?;
    let thread = member_str(first, "thread_id")?;
    if member_str(first, "type") != Some("thread.started")
        || member_str(meta, "type") != Some("session_meta")
        || member_str(member(meta, "payload")?, "id")? != thread
    {
        return None;
    }
    let mut completed = HashMap::<Vec<String>, Vec<String>>::new();
    let mut expected = 0;
    for record in rollout {
        let payload = member(record, "payload")?;
        match (member_str(record, "type"), member_str(payload, "type")) {
            (Some("response_item"), Some("custom_tool_call"))
                if member_str(payload, "name") == Some("exec") =>
            {
                expected += 1
            }
            (Some("event_msg"), Some("item_completed")) => {
                let item = member(payload, "item")?;
                if member_str(item, "type") != Some("CommandExecution") {
                    continue;
                }
                let argv = member(item, "command")?
                    .as_array()?
                    .iter()
                    .map(|word| word.as_str().map(String::from))
                    .collect::<Option<Vec<_>>>()?;
                let [shell, flag, _] = argv.as_slice() else {
                    return None;
                };
                if !matches!(shell.as_str(), "/bin/bash" | "/bin/sh" | "/bin/zsh")
                    || !matches!(flag.as_str(), "-lc" | "-c")
                {
                    return None;
                }
                let cwd = member_str(item, "cwd")?.strip_prefix("file://")?;
                if !cwd.starts_with('/') || cwd.contains(['%', '?', '#']) {
                    return None;
                }
                completed.entry(argv).or_default().push(cwd.to_string());
            }
            _ => {}
        }
    }
    let mut groups = Vec::new();
    let mut active = None;
    for record in &stream[1..] {
        let kind = member_str(record, "type")?;
        if kind == "thread.started" {
            return None;
        }
        let Some(item) = member(record, "item") else {
            continue;
        };
        match (kind, member_str(item, "type")?) {
            ("item.started", "tool_call") if member_str(item, "tool") == Some("exec") => {
                if active.is_some() {
                    return None;
                }
                active = Some(member_str(item, "id")?);
                groups.push(Calls::new());
            }
            ("item.completed", "tool_call") if member_str(item, "tool") == Some("exec") => {
                if active.take()? != member_str(item, "id")? {
                    return None;
                }
            }
            ("item.started", "command_execution") => {
                active?;
                let argv = shlex::split(member_str(item, "command")?).ok()?;
                let dirs = completed.get_mut(&argv)?;
                let cwd = dirs.pop()?;
                if dirs.iter().any(|dir| *dir != cwd) {
                    return None;
                }
                groups.last_mut()?.push((argv[2].clone(), Some(cwd)));
            }
            _ => {}
        }
    }
    (!completed.is_empty()
        && active.is_none()
        && groups.len() == expected
        && completed.values().all(Vec::is_empty))
    .then_some(groups)
}
