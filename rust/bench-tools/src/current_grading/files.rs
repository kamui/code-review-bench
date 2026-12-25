//! Files one command reads more than once. A pinned review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use crate::pyjson::Value;
use crate::pytext::{self, PyPath};
use crate::pyvalue::{self, Py, Raised};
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

/// What the filesystem reports about a file. A write, a replacement and a restored timestamp each change it. A write
/// through a shared memory mapping may not: the kernel stamps the first write to a page and none after it until the
/// page is written back.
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

fn readable(found: &Metadata) -> Py<()> {
    if found.is_file() || found.is_dir() {
        return Ok(());
    }
    Err(Raised::Os("not a regular file".into()))
}

/// The file at `path`, open for reading. A FIFO or device is refused before it is opened, because opening a FIFO
/// releases a writer that waits for a reader. One swapped in after that check is refused once open, and `O_NONBLOCK`
/// keeps that open from waiting for a writer.
fn open(path: &PyPath) -> Py<File> {
    if path.as_bytes().contains(&0) {
        return Err(Raised::Value("embedded null byte".into()));
    }
    let failed = |error| failed(path, &error);
    readable(&std::fs::metadata(path.to_path_buf()).map_err(failed)?)?;
    let file = File::options()
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(path.to_path_buf())
        .map_err(failed)?;
    readable(&file.metadata().map_err(failed)?)?;
    Ok(file)
}

fn failed(path: &PyPath, error: &std::io::Error) -> Raised {
    Raised::Os(pytext::os_error(error, path.as_bytes()))
}

/// The bytes of an open file, with its identity when that can stand for them: it was settled at `at`, stayed the same
/// throughout the read, and belongs to the file `path` leads to afterwards.
fn read(file: File, path: &PyPath, at: SystemTime) -> Py<(Vec<u8>, Option<Identity>)> {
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

/// What `loads` makes of a file's bytes.
type Document = Py<Arc<Value>>;

/// What is kept of the bytes one read returned, beside their hash.
enum Held {
    Nothing,
    Bytes(Arc<Vec<u8>>),
    Document(Document),
}

struct Contents {
    identity: Identity,
    sha256: String,
    held: Held,
}

/// The hashes and contents of the files read so far. A file's hash and what is held of it always come from the same
/// read: bytes read again are hashed again, and replace both. They stand only while the filesystem reports the
/// [`Identity`] the file had around that read, so a change that leaves the identity as it was goes unnoticed.
pub(super) struct Files {
    clock: fn() -> SystemTime,
    known: Mutex<HashMap<Vec<u8>, Contents>>,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            clock: SystemTime::now,
            known: Mutex::default(),
        }
    }
}

impl Files {
    pub(super) fn sha256(&self, path: &PyPath) -> Py<String> {
        let (sha256, ()) = self.find(path, |_| Some(()), |_| ((), Held::Nothing))?;
        Ok(sha256)
    }

    /// A file's hash and its bytes.
    pub(super) fn bytes(&self, path: &PyPath) -> Py<(String, Arc<Vec<u8>>)> {
        let held = |held: &Held| match held {
            Held::Bytes(bytes) => Some(bytes.clone()),
            _ => None,
        };
        self.find(path, held, |bytes| {
            let bytes = Arc::new(bytes);
            (bytes.clone(), Held::Bytes(bytes))
        })
    }

    /// A file's hash and the document in it.
    pub(super) fn document(&self, path: &PyPath) -> Py<(String, Document)> {
        let held = |held: &Held| match held {
            Held::Document(document) => Some(document.clone()),
            _ => None,
        };
        self.find(path, held, |bytes| {
            let document = pyvalue::load_bytes(&bytes).map(Arc::new);
            (document.clone(), Held::Document(document))
        })
    }

    /// The hash of the file at `path` and what `held` takes from its contents. When the file changed or `held` finds
    /// nothing, it is read again and `hold` makes both from the new bytes.
    fn find<T>(
        &self,
        path: &PyPath,
        held: impl Fn(&Held) -> Option<T>,
        hold: impl Fn(Vec<u8>) -> (T, Held),
    ) -> Py<(String, T)> {
        if let Some(found) = self.known(path, held) {
            return Ok(found);
        }
        let at = (self.clock)();
        let (bytes, identity) = read(open(path)?, path, at)?;
        let sha256 = sha256::hex_digest(&bytes);
        let (found, held) = hold(bytes);
        let mut known = self.known.lock().unwrap();
        match identity {
            Some(identity) => {
                let contents = Contents {
                    identity,
                    sha256: sha256.clone(),
                    held,
                };
                known.insert(path.as_bytes().to_vec(), contents)
            }
            None => known.remove(path.as_bytes()),
        };
        Ok((sha256, found))
    }

    fn known<T>(&self, path: &PyPath, held: impl Fn(&Held) -> Option<T>) -> Option<(String, T)> {
        let (identity, found) = {
            let known = self.known.lock().unwrap();
            let contents = known.get(path.as_bytes())?;
            let found = held(&contents.held)?;
            (contents.identity, (contents.sha256.clone(), found))
        };
        (Identity::at(path) == Some(identity)).then_some(found)
    }
}

#[cfg(test)]
impl Files {
    /// Files read a minute from now, so that ones just written are kept.
    pub(super) fn settled() -> Self {
        Self {
            clock: || SystemTime::now() + Duration::from_secs(60),
            ..Self::default()
        }
    }

    /// Leave the hash of `earlier` for `path` as an earlier read, as when a write through a shared mapping since then
    /// kept the file's identity.
    pub(super) fn hashed_earlier(&self, path: &PyPath, earlier: &[u8]) {
        let contents = Contents {
            identity: Identity::at(path).unwrap(),
            sha256: sha256::hex_digest(earlier),
            held: Held::Nothing,
        };
        self.known
            .lock()
            .unwrap()
            .insert(path.as_bytes().to_vec(), contents);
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
        let document = |files: &Files| files.document(&path).unwrap().1.unwrap();

        let files = Files::settled();
        let unsettled = Files {
            clock: || UNIX_EPOCH,
            ..Files::default()
        };
        assert_eq!(unsettled.sha256(&path).unwrap(), hash("[1]"));
        document(&unsettled);
        assert!(unsettled.known.lock().unwrap().is_empty());
        assert_eq!(files.sha256(&path).unwrap(), hash("[1]"));
        assert!(Arc::ptr_eq(&document(&files), &document(&files)));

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
        assert_eq!(document(&files).py_str(), "[3]");

        fs::remove_file(&file).unwrap();
        assert!(files.sha256(&path).is_err());
        assert!(files.document(&path).is_err());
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
    fn bytes_read_again_are_hashed_again() {
        let directory = scratch("current-files-hashed");
        let path = PyPath::new(directory.as_os_str().as_encoded_bytes()).join(b"review.json");
        let files = Files::settled();
        fs::write(path.to_path_buf(), "[2]").unwrap();
        let hash = sha256::hex_digest(b"[2]");

        files.hashed_earlier(&path, b"[1]");
        let (sha256, bytes) = files.bytes(&path).unwrap();
        assert_eq!((&sha256, bytes.as_slice()), (&hash, b"[2]".as_slice()));
        assert_eq!(files.sha256(&path).unwrap(), hash);

        files.hashed_earlier(&path, b"[1]");
        let (sha256, document) = files.document(&path).unwrap();
        assert_eq!((&sha256, document.unwrap().py_str()), (&hash, "[2]".into()));
        assert_eq!(files.sha256(&path).unwrap(), hash);
        fs::remove_dir_all(directory).unwrap();
    }
}
