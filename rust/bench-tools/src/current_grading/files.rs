//! Files one command reads more than once. A pinned review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use super::{R, cannot_read, eq, unreadable};
use crate::pyjson::Value;
use crate::pytext::{self, PyPath};
use crate::pyvalue::{self, Raised};
use crate::sha256;
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long before a read the file must have last changed for its identity to stand for its contents. A write in the
/// same tick of the filesystem's clock as the read would otherwise leave the identity as it was.
const SETTLED: Duration = Duration::from_secs(2);

/// What the filesystem reports about a file and changes with every write, replacement or restored timestamp.
#[derive(Clone, Copy, PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Identity {
    /// The file `path` leads to now.
    fn at(path: &PyPath) -> Option<Self> {
        std::fs::metadata(path.to_path_buf())
            .ok()
            .map(|found| Self::of(&found))
    }

    fn of(found: &Metadata) -> Self {
        Self {
            device: found.dev(),
            inode: found.ino(),
            size: found.size(),
            modified: (found.mtime(), found.mtime_nsec()),
            changed: (found.ctime(), found.ctime_nsec()),
        }
    }

    fn settled(&self, at: SystemTime) -> bool {
        at.checked_sub(SETTLED)
            .and_then(|earlier| earlier.duration_since(UNIX_EPOCH).ok())
            .and_then(|earlier| i64::try_from(earlier.as_secs()).ok())
            .is_some_and(|earlier| self.changed.0 < earlier && self.modified.0 < earlier)
    }
}

/// The file at `path`, open for reading. Only an open file can be refused by its type: whatever the path led to
/// before may have been replaced. Without `O_NONBLOCK`, opening a FIFO waits for a writer.
fn open(path: &PyPath) -> pyvalue::Py<File> {
    if path.as_bytes().contains(&0) {
        return Err(Raised::Value("embedded null byte".into()));
    }
    let file = File::options()
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(path.to_path_buf())
        .map_err(|error| failed(path, &error))?;
    let found = file.metadata().map_err(|error| failed(path, &error))?;
    if !found.is_file() && !found.is_dir() {
        return Err(Raised::Os("not a regular file".into()));
    }
    Ok(file)
}

fn failed(path: &PyPath, error: &std::io::Error) -> Raised {
    Raised::Os(pytext::os_error(error, path.as_bytes()))
}

/// The bytes of an open file, with its identity when that can stand for them: it was settled at `at`, stayed the same
/// throughout the read, and belongs to the file `path` leads to afterwards.
fn read(file: File, path: &PyPath, at: SystemTime) -> pyvalue::Py<(Vec<u8>, Option<Identity>)> {
    let identity = || {
        file.metadata()
            .map(|found| Identity::of(&found))
            .map_err(|error| failed(path, &error))
    };
    let before = identity()?;
    let mut bytes = Vec::new();
    (&file)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(path, &error))?;
    let unchanged = identity()? == before && Identity::at(path) == Some(before);
    Ok((bytes, (unchanged && before.settled(at)).then_some(before)))
}

struct Known {
    identity: Identity,
    sha256: Option<String>,
    document: Option<Arc<Value>>,
}

/// The hashes and parsed documents of the files read so far. Each stands only while the filesystem reports the
/// identity the file had before and after it was read; any change is read again.
pub(super) struct Files {
    clock: fn() -> SystemTime,
    read: Mutex<HashMap<Vec<u8>, Known>>,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            clock: SystemTime::now,
            read: Mutex::default(),
        }
    }
}

impl Files {
    /// `file_hash(path)`.
    pub(super) fn sha256(&self, path: &PyPath) -> R<String> {
        if let Some(sha256) = self.known(path, |known| known.sha256.clone()) {
            return Ok(sha256);
        }
        let (bytes, identity) = self.contents(path).map_err(|raised| match raised {
            Raised::Os(message) => cannot_read(path.as_bytes(), &message),
            other => other.into(),
        })?;
        Ok(self.digest(path, &bytes, identity))
    }

