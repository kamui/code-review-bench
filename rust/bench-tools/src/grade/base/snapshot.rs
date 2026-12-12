//! A controller owns the watches. Grade processes have a private socket on their otherwise closed
//! stdin, so a restart cannot inherit a previous controller's verification.
use nix::sys::inotify::{AddWatchFlags as Events, InitFlags, Inotify};
use nix::sys::statfs::{BTRFS_SUPER_MAGIC, EXT4_SUPER_MAGIC, TMPFS_MAGIC, XFS_SUPER_MAGIC, statfs};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const CHANNEL: &str = "BENCH_REGRADE_CONTROLLER";

fn roots(clone: &Path) -> io::Result<Vec<(PathBuf, u64, u64)>> {
    let mut result = Vec::new();
    for path in [
        clone.to_owned(),
        clone.with_file_name("clone-cache"),
        clone.with_file_name("clone-work"),
    ] {
        match path.symlink_metadata() {
            Ok(m) if m.is_dir() => result.push((path, m.dev(), m.ino())),
            Err(e) if path != clone && e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(io::Error::other("invalid shared base directory")),
        }
    }
    Ok(result)
}

struct Watch {
    events: Inotify,
    roots: Vec<(PathBuf, u64, u64)>,
}

impl Watch {
    fn start(clone: &Path) -> io::Result<Self> {
        let roots = roots(clone)?;
        let events = Inotify::init(InitFlags::IN_CLOEXEC | InitFlags::IN_NONBLOCK)?;
        for (path, dev, _) in &roots {
            if !matches!(
                statfs(path.as_path())?.filesystem_type(),
                EXT4_SUPER_MAGIC | XFS_SUPER_MAGIC | TMPFS_MAGIC | BTRFS_SUPER_MAGIC
            ) {
                return Err(io::Error::other("unsupported filesystem"));
            }
            Self::add(&events, path, *dev, &clone.join(".git"))?;
        }
        Ok(Self { events, roots })
    }

    fn add(events: &Inotify, path: &Path, dev: u64, git: &Path) -> io::Result<()> {
        let mask = Events::IN_MODIFY
            | Events::IN_ATTRIB
            | Events::IN_CLOSE_WRITE
            | Events::IN_MOVE
            | Events::IN_CREATE
            | Events::IN_DELETE
            | Events::IN_DELETE_SELF
            | Events::IN_MOVE_SELF
            | Events::IN_DONT_FOLLOW;
        events.add_watch(path, mask | Events::IN_ONLYDIR)?;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.dev() != dev {
                return Err(io::Error::other("nested filesystem"));
            }
            if meta.is_dir() {
                Self::add(events, &entry.path(), dev, git)?;
            } else if meta.is_file() {
                // inotify misses mmap writes. A writable mapping must first undo the read-only mode.
                if !path.starts_with(git) && !meta.permissions().readonly() {
                    return Err(io::Error::other("writable base file"));
                }
                if meta.nlink() > 1 {
                    events.add_watch(entry.path().as_path(), mask)?;
                }
            }
        }
        Ok(())
    }

    fn unchanged(&self, clone: &Path) -> bool {
        roots(clone).is_ok_and(|r| r == self.roots)
            && matches!(self.events.read_events(), Err(nix::errno::Errno::EAGAIN))
    }
}

struct Pin {
    receipt: [u8; 64],
    watch: Option<Watch>,
    invalid: bool,
}

#[derive(Default)]
pub(crate) struct Controller(Mutex<HashMap<PathBuf, Arc<Mutex<Option<Pin>>>>>);

impl Controller {
    pub(crate) fn run(
        &self,
        command: &mut std::process::Command,
    ) -> io::Result<std::process::ExitStatus> {
        let (server, child) = match UnixStream::pair() {
            Ok(pair) => pair,
            Err(error) => {
                eprintln!("shared bases: full verification per batch ({error})");
                return command.status();
            }
        };
        let mut server = File::from(OwnedFd::from(server));
        let mut process = command
            .env(CHANNEL, std::process::id().to_string())
            .stdin(OwnedFd::from(child))
            .spawn()?;
        command.stdin(std::process::Stdio::null());
        let result = self.serve(&mut server);
        drop(server);
        let status = process.wait()?;
        result?;
        Ok(status)
    }

