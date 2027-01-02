//! Filesystem steps that diagnostics and outputs quote, done as Python's `pathlib` does them on POSIX.
//!
//! Paths are bytes. `resolve` is `os.path.realpath(strict=False)` of Python 3.13 and later: missing parts and
//! symbolic-link loops are kept as written rather than refused.

use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

fn os(path: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(path))
}

/// `call`, made again while it returns `EINVAL` or `EISDIR`, up to a limit that still reports a lasting one. They come
/// from a call that reads a symbolic link just as `rename` replaces it, and a later call reads the new link. macOS
/// returns `EINVAL`: <https://github.com/kamui/code-review-bench/issues/682>. On ext4, Linux can read the replaced link
/// as empty and open the directory it is in, which a caller that wants a file reports as `EISDIR`.
pub(crate) fn past_replaced_links<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const RETRIES: usize = 15;
    for _ in 0..RETRIES {
        match call() {
            Err(error) if is_invalid(&error) || is_directory(&error) => {}
            result => return result,
        }
    }
    call()
}

fn is_invalid(error: &io::Error) -> bool {
    error.raw_os_error() == Some(nix::libc::EINVAL)
}

fn is_directory(error: &io::Error) -> bool {
    error.raw_os_error() == Some(nix::libc::EISDIR)
}

/// `Path(path).resolve()`. A relative path is taken from the current directory.
pub fn resolve(path: &[u8]) -> Vec<u8> {
    walk(path, Steps::Any, |link| std::fs::read_link(link)).0
}

/// The part that kept a path from being resolved, and why: a symbolic link that kept returning `EINVAL`, or a step
/// that the system does not take.
pub struct Unresolved {
    pub path: Vec<u8>,
    pub error: io::Error,
}

/// `resolve`, refused when a link stayed unreadable, since the path would then name the link and not where it leads.
pub fn resolve_through_links(path: &[u8]) -> Result<Vec<u8>, Unresolved> {
    resolved(path, Steps::Any)
}

/// `resolve_through_links` for a path that is then opened, refused where the system finds nothing at `path`, as at
/// `missing/../file`.
pub fn resolve_existing(path: &[u8]) -> Result<Vec<u8>, Unresolved> {
    resolved(path, Steps::AsTheSystem)
}

fn resolved(path: &[u8], steps: Steps) -> Result<Vec<u8>, Unresolved> {
    match walk(path, steps, |link| std::fs::read_link(link)) {
        (_, Some(unresolved)) => Err(unresolved),
        (resolved, None) => Ok(resolved),
    }
}

/// A link can move away and back while the check runs. Its inode still matches, but we may have
/// looked for the record when its target was out of use and temporarily gone.
#[cfg(target_os = "linux")]
mod movement {
    use nix::errno::Errno;
    use nix::sys::inotify::{AddWatchFlags as Events, InitFlags, Inotify, WatchDescriptor};
    use std::os::fd::AsRawFd;

    // Closing an inotify instance can cost a grace period. Reuse one queue per thread. Only the
    // watches for the current path are installed, and any event invalidates the whole check.
    thread_local! {
        static QUEUE: nix::Result<Inotify> = Inotify::init(InitFlags::IN_CLOEXEC | InitFlags::IN_NONBLOCK);
    }

    pub(super) struct Watch(WatchDescriptor);

    impl Watch {
        pub(super) fn new(link: &std::fs::File) -> nix::Result<Self> {
            let held = format!("/proc/self/fd/{}", link.as_raw_fd());
            QUEUE.with(|queue| {
                let queue = queue.as_ref().map_err(|error| *error)?;
                queue
                    .add_watch(held.as_str(), Events::IN_MOVE_SELF | Events::IN_ONESHOT)
                    .map(Self)
            })
        }

        pub(super) fn moved(&self) -> bool {
            QUEUE.with(|queue| {
                !matches!(
                    queue
                        .as_ref()
                        .map_err(|error| *error)
                        .and_then(Inotify::read_events),
                    Err(Errno::EAGAIN)
                )
            })
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            QUEUE.with(|queue| {
                if let Ok(queue) = queue {
                    let _ = queue.rm_watch(self.0);
                    // Discard IN_IGNORED from removing the watch.
                    let _ = queue.read_events();
                }
            });
        }
    }
}

#[cfg(target_os = "macos")]
mod movement {
    use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
    use std::os::fd::AsRawFd;

    pub(super) struct Watch(Kqueue, KEvent);

    impl Watch {
        pub(super) fn new(link: &std::fs::File) -> nix::Result<Self> {
            let queue = Kqueue::new()?;
            let change = KEvent::new(
                link.as_raw_fd() as usize,
                EventFilter::EVFILT_VNODE,
                EvFlags::EV_ADD,
                FilterFlag::NOTE_RENAME,
                0,
                0,
            );
            queue.kevent(&[change], &mut [], None)?;
            Ok(Self(queue, change))
        }

