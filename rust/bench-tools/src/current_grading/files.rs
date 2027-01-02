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

const ATTEMPTS: usize = 16;

/// What `attempt` returned, which resolves a path and reads the file there. A path that changes in between can lead to
/// another file or to one that is gone by then, so an inner error is followed by another attempt, up to a limit that
/// still reports a lasting one. An outer error is returned at once.
pub(super) fn attempted<T, E>(
    mut attempt: impl FnMut() -> Result<Result<T, E>, E>,
) -> Result<T, E> {
    for _ in 1..ATTEMPTS {
        if let Ok(found) = attempt()? {
            return Ok(found);
        }
    }
    attempt()?
}

fn led_elsewhere() -> Raised {
    Raised::Os(format!(
        "the path led to another file each of the {ATTEMPTS} times it was read"
    ))
}

fn readable(found: &Metadata) -> Py<()> {
    if found.is_file() || found.is_dir() {
        return Ok(());
    }
    Err(Raised::Os("not a regular file".into()))
}

/// The file at the resolved `path`, which errors call `name`. An open that led to another place, because a part of
/// `path` is a symbolic link by now, is refused. The open must not wait for a writer. A FIFO or device is refused before
/// it is opened, because opening a FIFO releases a writer that waits for a reader. One swapped in after that check is
/// refused once open.
fn open(name: &PyPath, path: &Path) -> Py<File> {
    let failed = |error| failed(name, &error);
    readable(&past_replaced_links(|| std::fs::metadata(path)).map_err(failed)?)?;
    let file = without_links(path).map_err(|error| match error.raw_os_error() {
        Some(nix::libc::ELOOP) => led_elsewhere(),
        _ => failed(error),
    })?;
    readable(&file.metadata().map_err(failed)?)?;
    // On macOS the open has refused every link.
    if cfg!(target_os = "macos") || is_at(&file, path)? {
        Ok(file)
    } else {
        Err(led_elsewhere())
    }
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

/// The file that `path` leads to.
///
/// The system does not get to follow the links, because on ext4 Linux can read one that `rename` replaces as empty. It
/// then goes on in the directory that holds the link, and opens another file there without an error:
/// <https://github.com/kamui/code-review-bench/issues/723>.
fn open_through_links(path: &PyPath) -> Py<File> {
    let resolved = pyfs::resolve_existing(path.as_bytes())
        .map_err(|unresolved| failed(path, &unresolved.error))?;
    open(path, &PyPath::new(&resolved).to_path_buf())
}

/// Whether `path` names `file`. The system gives the whole path of an open file at once, so no rename falls between
/// two parts of it. Every read asks for it, so none works where `/proc` is not mounted.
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

    let called = |file: &File| -> io::Result<std::path::PathBuf> {
        let mut name = std::path::PathBuf::new();
        fcntl(file, FcntlArg::F_GETPATH(&mut name))?;
        Ok(name)
    };
    let named = || {
        let name = called(file)?;
        if name == path {
            return Ok(true);
        }
        // As in `open`: a FIFO that is at `path` by now must not be opened.
        let now = past_replaced_links(|| std::fs::metadata(path))?;
        Ok(readable(&now).is_ok() && called(&without_links(path)?)? == name)
    };
    match named().and_then(|named| Ok(named && file.metadata()?.nlink() > 0)) {
        Err(error) if means_path_changed(&error) => Ok(false),
        found => {
            found.map_err(|error| failed(&PyPath::new(path.as_os_str().as_encoded_bytes()), &error))
        }
    }
}

