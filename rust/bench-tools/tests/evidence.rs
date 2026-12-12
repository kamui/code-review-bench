//! Durability and interruption of evidence restoration, through a recording `Disk` and a fake `Remote`.

use bench_tools::archive::PackageWriter;
use bench_tools::evidence::{self, Disk, Error, Remote, Store, System, Upload};
use bench_tools::pyjson::{self, Duplicates, Value};
use bench_tools::pytext::PyPath;
use bench_tools::sha256;
use std::cell::Cell;
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const MEMBERS: [(&str, u32, &[u8]); 3] = [
    (
        "artifacts/workspaces/r1/probe.sh",
        0o755,
        b"#!/bin/sh\nexit 0\n",
    ),
    (
        "bench/runs/r1/attempts/att-001/review.md",
        0o644,
        b"# Review\n\nNo findings.\n",
    ),
    ("docs/evidence/r1/notes.txt", 0o600, b"private notes\n"),
];

fn scratch(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "bench-tools-evidence-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::canonicalize(&path).unwrap()
}

/// A canonical directory for verify's temporary directories; on macOS the system one lies below a symlink.
fn scratch_temporary() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "bench-tools-evidence-temporary-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&path).unwrap();
    std::fs::canonicalize(&path).unwrap()
}

fn py(path: &Path) -> PyPath {
    PyPath::new(path.as_os_str().as_bytes())
}

fn package() -> Vec<u8> {
    let mut writer = PackageWriter::new(Vec::new());
    for (name, mode, data) in MEMBERS {
        writer
            .append(name.as_bytes(), data.len() as u64, mode, &mut &data[..])
            .unwrap();
    }
    writer.finish().unwrap()
}

fn manifest(archive: &[u8]) -> Value {
    let sha = sha256::hex_digest(archive);
    let members: Vec<String> = MEMBERS
        .iter()
        .map(|(name, mode, data)| {
            format!(
                r#"{{"path": "{name}", "sha256": "{}", "bytes": {}, "mode": {mode}, "kind": "evidence"}}"#,
                sha256::hex_digest(data),
                data.len()
            )
        })
        .collect();
    let text = format!(
        r#"{{"schema_version": 1, "repository": "canonical/bench", "tag": "evidence-test", "subjects": ["r1"],
        "packages": [{{"asset": "{sha}.tar.gz", "sha256": "{sha}", "bytes": {}, "members": [{}],
        "publication": {{"release_id": 7, "asset_id": 101, "sha256": "{sha}", "verified_at": "2026-10-19T12:00:00+00:00"}}}}]}}"#,
        archive.len(),
        members.join(", ")
    );
    pyjson::loads(&text, Duplicates::KeepLast).unwrap()
}

/// A release holding one asset, which may fail its download.
struct FakeRemote {
    archive: Vec<u8>,
    downloads: Cell<u32>,
    fail_download: bool,
}

impl FakeRemote {
    fn new(archive: &[u8]) -> Self {
        Self {
            archive: archive.to_vec(),
            downloads: Cell::new(0),
            fail_download: false,
        }
    }
}

impl Remote for FakeRemote {
    fn release(&mut self, _repository: &str, _tag: &str) -> Result<Value, Error> {
        let sha = sha256::hex_digest(&self.archive);
        let text = format!(
            r#"{{"id": 7, "draft": false, "assets": [{{"id": 101, "name": "{sha}.tar.gz", "size": {}}}]}}"#,
            self.archive.len()
        );
        Ok(pyjson::loads(&text, Duplicates::KeepLast).unwrap())
    }

    fn download(
        &mut self,
        _repository: &str,
        asset_id: &str,
        destination: &mut dyn Write,
        limit: u64,
    ) -> Result<(), Error> {
        assert_eq!(asset_id, "101");
        assert!(self.archive.len() as u64 <= limit);
        self.downloads.set(self.downloads.get() + 1);
        if self.fail_download {
            destination
                .write_all(&self.archive[..self.archive.len() / 2])
                .unwrap();
            return Err(Error::Io("connection reset by peer".to_string()));
        }
        destination.write_all(&self.archive).unwrap();
        Ok(())
    }

