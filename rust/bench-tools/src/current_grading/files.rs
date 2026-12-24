//! Files one command reads more than once. A pinned review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use super::{R, cannot_read, unreadable};
use crate::pyjson::Value;
use crate::pytext::PyPath;
use crate::pyvalue::{self, Raised};
use crate::sha256;
use std::collections::HashMap;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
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
    fn of(path: &PyPath) -> Option<Self> {
        metadata(path).as_ref().and_then(Self::read)
    }

    fn read(found: &Metadata) -> Option<Self> {
        found.is_file().then(|| Self {
            device: found.dev(),
            inode: found.ino(),
            size: found.size(),
            modified: (found.mtime(), found.mtime_nsec()),
            changed: (found.ctime(), found.ctime_nsec()),
        })
    }

    fn settled(&self, at: SystemTime) -> bool {
        at.checked_sub(SETTLED)
            .and_then(|earlier| earlier.duration_since(UNIX_EPOCH).ok())
            .and_then(|earlier| i64::try_from(earlier.as_secs()).ok())
            .is_some_and(|earlier| self.changed.0 < earlier && self.modified.0 < earlier)
    }
}

fn metadata(path: &PyPath) -> Option<Metadata> {
    std::fs::metadata(path.to_path_buf()).ok()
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
        let sha256 = sha256::hex_digest(&bytes);
        self.keep(path, identity, |known| known.sha256 = Some(sha256.clone()));
        Ok(sha256)
    }

    /// `read_json(path)`.
    pub(super) fn json(&self, path: &PyPath) -> R<Arc<Value>> {
        if let Some(document) = self.known(path, |known| known.document.clone()) {
            return Ok(document);
        }
        let (bytes, identity) = self
            .contents(path)
            .map_err(|raised| unreadable(path, raised))?;
        let document =
            Arc::new(pyvalue::load_bytes(&bytes).map_err(|raised| unreadable(path, raised))?);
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
        (Identity::of(path) == Some(identity)).then_some(found)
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

    /// The file's bytes, with the identity it had throughout the read when that identity can stand for them. A FIFO
    /// or device is refused, since reading one can wait forever.
    fn contents(&self, path: &PyPath) -> pyvalue::Py<(Vec<u8>, Option<Identity>)> {
        let at = (self.clock)();
        let found = metadata(path);
        if found
            .as_ref()
            .is_some_and(|found| !found.is_file() && !found.is_dir())
        {
            return Err(Raised::Os("not a regular file".into()));
        }
        let before = found.as_ref().and_then(Identity::read);
        let bytes = pyvalue::read_bytes(path)?;
        let identity = before.filter(|identity| {
            identity.settled(at) && Identity::of(path).as_ref() == Some(identity)
        });
        Ok((bytes, identity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
        let directory = crate::test_scratch("current-files").join(std::process::id().to_string());
        fs::create_dir_all(&directory).unwrap();
        let directory = directory.canonicalize().unwrap();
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
}