        pub(super) fn moved(&self) -> bool {
            let now = nix::libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            !matches!(self.0.kevent(&[], &mut [self.1], Some(now)), Ok(0))
        }
    }
}

/// Inspect a path without asking the system to follow a link. A missing name is meaningful here, so check that
/// the link we read was not replaced before the inspection finished: its old target may already be gone.
pub(crate) fn inspect_optional<T>(
    path: &[u8],
    steps: Steps,
    inspect: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<Option<T>> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    // An unlinked inode can be reused within the same timestamp tick. Hold the link itself open so a
    // second replacement cannot appear to be the first link again.
    #[cfg(target_os = "macos")]
    const LINK: i32 = nix::libc::O_SYMLINK | nix::libc::O_EVTONLY | nix::libc::O_NONBLOCK;
    #[cfg(not(target_os = "macos"))]
    const LINK: i32 = nix::libc::O_PATH | nix::libc::O_NOFOLLOW;

    #[cfg(target_os = "macos")]
    const DIRECTORY: i32 = nix::libc::O_EVTONLY | nix::libc::O_DIRECTORY | nix::libc::O_NOFOLLOW;
    #[cfg(not(target_os = "macos"))]
    const DIRECTORY: i32 = LINK | nix::libc::O_DIRECTORY;

    // Exchanging a parent can replace a link without moving the link itself. Start watching
    // each directory before looking up its children, including the last directory we inspect.
    let mut held = Vec::new();
    let observe = |path: &Path, link: bool| -> io::Result<()> {
        let file = std::fs::File::options()
            .read(true)
            .custom_flags(if link { LINK } else { DIRECTORY })
            .open(path)
            .map_err(io::Error::other)?;
        // An error setting up the watch (for example, a missing /proc) is never a missing record.
        let watch = movement::Watch::new(&file).map_err(|error| {
            io::Error::other(format!("cannot watch {}: {error}", path.display()))
        })?;
        held.push((path.to_owned(), file, watch, link));
        Ok(())
    };
    let (resolved, failure) = walk_observed(path, steps, observe, |link| std::fs::read_link(link));
    let found = match failure {
        Some(unresolved) if unresolved.error.kind() == io::ErrorKind::NotFound => None,
        Some(unresolved) => return Err(unresolved.error),
        None => Some(inspect(os(&resolved))?),
    };
    for (path, file, watch, link) in held.iter().rev() {
        let before = file.metadata()?;
        let after = std::fs::symlink_metadata(path)?;
        if watch.moved()
            || before.is_symlink() != *link
            || (before.dev(), before.ino()) != (after.dev(), after.ino())
        {
            return Err(io::Error::other("a symbolic link changed during the check"));
        }
    }
    Ok(found)
}

/// Which steps `walk` takes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Steps {
    /// Any, as Python does: also to a missing part, and from there to what would be its parent.
    Any,
    /// As in `Any`, but only a missing component can be passed over. An unchecked link could lead elsewhere.
    AllowMissing,
    /// Those the system takes: to a part that exists, and a `..`, a `.` or the end of `name/` only from a directory. The
    /// first other step ends the walk, so that nothing is looked up below a part that was not found.
    AsTheSystem,
    /// AsTheSystem, but a final file link may switch between ordinary siblings. The caller
    /// reads the resolved file without following any further links.
    Attempt,
}

/// `resolve`, with the first part that kept the path from being resolved.
fn walk(
    path: &[u8],
    steps: Steps,
    read_link: impl FnMut(&Path) -> io::Result<PathBuf>,
) -> (Vec<u8>, Option<Unresolved>) {
    walk_observed(path, steps, |_, _| Ok(()), read_link)
}

