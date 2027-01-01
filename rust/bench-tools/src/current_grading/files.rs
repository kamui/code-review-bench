//! Files one command reads more than once. A saved review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use crate::pyfs::{self, past_replaced_links};
use crate::pyjson::Value;
use crate::pytext::{self, PyPath};
use crate::pyvalue::{self, Py, Raised};
use crate::sha256;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read};
#[cfg(not(target_os = "macos"))]
use std::os::fd::AsRawFd;
#[cfg(target_os = "macos")]
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::rc::Rc;

/// How often a path is resolved and its file opened before a path that keeps changing is refused.
pub(super) const ATTEMPTS: usize = 16;

pub(super) fn led_elsewhere() -> String {
    format!("the path led to another file each of the {ATTEMPTS} times it was read")
}

fn readable(found: &Metadata) -> Py<()> {
    if found.is_file() || found.is_dir() {
        return Ok(());
    }
    Err(Raised::Os("not a regular file".into()))
}

/// The file at the resolved `path`, which errors call `name`, or `None` when the open led to another place, because a
/// part of `path` is a symbolic link by now. The open must not wait for a writer. A FIFO or device is refused before it
/// is opened, because opening a FIFO releases a writer that waits for a reader. One swapped in after that check is
/// refused once open.
fn open(name: &PyPath, path: &Path) -> Py<Option<File>> {
    let failed = |error| failed(name, &error);
    readable(&past_replaced_links(|| std::fs::metadata(path)).map_err(failed)?)?;
    let file = match without_links(path) {
        Err(error) if error.raw_os_error() == Some(nix::libc::ELOOP) => return Ok(None),
        file => file.map_err(failed)?,
    };
    readable(&file.metadata().map_err(failed)?)?;
    // On macOS the open has refused every link.
    let there = cfg!(target_os = "macos") || is_at(&file, path)?;
    Ok(there.then_some(file))
}

/// What makes opening a resolved path fail with `ELOOP` when a part of it is a symbolic link by now. Linux needs none,
/// because `is_at` finds such a link there.
#[cfg(not(target_os = "macos"))]
const WITHOUT_LINKS: i32 = 0;
#[cfg(target_os = "macos")]
const WITHOUT_LINKS: i32 = nix::libc::O_NOFOLLOW_ANY;

/// The file at a resolved path. A directory is refused here rather than by the read, so that one opened in place of a
/// replaced link is read past.
fn without_links(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK | WITHOUT_LINKS);
    past_replaced_links(|| {
        let file = options.open(path)?;
        if file.metadata()?.is_dir() {
            return Err(io::Error::from_raw_os_error(nix::libc::EISDIR));
        }
        Ok(file)
    })
}

/// The file that `path` leads to, or `None` when the path it was resolved to led to another place by the open.
///
/// The system does not get to follow the links, because on ext4 Linux can read one that `rename` replaces as empty. It
/// then goes on in the directory that holds the link, and opens another file there without an error:
/// <https://github.com/kamui/code-review-bench/issues/723>.
fn open_through_links(path: &PyPath) -> Py<Option<File>> {
    let resolved = pyfs::resolve_existing(path.as_bytes())
        .map_err(|unresolved| failed(path, &unresolved.error))?;
    let resolved = PyPath::new(&resolved).to_path_buf();
    open(path, &resolved)
}

/// Whether `path` names `file`. The system gives the whole path of an open file at once, so no rename falls between
/// two parts of it.
#[cfg(not(target_os = "macos"))]
fn is_at(file: &File, path: &Path) -> Py<bool> {
    let open = format!("/proc/self/fd/{}", file.as_raw_fd());
    let found =
        std::fs::read_link(&open).map_err(|error| failed(&PyPath::new(open.as_bytes()), &error))?;
    Ok(found == path)
}

/// Whether `path` names `file`, which was opened `WITHOUT_LINKS`. The system gives the whole path of an open file at
/// once, so no rename falls between two parts of it. It may spell that path in another way, such as in another letter
/// case, and then calls the file that `path` leads to now by the same name. A deleted file keeps its last path, so its
/// links are counted.
#[cfg(target_os = "macos")]
fn is_at(file: &File, path: &Path) -> Py<bool> {
    use nix::fcntl::{FcntlArg, fcntl};

    let called = |file: &File| {
        let mut name = std::path::PathBuf::new();
        fcntl(file, FcntlArg::F_GETPATH(&mut name)).ok()?;
        Some(name)
    };
    let named = called(file).is_some_and(|name| {
        name == path || without_links(path).is_ok_and(|now| called(&now) == Some(name))
    });
    Ok(named && file.metadata().is_ok_and(|found| found.nlink() > 0))
}

fn failed(path: &PyPath, error: &io::Error) -> Raised {
    Raised::Os(pytext::os_error(error, path.as_bytes()))
}

/// The bytes one read of a file returned, and what has been made of them.
pub(super) struct Contents {
    bytes: Vec<u8>,
    sha256: OnceCell<String>,
    document: OnceCell<Py<Rc<Value>>>,
}