    /// `read_json(path)`.
    pub(super) fn json(&self, path: &PyPath) -> R<Arc<Value>> {
        if let Some(document) = self.known(path, |known| known.document.clone()) {
            return Ok(document);
        }
        let (bytes, identity) = self
            .contents(path)
            .map_err(|raised| unreadable(path, raised))?;
        self.parsed(path, &bytes, identity)
    }

    /// `json` of a file whose hash is `sha256`, or `None` when it has another. The hash and the document come from the
    /// same bytes, which `sha256` followed by `json` cannot promise.
    pub(super) fn pinned_json(&self, path: &PyPath, sha256: &Value) -> R<Option<Arc<Value>>> {
        let document = self.known(path, |known| {
            let hash = known.sha256.clone()?;
            eq(&Value::Str(hash), sha256).then(|| known.document.clone())?
        });
        if document.is_some() {
            return Ok(document);
        }
        let Some((bytes, identity)) = self.pinned(path, sha256)? else {
            return Ok(None);
        };
        self.parsed(path, &bytes, identity).map(Some)
    }

    /// `Path.read_text(encoding="utf-8")` of a file whose hash is `sha256`, or `None` when it has another.
    pub(super) fn pinned_text(&self, path: &PyPath, sha256: &Value) -> R<Option<String>> {
        let Some((bytes, _)) = self.pinned(path, sha256)? else {
            return Ok(None);
        };
        Ok(Some(pyvalue::decoded(&bytes)?))
    }

    fn pinned(&self, path: &PyPath, sha256: &Value) -> R<Option<(Vec<u8>, Option<Identity>)>> {
        let (bytes, identity) = self
            .contents(path)
            .map_err(|raised| unreadable(path, raised))?;
        let hash = self.digest(path, &bytes, identity);
        Ok(eq(&Value::Str(hash), sha256).then_some((bytes, identity)))
    }

    /// The hash of bytes just read, taken from an earlier read of the same unchanged file when there was one.
    fn digest(&self, path: &PyPath, bytes: &[u8], identity: Option<Identity>) -> String {
        let earlier = identity.and_then(|identity| {
            let read = self.read.lock().unwrap();
            let known = read.get(path.as_bytes())?;
            (known.identity == identity).then(|| known.sha256.clone())?
        });
        earlier.unwrap_or_else(|| {
            let sha256 = sha256::hex_digest(bytes);
            self.keep(path, identity, |known| known.sha256 = Some(sha256.clone()));
            sha256
        })
    }

    fn parsed(&self, path: &PyPath, bytes: &[u8], identity: Option<Identity>) -> R<Arc<Value>> {
        let document =
            Arc::new(pyvalue::load_bytes(bytes).map_err(|raised| unreadable(path, raised))?);
        self.keep(path, identity, |known| {
            known.document = Some(document.clone());
        });
        Ok(document)
    }

    fn known<T>(&self, path: &PyPath, part: impl Fn(&Known) -> Option<T>) -> Option<T> {
        let (identity, found) = {
            let read = self.read.lock().unwrap();
            let known = read.get(path.as_bytes())?;
            (known.identity, part(known)?)
        };
        (Identity::at(path) == Some(identity)).then_some(found)
    }

    fn keep(&self, path: &PyPath, identity: Option<Identity>, set: impl Fn(&mut Known)) {
        let mut read = self.read.lock().unwrap();
        let Some(identity) = identity else {
            read.remove(path.as_bytes());
            return;
        };
        let fresh = || Known {
            identity,
            sha256: None,
            document: None,
        };
        let known = read.entry(path.as_bytes().to_vec()).or_insert_with(fresh);
        if known.identity != identity {
            *known = fresh();
        }
        set(known);
    }