fn walk_observed(
    path: &[u8],
    steps: Steps,
    mut observe: impl FnMut(&Path, bool) -> io::Result<()>,
    mut read_link: impl FnMut(&Path) -> io::Result<PathBuf>,
) -> (Vec<u8>, Option<Unresolved>) {
    enum Part {
        Name(Vec<u8>),
        /// A symbolic link whose target parts precede this marker on the stack has been resolved.
        Resolved(Vec<u8>),
    }
    let mut rest: Vec<Part> = path
        .split(|byte| *byte == b'/')
        .rev()
        .map(|part| Part::Name(part.to_vec()))
        .collect();
    let mut current: Vec<u8> = if path.starts_with(b"/") {
        b"/".to_vec()
    } else {
        std::env::current_dir()
            .map(|directory| directory.as_os_str().as_bytes().to_vec())
            .unwrap_or_else(|_| b"/".to_vec())
    };
    let mut seen: std::collections::HashMap<Vec<u8>, Option<Vec<u8>>> = Default::default();
    let mut unresolved = None;
    while let Some(part) = rest.pop() {
        let name = match part {
            Part::Resolved(link) => {
                seen.insert(link, Some(current.clone()));
                continue;
            }
            Part::Name(name) => name,
        };
        let stays = name.is_empty() || name == b".";
        if matches!(steps, Steps::AsTheSystem | Steps::Attempt)
            && (stays || name == b"..")
            && let Err(error) = std::fs::metadata(os(&current).join("."))
        {
            let path = current.clone();
            return (current, Some(Unresolved { path, error }));
        }
        if stays {
            continue;
        }
        if name == b".." {
            let cut = current.iter().rposition(|byte| *byte == b'/').unwrap_or(0);
            current.truncate(cut.max(1));
            continue;
        }
        let mut next = current.clone();
        if next != b"/" {
            next.push(b'/');
        }
        next.extend_from_slice(&name);
        if let Some(known) = seen.get(&next) {
            if steps != Steps::Any && known.is_none() {
                let error = io::Error::from_raw_os_error(nix::libc::ELOOP);
                return (next.clone(), Some(Unresolved { path: next, error }));
            }
            current = known.clone().unwrap_or_else(|| next.clone());
            continue;
        }
        let target = past_replaced_links(|| {
            let link = os(&next);
            let found = std::fs::symlink_metadata(link)?;
            if steps == Steps::Attempt && rest.is_empty() && found.is_symlink() {
                // A single file name stays in the directory already under watch. For any
                // other target, read the link again under watch before taking another step.
                let target = read_link(link)?;
                if target.file_name() == Some(target.as_os_str())
                    && link.with_file_name(&target).symlink_metadata()?.is_file()
                {
                    return Ok(Some(target));
                }
            }
            if found.is_dir() || found.is_symlink() {
                observe(link, found.is_symlink())?;
            }
            found.is_symlink().then(|| read_link(link)).transpose()
        });
        let target = match target {
            Ok(target) => target,
            Err(error) => {
                let path = next.clone();
                if matches!(steps, Steps::AsTheSystem | Steps::Attempt)
                    || (steps == Steps::AllowMissing && error.kind() != io::ErrorKind::NotFound)
                {
                    return (next, Some(Unresolved { path, error }));
                }
                if unresolved.is_none() && is_invalid(&error) {
                    unresolved = Some(Unresolved { path, error });
                }
                None
            }
        };
        let Some(target) = target else {
            current = next;
            continue;
        };
        let target = target.as_os_str().as_bytes().to_vec();
        if target.starts_with(b"/") {
            current = b"/".to_vec();
        }
        seen.insert(next.clone(), None);
        rest.push(Part::Resolved(next));
        rest.extend(
            target
                .split(|byte| *byte == b'/')
                .rev()
                .map(|part| Part::Name(part.to_vec())),
        );
    }
    (current, unresolved)
}

fn parts(path: &[u8]) -> Vec<&[u8]> {
    path.split(|byte| *byte == b'/')
        .filter(|part| !part.is_empty() && *part != b".")
        .collect()
}

/// The parts of `path` below `base`, for two absolute paths, or `None` when `path` is not inside `base`.
pub fn relative_parts<'a>(path: &'a [u8], base: &[u8]) -> Option<Vec<&'a [u8]>> {
    let inner = parts(path);
    let outer = parts(base);
    (inner.len() >= outer.len() && inner[..outer.len()] == outer[..])
        .then(|| inner[outer.len()..].to_vec())
}

/// `path.relative_to(base)` as text, with the `ValueError` message for a path outside `base`.
pub fn relative_to(path: &[u8], base: &[u8]) -> Result<Vec<u8>, String> {
    relative_parts(path, base)
        .map(|parts| {
            if parts.is_empty() {
                b".".to_vec()
            } else {
                parts.join(&b'/')
            }
        })
        .ok_or_else(|| {
            let text = |bytes: &[u8]| crate::pytext::repr(&crate::pytext::surrogateescape(bytes));
            format!("{} is not in the subpath of {}", text(path), text(base))
        })
}

/// The names in a directory, in the order the system lists them; nothing when it cannot be listed, as a
/// `pathlib` glob ignores the error.
pub fn names(directory: &[u8]) -> Vec<Vec<u8>> {
    let Ok(entries) = std::fs::read_dir(os(directory)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().as_bytes().to_vec())
        .collect()
}

pub fn is_dir(path: &[u8]) -> bool {
    os(path).is_dir()
}

/// Whether the path names an entry, without following a final symbolic link.
pub fn lexists(path: &[u8]) -> bool {
    std::fs::symlink_metadata(os(path)).is_ok()
}

