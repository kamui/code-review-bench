//! A behavior-contract corpus stored as `<name>.json.gz` reads back as the exact bytes of `<name>.json`.
//!
//! The gzip stream holds the file with every repeated string literal of at least `MIN_LITERAL` bytes stored once, as
//! `behavior-contract-blobs/1`, one `<sha256> <literal>` line per blob, an empty line, then the file with each
//! occurrence of a blob replaced by `{"$blob":"<sha256>"}`.

#![allow(
    dead_code,
    reason = "each test binary that includes this file uses part of it"
)]

use bench_tools::sha256;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "behavior-contract-blobs/1";
pub const MARKER: &str = "{\"$blob\":\"";
const DIGEST: usize = 64;

/// The text of the corpus at `path`, from `path` itself or from the gzip file beside it.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let packed = packed_path(path);
            if packed.is_file() {
                read_packed(&packed)
            } else {
                Err(error)
            }
        }
        other => other,
    }
}

pub fn read_packed(packed: &Path) -> io::Result<String> {
    decode(&std::fs::read(packed)?)
        .map_err(|error| io::Error::other(format!("{}: {error}", packed.display())))
}

/// The text a gzip file holds.
pub fn decode(gz: &[u8]) -> Result<String, String> {
    expand(&payload(gz)?)
}

/// The uncompressed `behavior-contract-blobs/1` text of a gzip file.
pub fn payload(gz: &[u8]) -> Result<String, String> {
    let mut payload = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut payload)
        .map_err(|error| error.to_string())?;
    Ok(payload)
}

/// `name` without a trailing `.gz`: the file name a corpus is read by.
pub fn logical(name: &str) -> &str {
    name.strip_suffix(".gz").unwrap_or(name)
}

pub fn packed_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".gz");
    PathBuf::from(name)
}

pub fn expand(payload: &str) -> Result<String, String> {
    let rest = payload
        .strip_prefix(FORMAT)
        .and_then(|rest| rest.strip_prefix('\n'))
        .ok_or("not a behavior-contract-blobs/1 payload")?;
    let mut blobs = std::collections::HashMap::new();
    let mut rest = rest;
    loop {
        let (line, after) = rest.split_once('\n').ok_or("blob table is not closed")?;
        rest = after;
        if line.is_empty() {
            break;
        }
        let (digest, literal) = line.split_once(' ').ok_or("blob line has no digest")?;
        if sha256::hex_digest(literal.as_bytes()) != digest {
            return Err(format!("blob {digest} does not match its digest"));
        }
        blobs.insert(digest, literal);
    }
    let mut out = String::with_capacity(rest.len());
    while let Some(at) = rest.find(MARKER) {
        out.push_str(&rest[..at]);
        let after = &rest[at + MARKER.len()..];
        let digest = after.get(..DIGEST).ok_or("truncated blob reference")?;
        let literal = blobs
            .get(digest)
            .ok_or_else(|| format!("blob {digest} is not in the table"))?;
        out.push_str(literal);
        rest = after[DIGEST..]
            .strip_prefix("\"}")
            .ok_or("malformed blob reference")?;
    }
    out.push_str(rest);
    Ok(out)
}