    fn upload(
        &mut self,
        _repository: &str,
        _tag: &str,
        _archive: &PyPath,
    ) -> Result<Upload, Error> {
        unreachable!("restoration never uploads")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Create(PathBuf),
    Sync(PathBuf),
    Link(PathBuf, PathBuf),
    SyncDir(PathBuf),
    Rename(PathBuf, PathBuf),
}

/// The host filesystem, recording each effect and failing the effect numbered `fail_at`, as a crash would stop it.
struct Recording {
    events: Vec<Event>,
    fail_at: Option<usize>,
}

impl Recording {
    fn new(fail_at: Option<usize>) -> Self {
        Self {
            events: Vec::new(),
            fail_at,
        }
    }

    fn record(&mut self, event: Event) -> io::Result<()> {
        if self.fail_at == Some(self.events.len()) {
            return Err(io::Error::other("injected interruption"));
        }
        self.events.push(event);
        Ok(())
    }
}

impl Disk for Recording {
    fn create(&mut self, path: &Path) -> io::Result<File> {
        self.record(Event::Create(path.to_path_buf()))?;
        System.create(path)
    }

    fn sync(&mut self, file: &File, path: &Path) -> io::Result<()> {
        self.record(Event::Sync(path.to_path_buf()))?;
        System.sync(file, path)
    }

    fn link(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        self.record(Event::Link(from.to_path_buf(), to.to_path_buf()))?;
        System.link(from, to)
    }

    fn sync_dir(&mut self, path: &Path) -> io::Result<()> {
        self.record(Event::SyncDir(path.to_path_buf()))?;
        System.sync_dir(path)
    }

    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        self.record(Event::Rename(from.to_path_buf(), to.to_path_buf()))?;
        System.rename(from, to)
    }
}

fn fixed_clock() -> String {
    evidence::isoformat(1_792_411_200, 0)
}

fn fetch(
    root: &Path,
    document: &Value,
    remote: &mut FakeRemote,
    disk: &mut dyn Disk,
) -> Result<(), Error> {
    let mut store = Store {
        remote,
        disk,
        now: &fixed_clock,
        temporary: py(&scratch_temporary()),
    };
    evidence::materialize_in(
        &mut store,
        document,
        &py(root),
        None,
        false,
        &evidence::Cache::local(&py(root)),
    )
    .map(|_| ())
}

fn directories(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.is_symlink() {
                found.push(path.clone());
                pending.push(path);
            }
        }
    }
    found
}

fn assert_restored(root: &Path) {
    for (name, mode, data) in MEMBERS {
        let path = root.join(name);
        assert_eq!(std::fs::read(&path).unwrap(), data, "{name}");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            mode,
            "{name}"
        );
    }
}

