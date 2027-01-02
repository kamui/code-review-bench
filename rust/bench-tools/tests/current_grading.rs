//! No `current-grading` operation takes the record lock; the grading and audit writers take it. These cases check
//! that `grade map` and `grade invalidate` wait for `current_grading::record_lock` while another process holds it, and
//! that validating a record again in one process checks the files it names again.

#[allow(
    dead_code,
    reason = "this test uses the fixture builder and none of the corpus helpers"
)]
#[path = "support/grading_fixture.rs"]
mod grading_fixture;

use bench_tools::current_grading::{self, Documents, Failure, Root, validate_documents};
use bench_tools::pyjson::{self, Duplicates, Value};
use bench_tools::pytext::PyPath;
use bench_tools::sha256::hex_digest;
use grading_fixture::{RUN, Variant, build};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError, channel};
use std::time::{Duration, Instant};

fn root(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Longer than `grade map` or `grade invalidate` takes to fail on an empty root without the lock, so a command still
/// running after it is waiting for the lock.
const BLOCKED: Duration = Duration::from_secs(2);
const GRADE_COMMANDS: [&[&str]; 2] = [
    &["map", "--work", "work", "--key", "key.json"],
    &["invalidate"],
];

fn grade(root: &Path, arguments: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_bench-tools"))
        .arg("grade")
        .args(arguments)
        .arg("--root")
        .arg(root)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn grade_commands_wait_while_the_record_lock_is_held() {
    let root = root("grade-lock-held");
    let lock = current_grading::record_lock(root.as_os_str().as_encoded_bytes()).unwrap();
    let mut commands: Vec<Child> = GRADE_COMMANDS
        .iter()
        .map(|arguments| grade(&root, arguments))
        .collect();
    std::thread::sleep(BLOCKED);
    for command in &mut commands {
        assert!(
            command.try_wait().unwrap().is_none(),
            "a grade command ran while the lock was held"
        );
    }
    drop(lock);
    for command in commands {
        let output = command.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

const REVIEW: &str = "bench/runs/run-1/attempts/attempt-1/normalized.json";
const ATTEMPT: &str = "bench/runs/run-1/attempts/attempt-1/attempt.json";
const MANIFEST: &str = "bench/runs/run-1/manifest.json";

fn json(text: &str) -> Value {
    pyjson::loads(text, Duplicates::Refuse).unwrap()
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn pin(name: &str, bytes: &str) -> String {
    let sha256 = hex_digest(bytes.as_bytes());
    format!(r#"{{"path": "{name}", "sha256": "{sha256}"}}"#)
}

fn revision(packet: &str) -> String {
    let (commit, sha256) = ("a".repeat(40), "b".repeat(64));
    format!(
        r#"{{"head": "{commit}", "base_sha": "{commit}", "packet_sha256": "{}", "diff_manifest_sha256": "{sha256}"}}"#,
        packet.repeat(64)
    )
}

fn manifest(packet: &str) -> String {
    let sha256 = "b".repeat(64);
    format!(
        r#"{{"cohort": [{{"target": "t-1", "packet_sha256": "{}", "diff_manifest_sha256": "{sha256}"}}]}}"#,
        packet.repeat(64)
    )
}

fn attempt(target: &str) -> String {
    format!(r#"{{"run_id": "run-1", "attempt_id": "attempt-1", "cell": {{"target": "{target}"}}}}"#)
}

fn claims(evidence: &str) -> String {
    let review = pin(REVIEW, r#"{"items": [{"text": "a"}]}"#);
    let revision = revision("c");
    format!(
        r#"{{"schema_version": 1, "claims": [{{"id": "C-1", "target": "t-1", "revision": {revision},
            "claim": {{"trigger": "t", "mechanism": "m", "consequence": "c", "change_relation": "r",
                "settlement_question": "q"}},
            "evidence": [{{"source": {evidence}, "stance": "supports", "summary": "s"}}],
            "links": [{{"review": {review}, "attempt_id": "attempt-1", "item_id": "item-0", "relation": "related",
                "reason": "r"}}],
            "adjudication": null, "family_id": null}}]}}"#
    )
}

/// A record whose one claim links the only item of `REVIEW`.
fn linked_record(name: &str) -> PathBuf {
    let root = root(name);
    write(&root, REVIEW, r#"{"items": [{"text": "a"}]}"#);
    write(&root, ATTEMPT, &attempt("t-1"));
    write(&root, MANIFEST, &manifest("c"));
    root
}

fn opened(root: &Path) -> Root {
    Root::new(root.as_os_str().as_encoded_bytes()).unwrap()
}

fn validate(root: &Root, claims: &str) -> Result<(), Failure> {
    let revision = revision("c");
    let reference = format!(
        r#"{{"schema_version": 1, "targets": [{{"target": "t-1", "revision": {revision}, "families": [],
            "control": {{"status": "unaudited", "reason": "r", "adjudication": null, "evidence": []}}}}]}}"#
    );
    let documents = Documents {
        kinds: [
            ("reference", reference.as_str()),
            ("adjudication", r#"{"schema_version": 1, "decisions": []}"#),
            ("claim", claims),
            ("credit", r#"{"schema_version": 1, "rulings": []}"#),
            ("candidate", r#"{"schema_version": 1, "candidates": []}"#),
            ("grade", r#"{"schema_version": 1, "batches": []}"#),
        ]
        .map(|(kind, text)| (kind, json(text)))
        .to_vec(),
        remedy_policy: None,
        redacted: Vec::new(),
    };
    let selected = json(&format!(
        r#"{{"tasks": [{{"id": "t-1", "revision": {revision}}}]}}"#
    ));
    validate_documents(root, &documents, &selected, false)
}

fn message(result: Result<(), Failure>) -> String {
    match result {
        Err(Failure::Inconsistent(message)) => String::from_utf8(message).unwrap(),
        Err(Failure::Input(message)) => message,
        other => panic!("{other:?}"),
    }
}

/// What validating `claims` on another thread returned, since a read of a FIFO without a writer never does.
fn validated_in_time(directory: &Path, claims: String) -> String {
    let (send, receive) = channel();
    let directory = directory.to_path_buf();
    std::thread::spawn(move || send.send(validate(&opened(&directory), &claims)));
    message(
        receive
            .recv_timeout(Duration::from_secs(10))
            .expect("validation finished"),
    )
}

#[test]
fn a_claims_attempt_and_manifest_are_checked_in_every_validation() {
    let directory = linked_record("linked-record");
    let root = opened(&directory);
    let claims = claims(&pin(REVIEW, r#"{"items": [{"text": "a"}]}"#));
    validate(&root, &claims).unwrap();
    write(&directory, MANIFEST, &manifest("d"));
    assert_eq!(
        message(validate(&root, &claims)),
        "C-1: source packet or diff changed"
    );
    write(&directory, MANIFEST, &manifest("c"));
    validate(&root, &claims).unwrap();
    write(&directory, ATTEMPT, &attempt("t-2"));
    assert_eq!(
        message(validate(&root, &claims)),
        "claim source belongs to another target"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_pin_leads_where_its_path_leads_now() {
    let directory = root("moved-pin").canonicalize().unwrap();
    write(&directory, "first/file.json", "[1]");
    std::os::unix::fs::symlink("first/file.json", directory.join("link.json")).unwrap();
    let root = opened(&directory);
    let link = json(&pin("link.json", "[1]"));
    let resolved = || root.resolve_pin(&link).unwrap().to_path_buf();
    assert_eq!(resolved(), directory.join("first/file.json"));

    std::fs::rename(directory.join("first"), directory.join("second")).unwrap();
    std::fs::remove_file(directory.join("link.json")).unwrap();
    std::os::unix::fs::symlink("second/file.json", directory.join("link.json")).unwrap();
    write(&directory, "first/file.json", "[2]");
    assert_eq!(resolved(), directory.join("second/file.json"));
    assert!(
        root.resolve_pin(&json(&pin("first/file.json", "[1]")))
            .is_err()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_pinned_fifo_never_holds_up_validation() {
    let directory = linked_record("pinned-fifo");
    nix::unistd::mkfifo(&directory.join("fifo"), nix::sys::stat::Mode::S_IRWXU).unwrap();
    let fifo = pin("fifo", "");
    let malformed = validated_in_time(&directory, fifo.clone());
    assert!(malformed.starts_with("current claim: "), "{malformed}");
    let pinned = validated_in_time(&directory, claims(&fifo));
    assert!(pinned.ends_with("fifo: not a regular file"), "{pinned}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_refused_fifo_leaves_its_waiting_writer_alone() {
    let directory = linked_record("written-fifo");
    let fifo = directory.join("fifo");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let (send, opened_for_writing) = channel();
    let writer = {
        let fifo = fifo.clone();
        std::thread::spawn(move || {
            send.send(()).unwrap();
            let opened = std::fs::File::options().write(true).open(fifo);
            send.send(()).unwrap();
            opened.map(drop)
        })
    };
    opened_for_writing.recv().unwrap();
    std::thread::sleep(Duration::from_millis(200));

    let refused = message(validate(&opened(&directory), &claims(&pin("fifo", ""))));
    assert!(refused.ends_with("fifo: not a regular file"), "{refused}");
    let connected = opened_for_writing.recv_timeout(Duration::from_millis(500));
    assert_eq!(connected, Err(RecvTimeoutError::Timeout));

    drop(std::fs::File::open(&fifo).unwrap());
    writer.join().unwrap().unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_fifo_swapped_in_during_a_read_never_holds_up_validation() {
    let directory = linked_record("swapped-fifo");
    let attempts = directory.join(ATTEMPT).parent().unwrap().to_path_buf();
    std::fs::rename(directory.join(ATTEMPT), attempts.join("filed.json")).unwrap();
    nix::unistd::mkfifo(&attempts.join("fifo"), nix::sys::stat::Mode::S_IRWXU).unwrap();
    let lead_to = {
        let (next, attempt) = (attempts.join("next"), directory.join(ATTEMPT));
        move |name: &str| {
            std::os::unix::fs::symlink(name, &next).unwrap();
            std::fs::rename(&next, &attempt).unwrap();
        }
    };
    lead_to("filed.json");

    let claims = claims(&pin(REVIEW, r#"{"items": [{"text": "a"}]}"#));
    let (send, receive) = channel();
    let validated = directory.clone();
    std::thread::spawn(move || {
        let root = opened(&validated);
        for _ in 0..500 {
            send.send(validate(&root, &claims)).unwrap();
        }
    });
    let mut finished = 0;
    let mut last = Instant::now();
    loop {
        lead_to("fifo");
        lead_to("filed.json");
        match receive.try_recv() {
            Ok(result) => {
                if result.is_err() {
                    let refused = message(result);
                    assert!(refused.ends_with(": not a regular file"), "{refused}");
                }
                finished += 1;
                last = Instant::now();
            }
            Err(TryRecvError::Empty) => assert!(last.elapsed() < Duration::from_secs(10)),
            Err(TryRecvError::Disconnected) => break,
        }
    }
    assert_eq!(finished, 500);
    std::fs::remove_dir_all(directory).unwrap();
}

/// The grading fixture, with the directory of its run.
fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let root = root(name).canonicalize().unwrap();
    for (path, bytes) in build(Variant::Pending).files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let run = root.join("bench/runs").join(RUN);
    (root, run)
}

fn lead_to(link: &Path, target: &str) {
    let next = link.with_extension("next");
    std::os::unix::fs::symlink(target, &next).unwrap();
    std::fs::rename(next, link).unwrap();
}

#[test]
fn an_inventory_reads_a_manifest_where_its_link_leads() {
    let (directory, run) = fixture("linked-manifest");
    let manifest = run.join("manifest.json");
    std::fs::rename(&manifest, run.join("saved.json")).unwrap();
    let inventory = || current_grading::inventory(&opened(&directory)).map(drop);
    lead_to(&manifest, "attempts/../saved.json");
    inventory().unwrap();
    lead_to(&manifest, "missing/../saved.json");
    let refused = message(inventory());
    assert!(
        refused.starts_with("cannot read ") && refused.contains("manifest.json"),
        "{refused}"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn an_inventory_pins_an_attempt_by_the_hash_of_the_file_it_names() {
    let (directory, run) = fixture("swapped-attempt");
    let attempts = std::fs::read_dir(run.join("attempts")).unwrap();
    let attempt = attempts.map(|entry| entry.unwrap().path()).min().unwrap();
    let link = attempt.join("attempt.json");
    let record = std::fs::read_to_string(&link).unwrap();
    std::fs::write(attempt.join("one.json"), &record).unwrap();
    std::fs::write(attempt.join("two.json"), record + "\n").unwrap();
    lead_to(&link, "one.json");

    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !finished.load(Ordering::Relaxed) {
                lead_to(&link, "one.json");
                lead_to(&link, "two.json");
            }
        });
        let root = opened(&directory);
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for _ in 0..200 {
                let selected = current_grading::inventory(&root).unwrap();
                current_grading::verify_pins(&root, &selected).unwrap();
            }
        }));
        finished.store(true, Ordering::Relaxed);
        checked.unwrap();
    });
    std::fs::remove_dir_all(directory).unwrap();
}

struct SetOnDrop<'a>(&'a AtomicBool);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// What pinning `name` returned each time, while another thread, which has called `swap` once by then, keeps calling
/// it.
fn pins_during(
    directory: &Path,
    name: &str,
    swap: impl Fn() + Sync,
) -> Vec<Result<String, Failure>> {
    let path = PyPath::new(directory.join(name).as_os_str().as_encoded_bytes());
    let root = opened(directory);
    results_during(swap, || root.pin_file(&path).map(|pin| pin.py_str()))
}

/// What `read` returned each time, while another thread, which has called `swap` once by then, keeps calling it.
fn results_during<T>(swap: impl Fn() + Sync, read: impl Fn() -> T) -> Vec<T> {
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stop = SetOnDrop(&finished);
        let (send, swapped) = channel();
        let (swap, finished) = (&swap, &finished);
        // The thread owns `send`, so a panic in the first swap ends the wait for it.
        scope.spawn(move || {
            swap();
            send.send(()).unwrap();
            while !finished.load(Ordering::Relaxed) {
                swap();
            }
        });
        swapped.recv().unwrap();
        (0..2_000).map(|_| read()).collect()
    })
}

#[test]
fn a_pin_never_names_a_file_that_became_a_link_by_the_hash_of_its_target() {
    let directory = root("file-or-link").canonicalize().unwrap();
    for name in ["one", "two"] {
        write(&directory, name, name);
    }
    let [one, file, link, path] = ["one", "file", "link", "path"].map(|name| directory.join(name));
    std::fs::hard_link(&one, &path).unwrap();
    let expected = [pin("path", "one"), pin("two", "two")].map(|pin| json(&pin).py_str());
    let pins = pins_during(&directory, "path", || {
        std::os::unix::fs::symlink("two", &link).unwrap();
        std::fs::rename(&link, &path).unwrap();
        std::fs::hard_link(&one, &file).unwrap();
        std::fs::rename(&file, &path).unwrap();
    });
    assert!(pins.iter().any(Result::is_ok));
    for pin in pins {
        match pin {
            Ok(pin) => assert!(expected.contains(&pin), "{pin}"),
            refused => {
                let refused = message(refused.map(drop));
                let documented = "the path led to another file each of the 16 times it was read";
                assert!(refused.ends_with(documented), "{refused}");
            }
        }
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_pin_never_names_a_file_by_the_hash_of_one_its_directory_came_to_lead_to() {
    let directory = root("directory-or-link").canonicalize().unwrap();
    write(&directory, "record/file", "one");
    write(&directory, "other/file", "two");
    let [record, aside] = ["record", "aside"].map(|name| directory.join(name));
    let expected = [pin("record/file", "one"), pin("other/file", "two")];
    let expected = expected.map(|pin| json(&pin).py_str());
    let pins = pins_during(&directory, "record/file", || {
        std::fs::rename(&record, &aside).unwrap();
        std::os::unix::fs::symlink("other", &record).unwrap();
        std::fs::remove_file(&record).unwrap();
        std::fs::rename(&aside, &record).unwrap();
    });
    assert!(pins.iter().any(Result::is_ok));
    for pin in pins.into_iter().flatten() {
        assert!(expected.contains(&pin), "{pin}");
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_pin_never_has_the_hash_of_a_file_in_a_directory_that_moved_away() {
    let directory = root("moved-directory").canonicalize().unwrap();
    // The depth gives the writer time to move `record` while a reader is on its way below it.
    let below = format!("{}file", "d/".repeat(100));
    let name = format!("record/{below}");
    write(&directory, &name, "one");
    write(&directory, &format!("other/{below}"), "two");
    let [record, other, aside, moved, one] =
        ["record", "other", "aside", "moved", "one"].map(|name| directory.join(name));
    let expected = ["one", "two"].map(|text| json(&pin(&name, text)).py_str());
    let pins = pins_during(&directory, &name, || {
        std::fs::write(&moved, "moved").unwrap();
        std::fs::write(&one, "one").unwrap();
        std::fs::rename(&record, &aside).unwrap();
        std::fs::rename(&other, &record).unwrap();
        std::fs::rename(&moved, aside.join(&below)).unwrap();
        std::thread::sleep(Duration::from_micros(50));
        std::fs::rename(&one, aside.join(&below)).unwrap();
        std::fs::rename(&record, &other).unwrap();
        std::fs::rename(&aside, &record).unwrap();
    });
    assert!(pins.iter().any(Result::is_ok));
    for pin in pins.into_iter().flatten() {
        assert!(expected.contains(&pin), "{pin}");
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_record_is_pinned_and_checked_while_its_link_moves_on_and_the_old_directory_goes() {
    let directory = root("moving-link").canonicalize().unwrap();
    let link = directory.join("link");
    let path = PyPath::new(link.join("file").as_os_str().as_encoded_bytes());
    let saved = json(&pin("link/file", "one"));
    let version = std::sync::atomic::AtomicUsize::new(0);
    let move_on = || {
        let old = version.fetch_add(1, Ordering::Relaxed);
        let next = (old + 1).to_string();
        write(&directory, &format!("{next}/file"), "one");
        lead_to(&link, &next);
        let _ = std::fs::remove_dir_all(directory.join(old.to_string()));
    };
    let root = opened(&directory);
    for read in results_during(move_on, || {
        root.resolve_pin(&saved)?;
        root.pin_file(&path)
    }) {
        let pinned = read.unwrap().py_str();
        assert!(pinned.contains(&hex_digest(b"one")), "{pinned}");
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_file_is_pinned_below_directories_that_cannot_be_listed() {
    let directory = root("search-only").canonicalize().unwrap();
    write(&directory, "record/file", "one");
    let set_mode = |mode| {
        for path in [directory.join("record"), directory.clone()] {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    let path = PyPath::new(directory.join("record/file").as_os_str().as_encoded_bytes());
    set_mode(0o111);
    let pinned = opened(&directory).pin_file(&path);
    set_mode(0o755);
    assert_eq!(
        pinned.unwrap().py_str(),
        json(&pin("record/file", "one")).py_str()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

/// macOS finds a file by its name in any letter case, and below the volume its directory is on.
#[cfg(target_os = "macos")]
#[test]
fn a_path_the_system_spells_differently_is_pinned() {
    let directory = root("other-spelling").canonicalize().unwrap();
    write(&directory, "record/file", "one");
    let on_volume = Path::new("/System/Volumes/Data").join(directory.strip_prefix("/").unwrap());
    for (root, name) in [(&directory, "Record/FILE"), (&on_volume, "record/file")] {
        let path = PyPath::new(root.join(name).as_os_str().as_encoded_bytes());
        let pinned = opened(root).pin_file(&path).unwrap();
        assert_eq!(pinned.py_str(), json(&pin(name, "one")).py_str());
    }
    std::fs::remove_dir_all(directory).unwrap();
}
