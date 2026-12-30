//! Files one command reads more than once. A saved review is named by its claims, its grades and its batch's
//! fingerprint, and each of them hashes and parses it.

use crate::pyfs::{self, past_replaced_links};
use crate::pyjson::Value;
use crate::pytext::{self, PyPath};
use crate::pyvalue::{self, Py, Raised};
use crate::sha256;
use nix::fcntl::{self, OFlag};
use nix::sys::stat::Mode;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read};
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

fn through_links(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true).custom_flags(nix::libc::O_NONBLOCK);
    past_replaced_links(|| options.open(path))
}

/// The file `parts` lead to below `base`, or `ELOOP` when one of them is a symbolic link.
fn without_links(base: &Path, parts: &[&[u8]]) -> io::Result<File> {
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    parts.iter().try_fold(through_links(base)?, |parent, part| {
        Ok(fcntl::openat(&parent, *part, flags, Mode::empty())?.into())
    })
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
        self.contents(path, file)
    }

    /// `read` for a resolved path inside `base`, or `None` when a part of it below `base` is a symbolic link by now,
    /// so that the bytes are never those of a file with another name.
    pub(super) fn read_resolved(&self, path: &PyPath, base: &PyPath) -> Py<Option<Rc<Contents>>> {
        let parts =
            pyfs::relative_parts(path.as_bytes(), base.as_bytes()).expect("path is inside base");
        match open(path, |_| without_links(&base.to_path_buf(), &parts))? {
            Err(error) if error.raw_os_error() == Some(nix::libc::ELOOP) => Ok(None),
            file => {
                let file = file.map_err(|error| failed(path, &error))?;
                self.contents(path, file).map(Some)
            }
        }
    }

    fn contents(&self, path: &PyPath, mut file: File) -> Py<Rc<Contents>> {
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
}
