//! Files one command reads more than once. A saved review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use crate::pyfs::past_replaced_links;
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

fn readable(found: &Metadata) -> Py<()> {
    if found.is_file() || found.is_dir() {
        return Ok(());
    }
    Err(Raised::Os("not a regular file".into()))
}

/// What `opened` made of `path`, whose open must not wait for a writer. A FIFO or device is refused before it is
/// opened, because opening a FIFO releases a writer that waits for a reader. One swapped in after that check is
/// refused once open.
fn open(path: &PyPath, opened: impl FnOnce(&Path) -> io::Result<File>) -> Py<io::Result<File>> {
    if path.as_bytes().contains(&0) {
        return Err(Raised::Value("embedded null byte".into()));
    }
    let failed = |error| failed(path, &error);
    let name = path.to_path_buf();
    readable(&past_replaced_links(|| std::fs::metadata(&name)).map_err(failed)?)?;
    let file = opened(&name);
    if let Ok(file) = &file {
        readable(&file.metadata().map_err(failed)?)?;
    }
    Ok(file)
}

/// The file at `path`. A directory is refused here rather than by the read, so that one opened in place of a replaced
/// link is read past.
fn with_flags(path: &Path, flags: i32) -> io::Result<File> {
    let mut options = File::options();
    options
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK | flags);
    past_replaced_links(|| {
        let file = options.open(path)?;
        if file.metadata()?.is_dir() {
            return Err(io::Error::from_raw_os_error(nix::libc::EISDIR));
        }
        Ok(file)
    })
}

fn through_links(path: &Path) -> io::Result<File> {
    with_flags(path, 0)
}

/// What makes opening a resolved path fail with `ELOOP` when a part of it is a symbolic link by now. Linux needs none,
/// because `is_at` finds such a link there.
#[cfg(not(target_os = "macos"))]
const WITHOUT_LINKS: i32 = 0;
#[cfg(target_os = "macos")]
const WITHOUT_LINKS: i32 = nix::libc::O_NOFOLLOW_ANY;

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
        name == path || with_flags(path, WITHOUT_LINKS).is_ok_and(|now| called(&now) == Some(name))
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
    pub(super) fn read(&self, path: &PyPath) -> Py<Rc<Contents>> {
        let file = open(path, through_links)?.map_err(|error| failed(path, &error))?;
        self.contents(path, &file)
    }

    /// `read` for a resolved path, or `None` when the file that was read is not at that path: a part of it became a
    /// symbolic link, or the file or a directory above it was moved or replaced. The bytes are then those of a file
    /// with another name or none.
    pub(super) fn read_resolved(&self, path: &PyPath) -> Py<Option<Rc<Contents>>> {
        let file = match open(path, |path| with_flags(path, WITHOUT_LINKS))? {
            Err(error) if error.raw_os_error() == Some(nix::libc::ELOOP) => return Ok(None),
            file => file.map_err(|error| failed(path, &error))?,
        };
        let contents = self.contents(path, &file)?;
        Ok(is_at(&file, &path.to_path_buf())?.then_some(contents))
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
        let file = with_flags(&path, WITHOUT_LINKS).unwrap();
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

        let file = with_flags(&path, WITHOUT_LINKS).unwrap();
        fs::remove_dir_all(&record).unwrap();
        assert!(!is_at(&file, &path).unwrap());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_directory_is_not_opened_as_a_file() {
        let error = through_links(&std::env::temp_dir()).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(nix::libc::EISDIR));
    }
}
