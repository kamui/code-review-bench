//! Writing the `.json.gz` form that `packed` reads.

#![allow(
    dead_code,
    reason = "the packing example and the storage check use different parts"
)]

use crate::packed::{FORMAT, MARKER};
use bench_tools::sha256;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;

const MIN_LITERAL: usize = 128;

/// Every corpus and decision file is stored packed except the small digest vectors.
pub fn packable(name: &str) -> bool {
    name.ends_with(".json") && name != "digest-vectors.json"
}

/// The `[start, end)` byte ranges of every string literal in `text`, quotes included.
fn literals(text: &str) -> Result<Vec<(usize, usize)>, String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'"' {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        loop {
            match bytes.get(end) {
                None => return Err("unterminated string".to_string()),
                Some(b'"') => break,
                Some(b'\\') => end += 2,
                Some(_) => end += 1,
            }
        }
        found.push((at, end + 1));
        at = end + 1;
    }
    Ok(found)
}

pub fn pack(text: &str) -> Result<String, String> {
    if text.contains(MARKER) {
        return Err(format!("the file already holds {MARKER}"));
    }
    let found = literals(text)?;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for &(start, end) in &found {
        if end - start >= MIN_LITERAL {
            *counts.entry(&text[start..end]).or_default() += 1;
        }
    }
    let mut table = String::new();
    let mut digests: HashMap<&str, String> = HashMap::new();
    let mut body = String::new();
    let mut copied = 0;
    for &(start, end) in &found {
        let literal = &text[start..end];
        if counts.get(literal).is_none_or(|count| *count < 2) {
            continue;
        }
        if !digests.contains_key(literal) {
            let digest = sha256::hex_digest(literal.as_bytes());
            let _ = writeln!(table, "{digest} {literal}");
            digests.insert(literal, digest);
        }
        body.push_str(&text[copied..start]);
        body.push_str(MARKER);
        body.push_str(&digests[literal]);
        body.push_str("\"}");
        copied = end;
    }
    body.push_str(&text[copied..]);
    Ok(format!("{FORMAT}\n{table}\n{body}"))
}

pub fn gzip(payload: &str) -> Result<Vec<u8>, String> {
    let mut encoder = bench_tools::archive::gzip_writer(Vec::new(), 9);
    encoder
        .write_all(payload.as_bytes())
        .and_then(|()| encoder.finish())
        .map_err(|error| error.to_string())
}