impl Contents {
    pub(super) fn sha256(&self) -> &str {
        self.sha256.get_or_init(|| sha256::hex_digest(&self.bytes))
    }

    pub(super) fn document(&self) -> Py<Rc<Value>> {
        self.document
            .get_or_init(|| pyvalue::load_bytes(&self.bytes).map(Rc::new))
            .clone()
    }

    pub(super) fn text(&self) -> Py<String> {
        pyvalue::decoded(&self.bytes)
    }
}

/// What each file held when it was last read. Every use reads the file again; only the hash and the document of
/// the same bytes are kept.
#[derive(Default)]
pub(super) struct Files(RefCell<HashMap<Vec<u8>, Rc<Contents>>>);

impl Files {
    /// What the file that `path` leads to holds. An error is followed by another attempt as well, since the links may
    /// have led to a file that was gone by the time it was opened.
    pub(super) fn read(&self, path: &PyPath) -> Py<Rc<Contents>> {
        if path.as_bytes().contains(&0) {
            return Err(Raised::Value("embedded null byte".into()));
        }
        let mut refused = String::new();
        for _ in 0..ATTEMPTS {
            refused = match open_through_links(path) {
                Ok(Some(file)) => return self.contents(path, &file),
                Ok(None) => led_elsewhere(),
                Err(Raised::Os(error)) => error,
                Err(other) => return Err(other),
            };
        }
        Err(Raised::Os(refused))
    }

    /// `read` for a resolved path, or `None` when the file that was read is not at that path: a part of it became a
    /// symbolic link, or the file or a directory above it was moved or replaced. The bytes are then those of a file
    /// with another name or none.
    pub(super) fn read_resolved(&self, path: &PyPath) -> Py<Option<Rc<Contents>>> {
        let resolved = path.to_path_buf();
        let Some(file) = open(path, &resolved)? else {
            return Ok(None);
        };
        let contents = self.contents(path, &file)?;
        Ok(is_at(&file, &resolved)?.then_some(contents))
    }

    fn contents(&self, path: &PyPath, mut file: &File) -> Py<Rc<Contents>> {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| failed(path, &error))?;
        let known = self.0.borrow().get(path.as_bytes()).cloned();
        if let Some(known) = known.filter(|known| known.bytes == bytes) {
            return Ok(known);
        }
        let read = Rc::new(Contents {
            bytes,
            sha256: OnceCell::new(),
            document: OnceCell::new(),
        });
        self.0
            .borrow_mut()
            .insert(path.as_bytes().to_vec(), read.clone());
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn every_use_reads_the_file_and_keeps_only_what_the_same_bytes_made() {
        let directory = crate::test_scratch("current-files").join(std::process::id().to_string());
        fs::create_dir_all(&directory).unwrap();
        let file = directory.join("review.json");
        let path = PyPath::new(file.as_os_str().as_encoded_bytes());
        let files = Files::default();
        let document = || files.read(&path).unwrap().document().unwrap();

        fs::write(&file, "[1]").unwrap();
        let first = document();
        assert_eq!(first.py_str(), "[1]");
        assert!(Rc::ptr_eq(&first, &document()));

        let written = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, "[2]").unwrap();
        let changed = fs::File::options().write(true).open(&file).unwrap();
        changed.set_modified(written).unwrap();
        assert_eq!(document().py_str(), "[2]");
        let hash = sha256::hex_digest(b"[2]");
        assert_eq!(files.read(&path).unwrap().sha256(), hash);