#[test]
fn fetch_syncs_each_file_before_linking_it_and_each_changed_directory_before_returning() {
    let root = scratch("sync-order");
    let archive = package();
    let document = manifest(&archive);
    let mut remote = FakeRemote::new(&archive);
    let mut disk = Recording::new(None);
    fetch(&root, &document, &mut remote, &mut disk).unwrap();
    assert_restored(&root);
    let events = &disk.events;
    let links: Vec<(usize, &PathBuf, &PathBuf)> = events
        .iter()
        .enumerate()
        .filter_map(|(at, event)| match event {
            Event::Link(from, to) => Some((at, from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(
        links.len(),
        1 + MEMBERS.len(),
        "the archive and every member are linked: {events:?}"
    );
    for (at, from, to) in &links {
        let synced = events[..*at]
            .iter()
            .rposition(|event| *event == Event::Sync((*from).clone()));
        assert!(
            synced.is_some(),
            "{from:?} is linked at {to:?} before it is synced: {events:?}"
        );
        let directory = to.parent().unwrap().to_path_buf();
        assert!(
            events[at + 1..].contains(&Event::SyncDir(directory.clone())),
            "{directory:?} is not synced after {to:?} is linked into it: {events:?}"
        );
    }
    for directory in directories(&root) {
        if directory.starts_with(root.join(".cache/evidence"))
            && directory != root.join(".cache/evidence")
        {
            continue;
        }
        let parent = directory.parent().unwrap().to_path_buf();
        assert!(
            events.contains(&Event::SyncDir(parent.clone())),
            "{parent:?} gained {directory:?} but is never synced: {events:?}"
        );
    }
}

#[test]
fn an_interruption_at_any_disk_effect_leaves_nothing_partial_and_a_retry_completes() {
    let archive = package();
    let document = manifest(&archive);
    let total = {
        let root = scratch("count");
        let mut disk = Recording::new(None);
        fetch(&root, &document, &mut FakeRemote::new(&archive), &mut disk).unwrap();
        disk.events.len()
    };
    for fail_at in 0..total {
        let root = scratch(&format!("interrupt-{fail_at}"));
        let mut remote = FakeRemote::new(&archive);
        let mut disk = Recording::new(Some(fail_at));
        assert!(
            fetch(&root, &document, &mut remote, &mut disk).is_err(),
            "effect {fail_at}"
        );
        for (name, _, data) in MEMBERS {
            let path = root.join(name);
            assert!(
                !path.exists() || std::fs::read(&path).unwrap() == data,
                "effect {fail_at} left a partial {name}"
            );
        }
        let cached = root
            .join(".cache/evidence")
            .join(format!("{}.tar.gz", sha256::hex_digest(&archive)));
        assert!(
            !cached.exists() || std::fs::read(&cached).unwrap() == archive,
            "effect {fail_at}"
        );
        let had_cache = cached.exists();
        let mut retry = FakeRemote::new(&archive);
        let mut retry_disk = Recording::new(None);
        fetch(&root, &document, &mut retry, &mut retry_disk).unwrap();
        assert_restored(&root);
        assert_eq!(
            retry.downloads.get(),
            u32::from(!had_cache),
            "effect {fail_at}"
        );
        for directory in std::iter::once(root.clone()).chain(directories(&root)) {
            if directory.starts_with(root.join(".cache/evidence/")) {
                continue;
            }
            assert!(
                retry_disk
                    .events
                    .contains(&Event::SyncDir(directory.clone())),
                "effect {fail_at}: the retry reports success without syncing {directory:?}: {:?}",
                retry_disk.events
            );
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn a_failed_download_is_neither_cached_nor_restored() {
    let root = scratch("failed-download");
    let archive = package();
    let document = manifest(&archive);
    let mut remote = FakeRemote::new(&archive);
    remote.fail_download = true;
    assert_eq!(
        fetch(&root, &document, &mut remote, &mut System),
        Err(Error::Io("connection reset by peer".to_string()))
    );
    assert!(!root.join(MEMBERS[0].0).exists());
    let cache = root.join(".cache/evidence");
    assert_eq!(
        std::fs::read_dir(&cache).unwrap().count(),
        0,
        "the temporary download is removed"
    );
}

fn receipt(root: &Path, remote: &mut FakeRemote, disk: &mut dyn Disk) -> Result<Value, Error> {
    let manifest_path = root.join("published.json");
    let mut store = Store {
        remote,
        disk,
        now: &fixed_clock,
        temporary: py(&scratch_temporary()),
    };
    evidence::restoration_receipt(
        &mut store,
        &py(&manifest_path),
        &py(&root.join("receipts/receipt.json")),
    )
}

fn write_manifest(root: &Path, document: &Value) {
    let text = pyjson::dumps(
        document,
        &pyjson::Dumps {
            indent: Some(2),
            ..pyjson::Dumps::default()
        },
    );
    std::fs::write(root.join("published.json"), format!("{text}\n")).unwrap();
}

#[test]
fn the_receipt_is_synced_before_it_is_linked_and_spells_the_clock_as_isoformat() {
    let root = scratch("receipt");
    let archive = package();
    let document = manifest(&archive);
    write_manifest(&root, &document);
    let mut disk = Recording::new(None);
    receipt(&root, &mut FakeRemote::new(&archive), &mut disk).unwrap();
    let path = root.join("receipts/receipt.json");
    let link = disk
        .events
        .iter()
        .position(|event| matches!(event, Event::Link(_, to) if *to == path))
        .expect("the receipt is linked into place");
    let Event::Link(temporary, _) = &disk.events[link] else {
        unreachable!()
    };
    assert!(disk.events[..link].contains(&Event::Sync(temporary.clone())));
    assert!(disk.events[link + 1..].contains(&Event::SyncDir(root.join("receipts"))));
    assert!(
        disk.events[link + 1..].contains(&Event::SyncDir(root.clone())),
        "the new receipts directory"
    );
    assert!(!temporary.exists(), "the temporary name is removed");
    let manifest_sha = sha256::hex_digest(&std::fs::read(root.join("published.json")).unwrap());
    let package_sha = sha256::hex_digest(&archive);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!(
            "{{\n  \"schema_version\": 1,\n  \"status\": \"verified\",\n  \"manifest_sha256\": \"{manifest_sha}\",\n  \
             \"at\": \"2026-10-19T12:00:00+00:00\",\n  \"subjects\": [\n    \"r1\"\n  ],\n  \"packages\": [\n    \
             \"{package_sha}\"\n  ],\n  \"method\": \"empty temporary directory; remote identity, archive hash, \
             member bytes and permissions\"\n}}\n"
        )
    );
    assert_eq!(
        evidence::isoformat(1_792_411_200, 120),
        "2026-10-19T12:00:00.000120+00:00"
    );
}

#[test]
fn interrupting_verify_receipt_at_download_unpack_or_receipt_write_leaves_no_receipt() {
    let archive = package();
    let document = manifest(&archive);
    let total = {
        let root = scratch("receipt-count");
        write_manifest(&root, &document);
        let mut disk = Recording::new(None);
        receipt(&root, &mut FakeRemote::new(&archive), &mut disk).unwrap();
        disk.events.len()
    };
    let root = scratch("receipt-download");
    write_manifest(&root, &document);
    let mut remote = FakeRemote::new(&archive);
    remote.fail_download = true;
    assert!(receipt(&root, &mut remote, &mut System).is_err());
    assert!(!root.join("receipts/receipt.json").exists());
    for fail_at in 0..total {
        let root = scratch(&format!("receipt-{fail_at}"));
        write_manifest(&root, &document);
        let mut disk = Recording::new(Some(fail_at));
        let outcome = receipt(&root, &mut FakeRemote::new(&archive), &mut disk);
        let linked = disk
            .events
            .iter()
            .any(|event| matches!(event, Event::Link(..)));
        assert!(outcome.is_err(), "effect {fail_at}");
        assert_eq!(
            root.join("receipts/receipt.json").exists(),
            linked,
            "effect {fail_at}: a receipt exists exactly when its synced bytes were linked: {:?}",
            disk.events
        );
        let mut retry_disk = Recording::new(None);
        receipt(&root, &mut FakeRemote::new(&archive), &mut retry_disk).unwrap();
        assert!(root.join("receipts/receipt.json").exists());
        for directory in [root.join("receipts"), root.clone()] {
            assert!(
                retry_disk
                    .events
                    .contains(&Event::SyncDir(directory.clone())),
                "effect {fail_at}: the retry reports success without syncing {directory:?}: {:?}",
                retry_disk.events
            );
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}

fn collect(root: &Path, disk: &mut dyn Disk) -> Result<Vec<u8>, evidence::collect::Failure> {
    let mut remote = FakeRemote::new(&package());
    let mut store = Store {
        remote: &mut remote,
        disk,
        now: &fixed_clock,
        temporary: py(&scratch_temporary()),
    };
    let run = root.join("bench/runs/r1");
    evidence::collect::collect(&mut store, &py(root), run.as_os_str().as_bytes(), &[])
}

fn temporaries(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for directory in directories(root) {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "tmp") {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn collection_links_a_synced_archive_and_replaces_the_mapping_atomically_at_every_interruption() {
    let root = scratch("collect");
    let run = root.join("bench/runs/r1");
    let record = run.join("attempts/att-001/attempt.json");
    let source = root.join("local-archive/att-001.tar.gz");
    let archive = root.join("artifacts/transcripts/r1/att-001.tar.gz");
    let mapping = run.join("transcripts.json");
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, b"transcript archive").unwrap();
    std::fs::write(
        &record,
        format!(
            r#"{{"transcript_archive": {{"path": "local-archive/att-001.tar.gz", "sha256": "{}"}}}}"#,
            sha256::hex_digest(b"transcript archive")
        ),
    )
    .unwrap();
    let previous = b"[]\n";
    let reset = || {
        let _ = std::fs::remove_file(&archive);
        std::fs::write(&mapping, previous).unwrap();
        std::fs::set_permissions(&mapping, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    reset();
    let mut complete = Recording::new(None);
    assert_eq!(
        collect(&root, &mut complete).unwrap(),
        b"Collected 1 verified transcripts for r1"
    );
    let written = std::fs::read(&mapping).unwrap();
    assert!(
        written.starts_with(
            b"[\n  {\n    \"attempt\": \"bench/runs/r1/attempts/att-001/attempt.json\""
        )
    );
    assert_eq!(
        std::fs::metadata(&mapping).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let position =
        |wanted: &dyn Fn(&Event) -> bool| complete.events.iter().position(wanted).unwrap();
    let archive_link = position(&|event| matches!(event, Event::Link(_, to) if to == &archive));
    let Event::Link(archive_temporary, _) = &complete.events[archive_link] else {
        unreachable!()
    };
    assert!(position(&|event| event == &Event::Sync(archive_temporary.clone())) < archive_link);
    let rename = position(&|event| matches!(event, Event::Rename(_, to) if to == &mapping));
    let Event::Rename(mapping_temporary, _) = &complete.events[rename] else {
        unreachable!()
    };
    assert!(position(&|event| event == &Event::Sync(mapping_temporary.clone())) < rename);
    assert!(
        archive_link < rename,
        "the mapping is written after its archive is in place"
    );
    assert!(complete.events[rename..].contains(&Event::SyncDir(run.clone())));
    for fail_at in 0..complete.events.len() {
        reset();
        let mut interrupted = Recording::new(Some(fail_at));
        assert!(collect(&root, &mut interrupted).is_err(), "{fail_at}");
        let found = std::fs::read(&mapping).unwrap();
        assert!(
            found == previous || found == written,
            "{fail_at}: {found:?}"
        );
        assert!(
            !archive.exists() || std::fs::read(&archive).unwrap() == b"transcript archive",
            "{fail_at}"
        );
        assert_eq!(temporaries(&root), Vec::<PathBuf>::new(), "{fail_at}");
        assert_eq!(
            collect(&root, &mut System).unwrap(),
            b"Collected 1 verified transcripts for r1"
        );
        assert_eq!(std::fs::read(&mapping).unwrap(), written, "{fail_at}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// The host filesystem, rewriting `source` in place when the first file is created: after collection verified the
/// archive and opened it for the copy.
struct ChangesSource {
    source: PathBuf,
    changed: bool,
}

impl Disk for ChangesSource {
    fn create(&mut self, path: &Path) -> io::Result<File> {
        if !self.changed {
            self.changed = true;
            std::fs::write(&self.source, b"changed archive")?;
        }
        System.create(path)
    }

    fn sync(&mut self, file: &File, path: &Path) -> io::Result<()> {
        System.sync(file, path)
    }

    fn link(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        System.link(from, to)
    }

    fn sync_dir(&mut self, path: &Path) -> io::Result<()> {
        System.sync_dir(path)
    }
}

#[test]
fn collection_refuses_an_archive_that_changes_while_it_is_copied() {
    let root = scratch("collect-changed");
    let run = root.join("bench/runs/r1");
    let record = run.join("attempts/att-001/attempt.json");
    let source = root.join("local-archive/att-001.tar.gz");
    let archive = root.join("artifacts/transcripts/r1/att-001.tar.gz");
    let mapping = run.join("transcripts.json");
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, b"transcript archive").unwrap();
    std::fs::write(
        &record,
        format!(
            r#"{{"transcript_archive": {{"path": "local-archive/att-001.tar.gz", "sha256": "{}"}}}}"#,
            sha256::hex_digest(b"transcript archive")
        ),
    )
    .unwrap();
    std::fs::write(&mapping, b"[]\n").unwrap();
    let mut disk = ChangesSource {
        source: source.clone(),
        changed: false,
    };
    assert_eq!(
        collect(&root, &mut disk),
        Err(evidence::collect::Failure::Value(
            [
                &b"Transcript checksum mismatch: "[..],
                record.as_os_str().as_bytes()
            ]
            .concat()
        ))
    );
    assert!(disk.changed);
    assert!(!archive.exists());
    assert_eq!(std::fs::read(&mapping).unwrap(), b"[]\n");
    assert_eq!(temporaries(&root), Vec::<PathBuf>::new());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn shared_cache_isolates_checkout_writes_and_prunes_only_the_archive() {
    let root = scratch("shared");
    let archive = package();
    let document = manifest(&archive);
    let mut remote = FakeRemote::new(&archive);
    let cache = evidence::Cache::at(py(&root.join("cache")));
    let mut store = Store {
        remote: &mut remote,
        disk: &mut System,
        now: &fixed_clock,
        temporary: py(&scratch_temporary()),
    };
    let first = root.join("first");
    let second = root.join("second");
    for checkout in [&first, &second] {
        std::fs::create_dir(checkout).unwrap();
        evidence::materialize_in(&mut store, &document, &py(checkout), None, false, &cache)
            .unwrap();
        assert_restored(checkout);
    }
    let cached = root
        .join("cache")
        .join(format!("{}.tar.gz", sha256::hex_digest(&archive)));
    let edited = first.join(MEMBERS[1].0);
    std::fs::write(&edited, "edited").unwrap();
    assert_restored(&second);
    assert_eq!(std::fs::read(&cached).unwrap(), archive);
    std::fs::remove_file(edited).unwrap();
    evidence::materialize_in(&mut store, &document, &py(&first), None, true, &cache).unwrap();
    assert_restored(&first);
    assert_eq!(remote.downloads.get(), 1);
    let removed = evidence::prune_cache(&cache, &document, None).unwrap();
    assert_eq!(
        removed,
        vec![format!("{}.tar.gz", sha256::hex_digest(&archive))]
    );
    assert!(!root.join("cache").join(&removed[0]).exists());
    assert_restored(&first);
    assert_restored(&second);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_corrupt_shared_archive_fails_offline_and_is_repaired_online() {
    let root = scratch("repair");
    let archive = package();
    let document = manifest(&archive);
    let mut remote = FakeRemote::new(&archive);
    let directory = root.join("cache");
    std::fs::create_dir(&directory).unwrap();
    let cache = evidence::Cache::at(py(&directory));
    let cached = directory.join(format!("{}.tar.gz", sha256::hex_digest(&archive)));
    std::fs::write(&cached, vec![0; archive.len()]).unwrap();
    let mut store = Store {
        remote: &mut remote,
        disk: &mut System,
        now: &fixed_clock,
        temporary: py(&scratch_temporary()),
    };
    assert!(
        evidence::materialize_in(&mut store, &document, &py(&root), None, true, &cache).is_err()
    );
    evidence::materialize_in(&mut store, &document, &py(&root), None, false, &cache).unwrap();
    assert_eq!(remote.downloads.get(), 1);
    assert_eq!(std::fs::read(cached).unwrap(), archive);
    assert_restored(&root);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn explorer_skips_unreferenced_packages_and_prunes_after_selective_restore() {
    let root = scratch("scoped");
    let archive = package();
    let document = manifest(&archive);
    let cache = root.join("cache");
    std::fs::create_dir(&cache).unwrap();
    let run = |doc: &Value, scope: &str| {
        write_manifest(&root, doc);
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_bench-tools"))
            .current_dir(&root)
            .env("BENCH_EVIDENCE_CACHE", &cache)
            .args([
                "evidence",
                "fetch",
                "--manifest",
                "published.json",
                "--scope",
                scope,
                "--offline",
                "--prune-cache",
            ])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    };
    let skipped = pyjson::dumps(&document, &pyjson::Dumps::default())
        .replace(MEMBERS[0].0, "bench/runs/r1/stdout.jsonl")
        .replace(MEMBERS[1].0, "docs/research/r1/upstream/a.json")
        .replace(MEMBERS[2].0, "docs/research/r1/upstream/b.json");
    run(
        &pyjson::loads(&skipped, Duplicates::KeepLast).unwrap(),
        "explorer",
    );
    let download = cache.join(format!("{}.tar.gz", sha256::hex_digest(&archive)));
    std::fs::write(&download, &archive).unwrap();
    let current = root.join("bench/grading/current");
    std::fs::create_dir_all(&current).unwrap();
    std::fs::write(
        current.join("claims.json"),
        format!(
            r#"{{"review":{{"path":"{}","sha256":"{}"}}}}"#,
            MEMBERS[1].0,
            sha256::hex_digest(MEMBERS[1].2)
        ),
    )
    .unwrap();
    run(&document, "explorer");
    assert!(!download.exists());
    assert_eq!(
        std::fs::read(root.join(MEMBERS[1].0)).unwrap(),
        MEMBERS[1].2
    );
    for name in [MEMBERS[0].0, MEMBERS[2].0] {
        assert!(!root.join(name).exists());
    }
    let card = "bench/grading/current/impact-cards/example.json";
    let evidence = format!(
        r#"{{"evidence":[{{"path":"{}","sha256":"{}"}}]}}"#,
        MEMBERS[2].0,
        sha256::hex_digest(MEMBERS[2].2)
    );
    std::fs::create_dir(current.join("impact-cards")).unwrap();
    std::fs::write(root.join(card), &evidence).unwrap();
    std::fs::write(
        current.join("adjudications.json"),
        format!(
            r#"{{"evidence":[{{"path":"{card}","sha256":"{}"}}]}}"#,
            sha256::hex_digest(evidence.as_bytes())
        ),
    )
    .unwrap();
    std::fs::write(&download, &archive).unwrap();
    run(&document, "verify");
    assert_eq!(
        std::fs::read(root.join(MEMBERS[2].0)).unwrap(),
        MEMBERS[2].2
    );
    assert!(!root.join(MEMBERS[0].0).exists());
    std::fs::remove_dir_all(root).unwrap();
}