    fn contents(&self, path: &PyPath) -> pyvalue::Py<(Vec<u8>, Option<Identity>)> {
        let at = (self.clock)();
        read(open(path)?, path, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let directory = crate::test_scratch(name).join(std::process::id().to_string());
        fs::create_dir_all(&directory).unwrap();
        directory.canonicalize().unwrap()
    }

    #[test]
    fn a_file_changed_within_two_seconds_of_its_read_is_not_kept() {
        let identity = |modified, changed| Identity {
            device: 1,
            inode: 1,
            size: 1,
            modified: (modified, 0),
            changed: (changed, 0),
        };
        let at = UNIX_EPOCH + Duration::from_secs(100);
        assert!(identity(97, 97).settled(at));
        assert!(!identity(98, 97).settled(at));
        assert!(!identity(97, 98).settled(at));
        assert!(!identity(97, 101).settled(at));
    }

    #[test]
    fn a_file_is_read_again_once_it_changes() {
        let directory = scratch("current-files");
        let root = PyPath::new(directory.as_os_str().as_encoded_bytes());
        let file = directory.join("review.json");
        let path = root.join(b"review.json");
        fs::write(&file, "[1]").unwrap();
        let written = fs::metadata(&file).unwrap().modified().unwrap();
        let hash = |text: &str| sha256::hex_digest(text.as_bytes());

        let files = Files {
            clock: || SystemTime::now() + Duration::from_secs(60),
            ..Files::default()
        };
        let unsettled = Files {
            clock: || UNIX_EPOCH,
            ..Files::default()
        };
        assert_eq!(unsettled.sha256(&path).unwrap(), hash("[1]"));
        unsettled.json(&path).unwrap();
        assert!(unsettled.read.lock().unwrap().is_empty());
        assert_eq!(files.sha256(&path).unwrap(), hash("[1]"));
        let first = files.json(&path).unwrap();
        assert!(Arc::ptr_eq(&first, &files.json(&path).unwrap()));

        // The kernel stamps changes from a clock that ticks every few milliseconds.
        std::thread::sleep(Duration::from_millis(50));
        fs::write(&file, "[3]").unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(written)
            .unwrap();
        assert_eq!(files.sha256(&path).unwrap(), hash("[3]"));
        assert_eq!(files.json(&path).unwrap().py_str(), "[3]");

        fs::remove_file(&file).unwrap();
        assert!(files.sha256(&path).is_err());
        assert!(files.json(&path).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_file_swapped_in_for_the_open_is_not_kept_as_the_file_swapped_back() {
        let directory = scratch("current-files-swapped");
        let path = PyPath::new(directory.as_os_str().as_encoded_bytes()).join(b"attempt.json");
        let lead_to = |name: &str| {
            let _ = fs::remove_file(path.to_path_buf());
            std::os::unix::fs::symlink(name, path.to_path_buf()).unwrap();
        };
        fs::write(directory.join("a"), "[1]").unwrap();
        fs::write(directory.join("b"), "[2]").unwrap();
        let later = SystemTime::now() + Duration::from_secs(60);

        lead_to("b");
        let opened = open(&path).unwrap();
        lead_to("a");
        let (bytes, identity) = read(opened, &path, later).unwrap();
        assert_eq!(bytes, b"[2]");
        assert!(identity.is_none());

        let (bytes, identity) = read(open(&path).unwrap(), &path, later).unwrap();
        assert_eq!(bytes, b"[1]");
        assert!(identity.is_some());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_pinned_file_is_read_as_the_bytes_its_hash_names() {
        let directory = scratch("current-files-pinned");
        let path = PyPath::new(directory.as_os_str().as_encoded_bytes()).join(b"review.json");
        let hash = |text: &str| Value::Str(sha256::hex_digest(text.as_bytes()));
        let files = Files {
            clock: || SystemTime::now() + Duration::from_secs(60),
            ..Files::default()
        };
        fs::write(path.to_path_buf(), "[1]").unwrap();
        assert!(eq(&Value::Str(files.sha256(&path).unwrap()), &hash("[1]")));
        let document = files.pinned_json(&path, &hash("[1]")).unwrap().unwrap();
        assert_eq!(document.py_str(), "[1]");
        let again = files.pinned_json(&path, &hash("[1]")).unwrap().unwrap();
        assert!(Arc::ptr_eq(&document, &again));

        fs::write(path.to_path_buf(), "[2, 3]").unwrap();
        assert!(files.pinned_json(&path, &hash("[1]")).unwrap().is_none());
        assert!(files.pinned_text(&path, &hash("[1]")).unwrap().is_none());
        let text = files.pinned_text(&path, &hash("[2, 3]")).unwrap();
        assert_eq!(text.as_deref(), Some("[2, 3]"));
        fs::remove_dir_all(directory).unwrap();
    }
}