/// Whether `error`, from a path that a file was just opened at, says that the path leads elsewhere by now: a part of it
/// is missing, or is a symbolic link or another kind of file. `EINVAL` comes from a link that is being replaced.
#[cfg(target_os = "macos")]
fn means_path_changed(error: &io::Error) -> bool {
    use nix::libc::{EINVAL, EISDIR, ELOOP, ENOENT, ENOTDIR};

    matches!(
        error.raw_os_error(),
        Some(ENOENT | ENOTDIR | ELOOP | EISDIR | EINVAL)
    )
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
    /// What the file that `path` leads to holds.
    pub(super) fn read(&self, path: &PyPath) -> Py<Rc<Contents>> {
        if path.as_bytes().contains(&0) {
            return Err(Raised::Value("embedded null byte".into()));
        }
        attempted(|| Ok(open_through_links(path).and_then(|file| self.contents(path, &file))))
    }

    /// What the file at the resolved `path` holds. One that `path` only leads to through a link is refused.
    pub(super) fn read_resolved(&self, path: &PyPath) -> Py<Rc<Contents>> {
        self.contents(path, &open(path, &path.to_path_buf())?)
    }

    /// `read_resolved`, refused as well when the file is not at that path once it was read, because the file or a
    /// directory above it was moved or replaced. The bytes are then those of a file with another name or none. The outer
    /// error comes from that last check. It does not mean that the path changed, so resolving it again is no help.
    pub(super) fn read_in_place(&self, path: &PyPath) -> Py<Py<Rc<Contents>>> {
        let resolved = path.to_path_buf();
        let read = open(path, &resolved).and_then(|file| Ok((self.contents(path, &file)?, file)));
        Ok(match read {
            Ok((contents, file)) if is_at(&file, &resolved)? => Ok(contents),
            Ok(_) => Err(led_elsewhere()),
            Err(raised) => Err(raised),
        })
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
    fn a_path_that_leads_elsewhere_by_now_does_not_name_an_open_file() {
        let directory = scratch("led-elsewhere").canonicalize().unwrap();
        let (path, aside) = (directory.join("record/file"), directory.join("aside"));
        fs::create_dir(directory.join("record")).unwrap();
        fs::write(&path, "").unwrap();
        let file = without_links(&path).unwrap();
        fs::rename(&path, &aside).unwrap();
        let names = || is_at(&file, &path);

        assert_eq!(names(), Ok(false), "missing");
        for target in ["../aside", "file"] {
            lead_to(&path, target);
            assert_eq!(names(), Ok(false), "link to {target}");
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(names(), Ok(false), "directory");
        fs::remove_dir_all(directory.join("record")).unwrap();
        fs::write(directory.join("record"), "").unwrap();
        assert_eq!(names(), Ok(false), "below a file");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_fifo_that_replaced_an_open_file_leaves_its_waiting_writer_alone() {
        use std::sync::mpsc::{RecvTimeoutError, channel};
        use std::time::Duration;

        let directory = scratch("replaced-by-fifo").canonicalize().unwrap();
        let path = directory.join("file");
        fs::write(&path, "").unwrap();
        let file = without_links(&path).unwrap();
        fs::rename(&path, directory.join("aside")).unwrap();
        nix::unistd::mkfifo(&path, nix::sys::stat::Mode::S_IRWXU).unwrap();
        let (send, opened_for_writing) = channel();
        let writer = {
            let path = path.clone();
            std::thread::spawn(move || {
                send.send(()).unwrap();
                let opened = File::options().write(true).open(path);
                send.send(()).unwrap();
                opened.map(drop)
            })
        };
        opened_for_writing.recv().unwrap();
        std::thread::sleep(Duration::from_millis(200));

        assert_eq!(is_at(&file, &path), Ok(false));
        let connected = opened_for_writing.recv_timeout(Duration::from_millis(500));
        assert_eq!(connected, Err(RecvTimeoutError::Timeout));

        drop(File::open(&path).unwrap());
        writer.join().unwrap().unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    /// macOS opens a path that it spells differently a second time. The one descriptor left here is taken by the first.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_error_of_the_second_open_is_reported_at_once_as_itself() {
        use nix::sys::resource::{Resource, getrlimit, setrlimit};

        const CHILD: &str = "BENCH_TEST_ONE_DESCRIPTOR_LEFT";
        // The limit holds for the whole process, so the other tests must not share it.
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("--exact")
                .arg(std::thread::current().name().unwrap())
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let directory = scratch("one-descriptor").canonicalize().unwrap();
        fs::write(directory.join("file"), "").unwrap();
        let path = PyPath::new(directory.join("FILE").as_os_str().as_encoded_bytes());
        let files = Files::default();
        let read = || files.read_in_place(&path).map(|read| read.map(drop));
        assert_eq!(read(), Ok(Ok(())));

        let (_, most) = getrlimit(Resource::RLIMIT_NOFILE).unwrap();
        setrlimit(Resource::RLIMIT_NOFILE, 64, most).unwrap();
        let mut taken: Vec<File> = std::iter::repeat_with(|| File::open("/dev/null"))
            .map_while(Result::ok)
            .collect();
        taken.pop();
        let refused = read();
        drop(taken);
        let too_many = io::Error::from_raw_os_error(nix::libc::EMFILE);
        assert_eq!(refused, Err(failed(&path, &too_many)));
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

    fn scratch(group: &str) -> std::path::PathBuf {
        let directory = crate::test_scratch(group).join(std::process::id().to_string());
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn lead_to(link: &Path, target: &str) {
        let next = link.with_extension("next");
        std::os::unix::fs::symlink(target, &next).unwrap();
        fs::rename(next, link).unwrap();
    }

    #[test]
    fn a_replaced_link_never_leads_to_a_file_beside_it() {
        let directory = scratch("beside-link");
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
        let directory = scratch("resolved-path");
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
            let found = found.map(drop);
            let expected = if opened { Ok(()) } else { Err(led_elsewhere()) };
            assert_eq!(found, expected, "{name}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_file_is_read_while_its_link_moves_on_and_the_old_directory_goes() {
        let directory = scratch("moving-link");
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
        let directory = scratch("refused-read");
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
