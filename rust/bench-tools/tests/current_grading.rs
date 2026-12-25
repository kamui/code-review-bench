//! No `current-grading` operation takes the record lock; the grading and audit writers take it. These cases check
//! that `grade map` and `grade invalidate` wait for `current_grading::record_lock` while another process holds it, and
//! that validating a record again in one process checks the files it names again.

use bench_tools::current_grading::{self, Documents, Failure, Root, validate_documents};
use bench_tools::pyjson::{self, Duplicates, Value};
use bench_tools::sha256::hex_digest;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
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
fn validated_in_time(root: &Arc<Root>, claims: String) -> String {
    let (send, receive) = channel();
    let root = root.clone();
    std::thread::spawn(move || send.send(validate(&root, &claims)));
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
    // A file's hash is kept only once the file has been unchanged for two whole seconds.
    std::thread::sleep(Duration::from_secs(3));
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
    let root = Arc::new(opened(&directory));
    let fifo = pin("fifo", "");
    let malformed = validated_in_time(&root, fifo.clone());
    assert!(malformed.starts_with("current claim: "), "{malformed}");
    let pinned = validated_in_time(&root, claims(&fifo));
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

    let root = opened(&directory);
    let claims = claims(&pin(REVIEW, r#"{"items": [{"text": "a"}]}"#));
    let (send, receive) = channel();
    std::thread::spawn(move || {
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