    fn serve(&self, socket: &mut File) -> io::Result<()> {
        let mut size = [0; 2];
        while socket.read(&mut size[..1])? != 0 {
            socket.read_exact(&mut size[1..])?;
            let mut request = [0];
            socket.read_exact(&mut request)?;
            let mut bytes = vec![0; u16::from_be_bytes(size).into()];
            socket.read_exact(&mut bytes)?;
            let clone = Path::new(std::ffi::OsStr::from_bytes(&bytes));
            let slot = self
                .0
                .lock()
                .unwrap()
                .entry(clone.to_owned())
                .or_default()
                .clone();
            let mut pin = slot.lock().unwrap();
            if request == *b"N" {
                socket.write_all(if pin.is_some() { b"X" } else { b"K" })?;
                continue;
            }
            let mut watch = None;
            match pin.as_mut() {
                Some(Pin { invalid: true, .. }) => {
                    socket.write_all(b"X")?;
                    continue;
                }
                Some(Pin {
                    watch: Some(active),
                    invalid,
                    ..
                }) => {
                    if !active.unchanged(clone) {
                        socket.write_all(b"X")?;
                        *invalid = true;
                        continue;
                    }
                    socket.write_all(b"P")?;
                }
                _ => {
                    if pin.is_none() {
                        match Watch::start(clone) {
                            Ok(active) => watch = Some(active),
                            Err(error) => eprintln!(
                                "shared base {}: full verification per batch ({error})",
                                clone.display()
                            ),
                        }
                    }
                    socket.write_all(if watch.is_some() { b"W" } else { b"F" })?;
                }
            }
            let mut receipt = [0; 64];
            if let Err(e) = socket.read_exact(&mut receipt) {
                if e.kind() == io::ErrorKind::UnexpectedEof {
                    return Ok(());
                }
                return Err(e);
            }
            if receipt == [0; 64] {
                continue;
            }
            let entry = pin.get_or_insert(Pin {
                receipt,
                watch,
                invalid: false,
            });
            if entry.receipt != receipt || entry.watch.as_ref().is_some_and(|w| !w.unchanged(clone))
            {
                entry.invalid = true;
                socket.write_all(b"X")?;
            } else {
                socket.write_all(b"K")?;
            }
        }
        Ok(())
    }
}

static SOCKET: OnceLock<File> = OnceLock::new();

pub fn connect_controller() -> io::Result<()> {
    let parent = nix::unistd::getppid();
    if std::env::var(CHANNEL).is_ok_and(|v| v == parent.to_string())
        && fs::read_link(format!("/proc/{parent}/exe"))
            .is_ok_and(|p| Some(p) == std::env::current_exe().ok())
    {
        let socket = File::from(std::io::stdin().as_fd().try_clone_to_owned()?);
        nix::unistd::dup2_stdin(fs::File::open("/dev/null")?)?;
        SOCKET
            .set(socket)
            .map_err(|_| io::Error::other("controller already connected"))?;
    }
    Ok(())
}

pub(in crate::grade) fn enabled() -> bool {
    SOCKET.get().is_some()
}

pub(super) struct Check {
    socket: Option<File>,
    pub(super) full: bool,
}

fn request(channel: &File, clone: &Path, operation: u8) -> io::Result<(File, u8)> {
    let mut socket = channel.try_clone()?;
    let bytes = clone.as_os_str().as_bytes();
    let length = u16::try_from(bytes.len()).map_err(io::Error::other)?;
    socket.write_all(&length.to_be_bytes())?;
    socket.write_all(&[operation])?;
    socket.write_all(bytes)?;
    let mut mode = [0];
    socket.read_exact(&mut mode)?;
    Ok((socket, mode[0]))
}

pub(super) fn allow_build(clone: &Path) -> io::Result<()> {
    if let Some(channel) = SOCKET.get()
        && request(channel, clone, b'N')?.1 != b'K'
    {
        return Err(io::Error::other("pinned base receipt disappeared"));
    }
    Ok(())
}

impl Check {
    pub(super) fn begin(clone: &Path) -> io::Result<Self> {
        let Some(channel) = SOCKET.get() else {
            eprintln!(
                "shared base {}: full verification per batch",
                clone.display()
            );
            return Ok(Self {
                socket: None,
                full: true,
            });
        };
        let (socket, mode) = request(channel, clone, b'V')?;
        let label = match mode {
            b'P' => "verified snapshot",
            b'W' => "full verification with host watches",
            b'F' => "full verification per batch",
            _ => return Err(io::Error::other("shared base changed on host")),
        };
        eprintln!("shared base {}: {label}", clone.display());
        Ok(Self {
            socket: Some(socket),
            full: mode != b'P',
        })
    }

    pub(super) fn finish(mut self, hash: &str) -> io::Result<()> {
        if let Some(mut socket) = self.socket.take() {
            socket.write_all(hash.as_bytes())?;
            let mut result = [0];
            socket.read_exact(&mut result)?;
            if result != *b"K" {
                return Err(io::Error::other("shared base or receipt changed on host"));
            }
        }
        Ok(())
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        if let Some(socket) = &mut self.socket {
            let _ = socket.write_all(&[0; 64]);
        }
    }
}

pub(super) fn protect(clone: &Path) -> io::Result<()> {
    fn visit(path: &Path, clone: &Path, links: &mut HashMap<(u64, u64), u64>) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if path == clone && entry.file_name() == ".git" {
                continue;
            }
            let m = entry.metadata()?;
            if m.is_dir() {
                visit(&entry.path(), clone, links)?;
            } else if m.is_file() && !m.permissions().readonly() {
                if m.nlink() > 1 {
                    let seen = links.entry((m.dev(), m.ino())).or_default();
                    *seen += 1;
                    if *seen != m.nlink() {
                        continue;
                    }
                }
                let mut perms = m.permissions();
                perms.set_readonly(true);
                let file = File::options()
                    .read(true)
                    .custom_flags(nix::libc::O_NOFOLLOW)
                    .open(entry.path())?;
                file.set_permissions(perms)?;
            }
        }
        Ok(())
    }
    let mut links = HashMap::new();
    for (path, _, _) in roots(clone)? {
        visit(&path, clone, &mut links)?;
    }
    Ok(())
}