        fs::remove_file(&file).unwrap();
        assert!(files.read(&path).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn an_open_file_is_only_at_the_path_that_names_it_now() {
        let directory = crate::test_scratch("open-file").join(std::process::id().to_string());
        let (record, aside) = (directory.join("record"), directory.join("aside"));
        fs::create_dir_all(&record).unwrap();
        let directory = directory.canonicalize().unwrap();
        let path = directory.join("record/file");
        fs::write(&path, "").unwrap();
        let file = without_links(&path).unwrap();
        assert!(is_at(&file, &path).unwrap());

        fs::rename(&record, &aside).unwrap();
        fs::create_dir(&record).unwrap();
        fs::write(&path, "").unwrap();
        assert!(!is_at(&file, &path).unwrap());
        assert!(is_at(&file, &directory.join("aside/file")).unwrap());

        fs::remove_dir_all(&record).unwrap();
        fs::remove_file(aside.join("file")).unwrap();
        fs::rename(&aside, &record).unwrap();
        fs::write(&path, "").unwrap();
        assert!(!is_at(&file, &path).unwrap());

        let file = without_links(&path).unwrap();
        fs::remove_dir_all(&record).unwrap();
        assert!(!is_at(&file, &path).unwrap());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_directory_is_not_opened_as_a_file() {
        let directory = std::env::temp_dir().canonicalize().unwrap();
        let error = without_links(&directory).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(nix::libc::EISDIR));
    }

    /// What reading `path` returned each time, while another thread, which has called `replace` once by then, keeps
    /// calling it.
    fn reads_during(
        path: &Path,
        reads: usize,
        mut replace: impl FnMut() + Send,
    ) -> Vec<Py<String>> {
        use std::sync::mpsc::{TryRecvError, channel};

        let path = PyPath::new(path.as_os_str().as_encoded_bytes());
        let (stop, stopped) = channel::<()>();
        std::thread::scope(|scope| {
            let (send, replaced) = channel();
            scope.spawn(move || {
                replace();
                send.send(()).unwrap();
                while stopped.try_recv() == Err(TryRecvError::Empty) {
                    replace();
                }
            });
            // Owned here, so that a panic ends the thread as well.
            let _stop = stop;
            replaced.recv().unwrap();
            let files = Files::default();
            let read = || files.read(&path).and_then(|contents| contents.text());
            (0..reads).map(|_| read()).collect()
        })
    }

    fn lead_to(link: &Path, target: &str) {
        let next = link.with_extension("next");
        std::os::unix::fs::symlink(target, &next).unwrap();
        fs::rename(next, link).unwrap();
    }

    #[test]
    fn a_replaced_link_never_leads_to_a_file_beside_it() {
        let directory = crate::test_scratch("beside-link").join(std::process::id().to_string());
        let holds_link = directory.join("holds-link");
        for (name, contents) in [
            ("holds-link/record", "right"),
            ("holds-link", "wrong"),
            ("other", "wrong"),
        ] {
            fs::create_dir_all(directory.join(name)).unwrap();
            fs::write(directory.join(name).join("file"), contents).unwrap();
        }
        // A read that goes on in `holds-link` ends at the file beside the link, or goes up and ends in `other`.
        lead_to(&directory.join("link"), "other");
        // Passing the link often makes a wrong read likely. Linux follows at most 40 links, and counts those of a walk
        // that it starts over.
        let path = holds_link.join("link/../".repeat(18) + "link/file");
        let link = holds_link.join("link");
        for read in reads_during(&path, 20_000, || lead_to(&link, "record")) {
            assert_eq!(read.as_deref(), Ok("right"));
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_resolved_path_is_not_opened_through_a_link() {
        let directory = crate::test_scratch("resolved-path").join(std::process::id().to_string());
        fs::create_dir_all(directory.join("record")).unwrap();
        let directory = directory.canonicalize().unwrap();
        fs::write(directory.join("record/file"), "").unwrap();
        lead_to(&directory.join("link"), "record");
        lead_to(&directory.join("record/linked"), "file");
        for (name, opened) in [
            ("record/file", true),
            ("link/file", false),
            ("record/linked", false),
        ] {
            let path = directory.join(name);
            let found = open(&PyPath::new(path.as_os_str().as_encoded_bytes()), &path);
            assert_eq!(found.unwrap().is_some(), opened, "{name}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_file_is_read_while_its_link_moves_on_and_the_old_directory_goes() {
        let directory = crate::test_scratch("moving-link").join(std::process::id().to_string());
        fs::create_dir_all(&directory).unwrap();
        let link = directory.join("link");
        let mut version = 0;
        let reads = reads_during(&link.join("file"), 5_000, || {
            version += 1;
            let next = directory.join(version.to_string());
            fs::create_dir(&next).unwrap();
            fs::write(next.join("file"), "right").unwrap();
            lead_to(&link, &version.to_string());
            let _ = fs::remove_dir_all(directory.join((version - 1).to_string()));
        });
        for read in reads {
            assert_eq!(read.as_deref(), Ok("right"));
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_path_that_cannot_be_read_is_refused_with_the_reason_and_the_name_it_was_given() {
        let directory = crate::test_scratch("refused-read").join(std::process::id().to_string());
        fs::create_dir_all(directory.join("record")).unwrap();
        fs::write(directory.join("record/file"), "right").unwrap();
        lead_to(&directory.join("link"), "record");
        lead_to(&directory.join("loop"), "loop");
        let read = |name: &str| {
            let path = directory.join(name);
            let read = Files::default().read(&PyPath::new(path.as_os_str().as_encoded_bytes()));
            read.and_then(|contents| contents.text())
                .map_err(|raised| (raised, path))
        };
        assert_eq!(read("link/file").unwrap(), "right");
        for (name, errno) in [
            ("link/missing", nix::libc::ENOENT),
            ("missing/../link/file", nix::libc::ENOENT),
            ("link/file/below", nix::libc::ENOTDIR),
            ("link/file/../file", nix::libc::ENOTDIR),
            ("loop", nix::libc::ELOOP),
            ("link", nix::libc::EISDIR),
        ] {
            let (raised, path) = read(name).unwrap_err();
            let error = io::Error::from_raw_os_error(errno);
            let path = PyPath::new(path.as_os_str().as_encoded_bytes());
            assert_eq!(raised, failed(&path, &error), "{name}");
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