/// `posixpath.normpath`.
pub fn normpath(path: &[u8]) -> Vec<u8> {
    if path.is_empty() {
        return b".".to_vec();
    }
    let initial: &[u8] = if path.starts_with(b"//") && !path.starts_with(b"///") {
        b"//"
    } else if path.starts_with(b"/") {
        b"/"
    } else {
        b""
    };
    let mut parts: Vec<&[u8]> = Vec::new();
    for part in path.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." if !initial.is_empty() && parts.is_empty() => {}
            b".." if parts.last().is_some_and(|last| *last != b"..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let joined = [initial, &parts.join(&b'/')].concat();
    if joined.is_empty() {
        b".".to_vec()
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_passing_einval_or_eisdir_is_read_past() {
        let failing = |errno: i32, times: usize| {
            let mut calls = 0;
            let result = past_replaced_links(|| {
                calls += 1;
                if calls <= times {
                    Err(io::Error::from_raw_os_error(errno))
                } else {
                    Ok(())
                }
            });
            (result.map_err(|error| error.raw_os_error().unwrap()), calls)
        };
        for passing in [nix::libc::EINVAL, nix::libc::EISDIR] {
            assert_eq!(failing(passing, 3), (Ok(()), 4));
            assert_eq!(failing(passing, usize::MAX).0, Err(passing));
        }
        let missing = nix::libc::ENOENT;
        assert_eq!(failing(missing, 3), (Err(missing), 1));
    }

    #[test]
    fn a_link_that_stays_unreadable_is_reported_and_one_that_became_a_file_is_not() {
        let base = std::env::temp_dir().join(format!("bench-tools-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let link = base.join("link");
        let path = link.as_os_str().as_bytes();
        std::os::unix::fs::symlink("target", &link).unwrap();
        let invalid = || Err(io::Error::from_raw_os_error(nix::libc::EINVAL));

        let (resolved, unread) = walk(path, Steps::Any, |_| invalid());
        let unread = unread.unwrap();
        assert_eq!((resolved.as_slice(), unread.path.as_slice()), (path, path));
        assert_eq!(unread.error.raw_os_error(), Some(nix::libc::EINVAL));

        let (resolved, unread) = walk(path, Steps::Any, |link| {
            std::fs::remove_file(link)?;
            std::fs::write(link, "")?;
            invalid()
        });
        assert_eq!(resolved, path);
        assert!(unread.is_none());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn resolve_follows_links_and_keeps_missing_parts() {
        let base = std::env::temp_dir().join(format!("bench-tools-pyfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("real/inner")).unwrap();
        std::os::unix::fs::symlink("real", base.join("link")).unwrap();
        std::os::unix::fs::symlink("loop", base.join("loop")).unwrap();
        let root = resolve(base.as_os_str().as_bytes());
        let join = |tail: &str| [root.as_slice(), tail.as_bytes()].concat();
        assert_eq!(resolve(&join("/link/inner")), join("/real/inner"));
        assert_eq!(resolve(&join("/link/missing/../x")), join("/real/x"));
        assert_eq!(resolve(&join("/loop/x")), join("/loop/x"));
        assert_eq!(resolve(&join("/./real//inner/")), join("/real/inner"));
        assert_eq!(resolve(b"/.."), b"/".to_vec());
        assert_eq!(
            relative_to(&join("/real/inner"), &root),
            Ok(b"real/inner".to_vec())
        );
        assert!(relative_to(b"/elsewhere", &root).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn an_existing_path_is_resolved_only_where_the_system_finds_it() {
        let base = crate::test_scratch("resolve-existing").join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("directory")).unwrap();
        std::fs::write(base.join("file"), "").unwrap();
        for (link, target) in [
            ("link", "directory/../file"),
            ("below-missing", "missing/../file"),
            ("below-file", "file/../file"),
            ("file-as-directory", "file/"),
            ("loop", "loop"),
        ] {
            std::os::unix::fs::symlink(target, base.join(link)).unwrap();
        }
        let base = base.canonicalize().unwrap();
        for (name, leads_to) in [
            ("link", Some("file")),
            ("directory/../link", Some("file")),
            ("missing", None),
            ("directory/./missing", None),
            ("file/below", None),
            ("below-missing", None),
            ("below-file", None),
            ("file-as-directory", None),
            ("loop/../file", None),
        ] {
            let path = base.join(name);
            let resolved = resolve_existing(path.as_os_str().as_bytes());
            let error = std::fs::metadata(&path).map_err(|error| error.raw_os_error());
            match (resolved, leads_to) {
                (Ok(resolved), Some(to)) => assert_eq!(os(&resolved), base.join(to), "{name}"),
                (Err(refused), None) => {
                    assert_eq!(Err(refused.error.raw_os_error()), error.map(drop), "{name}");
                }
                (resolved, _) => panic!("{name}: refused is {}", resolved.is_err()),
            }
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
