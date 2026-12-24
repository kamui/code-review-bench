//! `bench-tools evidence check-runs` and `publish-run` on a small repository with one filed run, through a fake
//! release. No network is used.

use bench_tools::evidence::publish_run::{Options, publish_run};
use bench_tools::evidence::runs::check;
use bench_tools::evidence::{Error, Remote, Store, System, Upload, isoformat};
use bench_tools::pyjson::{self, Duplicates, Value};
use bench_tools::pytext::PyPath;
use bench_tools::redaction::Rules;
use bench_tools::sha256;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUN: &str = "2026-12-24-skill-run";
const EXCEPTIONS: &str = "bench/evidence/unpublished.json";
const MANIFEST: &str = "bench/evidence/manifests/2026-12-24-skill-run-v1.json";
const RECEIPT: &str = "bench/evidence/receipts/2026-12-24-skill-run-v1-restoration.json";

fn write(root: &Path, name: &str, data: impl AsRef<[u8]>) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn hash(data: &[u8]) -> String {
    sha256::hex(&sha256::digest(data))
}

fn attempt_path(id: &str) -> String {
    format!("bench/runs/{RUN}/attempts/{id}")
}

fn archive_path(id: &str) -> String {
    format!("artifacts/transcripts/{RUN}/{id}.tar.gz")
}

/// File an attempt of `target` as `file-attempt` does: the tracked record, and the archive and log Git refuses.
fn file_attempt(root: &Path, id: &str, target: &str, disposition: &str, notes: &str) {
    let archive = format!("transcripts of {id}").into_bytes();
    write(root, &archive_path(id), &archive);
    let folder = attempt_path(id);
    write(
        root,
        &format!("{folder}/attempt.json"),
        format!(
            r#"{{"cell": {{"target": "{target}", "arm": "skill-arm", "replicate": 1}}, "disposition": "{disposition}",
              "transcript_archive": {{"path": "{}", "sha256": "{}", "restoration_check": "passed"}}, "notes": [{notes}]}}"#,
            archive_path(id),
            hash(&archive)
        ),
    );
    write(
        root,
        &format!("{folder}/skill-attempt.json"),
        format!(r#"{{"root_session_id": "session-{id}"}}"#),
    );
    write(
        root,
        &format!("{folder}/stdout.jsonl"),
        format!("{{\"session_id\": \"session-{id}\"}}\n"),
    );
}

/// A repository whose one run plans a review of `t-one` and of `t-two`, with no attempt filed.
fn repository(label: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("bench-tools-runs-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("tmp")).unwrap();
    let root = fs::canonicalize(root).unwrap();
    write(&root, "values.json", r#"{"schema_version": 1}"#);
    write(
        &root,
        "bench/arms/skill-arm.json",
        r#"{"id": "skill-arm", "kind": "claude-skill"}"#,
    );
    write(
        &root,
        &format!("bench/runs/{RUN}/manifest.json"),
        r#"{"planned_cells": [{"target": "t-one", "arm": "skill-arm", "replicate": 1},
                              {"target": "t-two", "arm": "skill-arm", "replicate": 1}]}"#,
    );
    fs::create_dir_all(root.join("bench/evidence/manifests")).unwrap();
    except(&root, "");
    root
}

/// The same with both reviews filed and nothing published, as #640 was merged.
fn filed(label: &str) -> PathBuf {
    let root = repository(label);
    file_attempt(&root, "att-001", "t-one", "valid completed", "");
    file_attempt(&root, "att-002", "t-two", "valid completed", "");
    root
}

fn except(root: &Path, runs: &str) {
    write(
        root,
        EXCEPTIONS,
        format!(r#"{{"schema_version": 1, "unpublished": [], "runs": [{runs}]}}"#),
    );
}

fn listed(run: &str, records: usize) -> String {
    format!(r#"{{"run": "{run}", "records": {records}, "reason": "Its issue rules it out."}}"#)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fault {
    #[default]
    None,
    /// The release is created, then the command fails, as a lost response does.
    LostRelease,
    RejectedRelease,
    RejectedUpload,
    /// The asset cannot be read back.
    Download,
}

#[derive(Default)]
struct Forge {
    tags: Vec<String>,
    assets: Vec<(u64, String, String, Vec<u8>)>,
    creations: u32,
    uploads: u32,
    fault: Fault,
}

fn failed() -> Upload {
    Upload::Failed(Error::Io("gh failed".to_string()))
}

impl Remote for Forge {
    fn release(&mut self, _repository: &str, tag: &str) -> Result<Value, Error> {
        assert!(
            self.tags.iter().any(|known| known == tag),
            "no release {tag}"
        );
        let assets: Vec<String> = self
            .assets
            .iter()
            .filter(|(_, of, ..)| of == tag)
            .map(|(id, _, name, data)| {
                format!(
                    r#"{{"id": {id}, "name": "{name}", "size": {}}}"#,
                    data.len()
                )
            })
            .collect();
        Ok(pyjson::loads(
            &format!(
                r#"{{"id": 7, "draft": false, "assets": [{}]}}"#,
                assets.join(", ")
            ),
            Duplicates::KeepLast,
        )
        .unwrap())
    }

    fn download(
        &mut self,
        _repository: &str,
        asset_id: &str,
        destination: &mut dyn Write,
        _limit: u64,
    ) -> Result<(), Error> {
        if self.fault == Fault::Download {
            return Err(Error::Io("connection reset".to_string()));
        }
        let (.., data) = self
            .assets
            .iter()
            .find(|(id, ..)| id.to_string() == asset_id)
            .unwrap();
        destination.write_all(data).unwrap();
        Ok(())
    }

    fn upload(&mut self, _repository: &str, tag: &str, archive: &PyPath) -> Result<Upload, Error> {
        self.uploads += 1;
        if self.fault == Fault::RejectedUpload {
            return Ok(failed());
        }
        let path = archive.to_path_buf();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let id = 101 + self.assets.len() as u64;
        self.assets
            .push((id, tag.to_string(), name, fs::read(&path).unwrap()));
        Ok(Upload::Done)
    }

    fn has_release(&mut self, _repository: &str, tag: &str) -> Result<bool, Error> {
        Ok(self.tags.iter().any(|known| known == tag))
    }

    fn create_release(&mut self, _repository: &str, tag: &str) -> Result<Upload, Error> {
        self.creations += 1;
        if self.fault != Fault::RejectedRelease {
            self.tags.push(tag.to_string());
        }
        Ok(match self.fault {
            Fault::RejectedRelease | Fault::LostRelease => failed(),
            _ => Upload::Done,
        })
    }
}

fn publish_with(root: &Path, forge: &mut Forge, dry_run: bool) -> Result<String, String> {
    publish_as(root, forge, dry_run, None)
}

fn publish_as(
    root: &Path,
    forge: &mut Forge,
    dry_run: bool,
    name: Option<&str>,
) -> Result<String, String> {
    let mut disk = System;
    let mut store = Store {
        remote: forge,
        disk: &mut disk,
        now: &|| isoformat(1_798_113_600, 0),
        temporary: PyPath::new(root.join("tmp").as_os_str().as_bytes()),
    };
    let options = Options {
        runs: vec![PathBuf::from("bench/runs").join(RUN)],
        name: name.map(ToString::to_string),
        cache_root: PathBuf::from("cache"),
        part_bytes: "1073741824".to_string(),
        dry_run,
    };
    let rules = Rules::from_path(&root.join("values.json")).unwrap();
    publish_run(&mut store, root, &options, &rules).map_err(|error| error.message().to_string())
}

fn publish(root: &Path, forge: &mut Forge) -> Result<String, String> {
    publish_with(root, forge, false)
}

fn refusal(root: &Path) -> String {
    let mut forge = Forge::default();
    let refused = publish(root, &mut forge).unwrap_err();
    assert_eq!((forge.creations, forge.uploads), (0, 0), "{refused}");
    assert!(!root.join(MANIFEST).exists());
    refused
}

fn problems(root: &Path) -> Vec<String> {
    check(root).unwrap().problems
}

fn unpublished(records: usize, of: usize) -> String {
    format!(
        "unpublished: {RUN}: no published manifest holds the transcript archive or raw log of {records} of its {of} records; run bench/tools/bench-tools evidence publish-run --run bench/runs/{RUN}, or list the run in {EXCEPTIONS} with a reason"
    )
}

fn members(root: &Path, manifest: &str) -> Vec<String> {
    let document = pyjson::loads(
        &fs::read_to_string(root.join(manifest)).unwrap(),
        Duplicates::KeepLast,
    )
    .unwrap();
    let mut paths: Vec<String> = bench_tools::evidence::validate(&document, true)
        .unwrap()
        .packages
        .into_iter()
        .flat_map(|package| package.members)
        .map(|member| member.path)
        .collect();
    paths.sort();
    paths
}

/// What a clean checkout lacks: every file Git refuses.
fn drop_untracked(root: &Path) {
    fs::remove_dir_all(root.join("artifacts")).unwrap();
    for id in ["att-001", "att-002"] {
        fs::remove_file(root.join(attempt_path(id)).join("stdout.jsonl")).unwrap();
    }
}

#[test]
fn a_finished_run_with_nothing_published_fails_on_a_clean_checkout_until_it_is_published() {
    let root = filed("publish");
    assert_eq!(problems(&root), [unpublished(2, 2)]);
    let mut forge = Forge::default();
    let line = publish(&root, &mut forge).unwrap();
    assert!(
        line.contains("2 transcript archives, 2 raw logs and 0 cache archives")
            && line.ends_with(&format!(
                "commit {MANIFEST} {RECEIPT} bench/runs/{RUN}/transcripts.json"
            )),
        "{line}"
    );
    assert_eq!(forge.tags, [format!("evidence-{RUN}-v1")]);
    let mut expected = Vec::new();
    for id in ["att-001", "att-002"] {
        expected.push(archive_path(id));
        expected.push(format!("{}/stdout.jsonl", attempt_path(id)));
    }
    expected.sort();
    assert_eq!(members(&root, MANIFEST), expected);
    assert!(root.join(RECEIPT).is_file());
    assert!(
        !root
            .join(".cache/evidence/publish")
            .join(format!("{RUN}-v1"))
            .exists()
    );
    drop_untracked(&root);
    assert_eq!(problems(&root), Vec::<String>::new());
    assert_eq!(
        publish(&root, &mut forge).unwrap(),
        "publish-run: nothing left to publish"
    );
    assert_eq!((forge.creations, forge.uploads), (1, 1));
}

#[test]
fn published_transcripts_do_not_excuse_unpublished_logs() {
    let root = filed("logs");
    publish(&root, &mut Forge::default()).unwrap();
    let manifest = fs::read_to_string(root.join(MANIFEST)).unwrap();
    write(
        &root,
        MANIFEST,
        manifest.replace("att-002/stdout.jsonl", "att-002/other.txt"),
    );
    assert_eq!(problems(&root), [unpublished(1, 2)]);
}

#[test]
fn a_run_is_required_when_every_cell_is_reviewed_or_its_transcripts_are_collected() {
    let root = repository("finished");
    assert_eq!(problems(&root), Vec::<String>::new(), "frozen");
    file_attempt(&root, "att-001", "t-one", "valid completed", "");
    file_attempt(&root, "att-002", "t-two", "stopped: usage limit", "");
    let report = check(&root).unwrap();
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        report.summary,
        format!(
            "open, not required yet: {RUN} (1/2 cells)\nruns: 0 finished, 0 with unpublished evidence, 0 listed in {EXCEPTIONS}"
        )
    );
    assert!(refusal(&root).contains("is not finished: 1 of 2 planned cells"));
    write(&root, &format!("bench/runs/{RUN}/transcripts.json"), "[]");
    assert_eq!(problems(&root), [unpublished(2, 2)]);
    publish(&root, &mut Forge::default()).unwrap();
    assert_eq!(problems(&root), Vec::<String>::new());
}

#[test]
fn a_record_filed_after_publication_is_published_alone_under_the_next_version() {
    let root = filed("rerun");
    let mut forge = Forge::default();
    publish(&root, &mut forge).unwrap();
    file_attempt(&root, "att-003", "t-one", "valid completed", "");
    assert_eq!(problems(&root), [unpublished(1, 3)]);
    publish(&root, &mut forge).unwrap();
    assert_eq!(problems(&root), Vec::<String>::new());
    assert_eq!(
        members(&root, &MANIFEST.replace("-v1", "-v2")),
        [
            archive_path("att-003"),
            format!("{}/stdout.jsonl", attempt_path("att-003"))
        ]
    );
}

#[test]
fn an_exception_must_match_the_run_it_lists() {
    let root = filed("exceptions");
    let stale = |runs: &str| {
        except(&root, runs);
        problems(&root)
    };
    assert_eq!(stale(&listed(RUN, 2)), Vec::<String>::new());
    assert!(refusal(&root).contains("is listed as unpublished"));
    assert_eq!(
        stale(&listed(RUN, 1)),
        [format!(
            "stale exception: {RUN} is listed for 1 records and 2 of its 2 lack published evidence; publish the rest or correct {EXCEPTIONS}"
        )]
    );
    assert_eq!(
        stale(&[listed(RUN, 2), listed("gone", 1)].join(", ")),
        [format!(
            "stale exception: gone is not a finished run; remove it from {EXCEPTIONS}"
        )]
    );
    except(&root, &[listed(RUN, 2), listed(RUN, 2)].join(", "));
    assert!(
        check(&root)
            .unwrap_err()
            .message()
            .contains("duplicate entry")
    );
    except(&root, r#"{"run": "x", "records": 1}"#);
    assert!(check(&root).is_err(), "a reason is required");
    except(&root, "");
    publish(&root, &mut Forge::default()).unwrap();
    assert_eq!(
        stale(&listed(RUN, 2)),
        [format!(
            "stale exception: {RUN} is now published; remove it from {EXCEPTIONS}"
        )]
    );
}

#[test]
fn a_dry_run_checks_everything_and_writes_nothing() {
    let root = filed("dry");
    let mut forge = Forge::default();
    let line = publish_with(&root, &mut forge, true).unwrap();
    assert!(
        line.contains("dry run, nothing uploaded or written"),
        "{line}"
    );
    assert_eq!((forge.creations, forge.uploads), (0, 0));
    for path in [
        MANIFEST,
        ".cache",
        &format!("bench/runs/{RUN}/transcripts.json"),
    ] {
        assert!(!root.join(path).exists(), "{path}");
    }
    let log = format!("{}/stdout.jsonl", attempt_path("att-001"));
    write(
        &root,
        &log,
        format!(
            "{{\"session_id\": \"session-att-001\", \"organizationUuid\": \"{}\"}}\n",
            "11111111-2222-3333-4444-555555555555"
        ),
    );
    let refused = publish_with(&root, &mut forge, true).unwrap_err();
    assert!(
        refused.contains("account identifiers") && refused.contains(&log),
        "{refused}"
    );
    assert_eq!(refusal(&root), refused);
}

#[test]
fn missing_and_changed_files_are_refused() {
    let root = filed("missing");
    let log = format!("{}/stdout.jsonl", attempt_path("att-002"));
    fs::remove_file(root.join(&log)).unwrap();
    assert_eq!(
        refusal(&root),
        format!("1 evidence files are missing, the first of them:\n  {log}")
    );
    write(&root, &log, "{\"session_id\": \"session-att-001\"}\n");
    assert!(refusal(&root).contains("does not name the session of its record"));
    let root = filed("changed");
    publish_with(&root, &mut Forge::default(), true).unwrap();
    write(&root, &archive_path("att-001"), "other bytes");
    assert!(
        publish_with(&root, &mut Forge::default(), true)
            .unwrap_err()
            .contains("is not the file its record pins")
    );
    assert!(refusal(&root).contains("checksum mismatch"));
}

#[test]
fn a_stopped_client_may_have_printed_no_session() {
    let root = filed("silent");
    file_attempt(&root, "att-003", "t-one", "stopped: launch failure", "");
    let log = format!("{}/stdout.jsonl", attempt_path("att-003"));
    write(&root, &log, "{\"session_id\": \"session-att-001\"}\n");
    assert!(refusal(&root).contains("does not name the session of its record"));
    write(&root, &log, "");
    publish(&root, &mut Forge::default()).unwrap();
    assert_eq!(problems(&root), Vec::<String>::new());
}

#[test]
fn a_dry_run_finds_an_archive_filed_outside_the_checkout_as_the_collector_does() {
    let root = filed("outside");
    let outside = root.join("elsewhere/att-001.tar.gz");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::rename(root.join(archive_path("att-001")), &outside).unwrap();
    let record = format!("{}/attempt.json", attempt_path("att-001"));
    let text = fs::read_to_string(root.join(&record)).unwrap();
    write(
        &root,
        &record,
        text.replace(&archive_path("att-001"), outside.to_str().unwrap()),
    );
    let mut forge = Forge::default();
    publish_with(&root, &mut forge, true).unwrap();
    publish(&root, &mut forge).unwrap();
    assert!(members(&root, MANIFEST).contains(&archive_path("att-001")));
    fs::remove_file(root.join(MANIFEST)).unwrap();
    fs::remove_file(root.join(archive_path("att-001"))).unwrap();
    fs::remove_file(&outside).unwrap();
    assert!(
        publish_with(&root, &mut forge, true)
            .unwrap_err()
            .contains("1 evidence files are missing")
    );
}

#[test]
fn a_scored_run_is_required_though_it_stopped_early() {
    let root = repository("scored");
    file_attempt(&root, "att-001", "t-one", "valid completed", "");
    assert_eq!(problems(&root), Vec::<String>::new());
    write(
        &root,
        "bench/scoreboard.current.json",
        format!(r#"{{"sources": [{{"run": "runs/{RUN}"}}]}}"#),
    );
    assert_eq!(problems(&root), [unpublished(1, 1)]);
}

#[test]
fn a_built_in_review_needs_its_log_when_one_was_filed() {
    let root = filed("builtin");
    write(
        &root,
        "bench/arms/skill-arm.json",
        r#"{"id": "skill-arm", "kind": "claude-builtin"}"#,
    );
    write(
        &root,
        &format!("{}/stderr.txt", attempt_path("att-001")),
        "",
    );
    let folder = attempt_path("att-001");
    fs::remove_file(root.join(&folder).join("skill-attempt.json")).unwrap();
    write(
        &root,
        &format!("{folder}/dispatch.txt"),
        "model=m effort=high session=another\n",
    );
    assert!(refusal(&root).contains("does not name the session of its record"));
    write(
        &root,
        &format!("{folder}/dispatch.txt"),
        "model=m effort=high session=session-att-001\n",
    );
    let line = publish_with(&root, &mut Forge::default(), true).unwrap();
    assert!(
        line.contains("2 transcript archives, 1 raw logs"),
        "att-002 predates the filing of built-in logs: {line}"
    );
}

#[test]
fn a_lost_archive_needs_an_exception() {
    let root = filed("lost");
    fs::remove_file(root.join(archive_path("att-002"))).unwrap();
    let sha = "9".repeat(64);
    let entries: Vec<String> = ["att-001", "att-002"]
        .iter()
        .map(|id| {
            let (sha, status) = if *id == "att-001" {
                (hash(b"transcripts of att-001"), "verified")
            } else {
                (sha.clone(), "missing")
            };
            format!(
                r#"{{"attempt": "{}/attempt.json", "path": "{}", "sha256": "{sha}", "status": "{status}"}}"#,
                attempt_path(id),
                archive_path(id)
            )
        })
        .collect();
    write(
        &root,
        &format!("bench/runs/{RUN}/transcripts.json"),
        format!("[{}]", entries.join(", ")),
    );
    let line = publish(&root, &mut Forge::default()).unwrap();
    assert!(
        line.ends_with(&format!(
            "no copy holds 1 transcript archives of {RUN}; list the run in {EXCEPTIONS} with that reason"
        )),
        "{line}"
    );
    except(&root, &listed(RUN, 1));
    assert_eq!(problems(&root), Vec::<String>::new());
}

#[test]
fn a_release_name_is_a_plain_file_name() {
    let root = filed("name");
    for name in ["team/run", "../run", "a..b", "", ".run"] {
        let refused = publish_as(&root, &mut Forge::default(), true, Some(name)).unwrap_err();
        assert!(refused.contains("not a plain release name"), "{refused}");
    }
}

#[test]
fn an_interrupted_publication_resumes_under_the_same_release() {
    for fault in [
        Fault::RejectedRelease,
        Fault::RejectedUpload,
        Fault::Download,
    ] {
        let root = filed(&format!("{fault:?}").to_lowercase());
        let mut forge = Forge {
            fault,
            ..Forge::default()
        };
        publish(&root, &mut forge).unwrap_err();
        assert!(!root.join(MANIFEST).exists(), "{fault:?}");
        forge.fault = Fault::None;
        publish(&root, &mut forge).unwrap();
        assert_eq!(forge.tags, [format!("evidence-{RUN}-v1")], "{fault:?}");
        assert_eq!(forge.assets.len(), 1, "{fault:?}");
        assert_eq!(problems(&root), Vec::<String>::new(), "{fault:?}");
    }
    let root = filed("lost-release");
    let mut forge = Forge {
        fault: Fault::LostRelease,
        ..Forge::default()
    };
    publish(&root, &mut forge).unwrap();
    assert_eq!(forge.creations, 1);
    fs::remove_file(root.join(RECEIPT)).unwrap();
    assert_eq!(
        publish(&root, &mut forge).unwrap(),
        format!(
            "publish-run: verified\ncommit {MANIFEST} {RECEIPT} bench/runs/{RUN}/transcripts.json"
        )
    );
    assert!(root.join(RECEIPT).is_file());
}

#[test]
fn a_rebuilt_cache_the_run_used_is_published_unless_a_manifest_holds_it() {
    let root = repository("cache");
    let cache = b"rebuilt cache";
    let sha = hash(cache);
    let replacements = format!(
        r#"{{"targets": [{{"target": "t-one", "sha256": "{sha}"}}, {{"target": "t-unused", "sha256": "{}"}}]}}"#,
        "9".repeat(64)
    );
    let file = "docs/research/rebuild/cache-replacements.v1.json";
    write(&root, file, &replacements);
    let note = format!(
        r#""dependency cache rebuilt: replacement manifest {file} sha256 {}""#,
        hash(replacements.as_bytes())
    );
    file_attempt(&root, "att-001", "t-one", "valid completed", &note);
    file_attempt(&root, "att-002", "t-two", "valid completed", "");
    assert!(refusal(&root).contains(&format!("cache archive {sha} of t-one")));
    let stored = format!("cache/archives/t-one.{sha}.tar.gz");
    write(&root, &stored, cache);
    let mut forge = Forge::default();
    let line = publish(&root, &mut forge).unwrap();
    assert!(line.contains("2 raw logs and 1 cache archives"), "{line}");
    assert!(members(&root, MANIFEST).contains(&format!(
        "artifacts/reproducibility/archives/t-one.{sha}.tar.gz"
    )));
}

#[test]
fn a_cache_must_pass_the_redaction_check() {
    let root = repository("dirty-cache");
    let cache = format!(
        "{{\"organizationUuid\": \"{}\"}}",
        "11111111-2222-3333-4444-555555555555"
    );
    let sha = hash(cache.as_bytes());
    write(
        &root,
        "bench/targets/t-one/target.json",
        format!(
            r#"{{"provisioning": {{"dependency_identity": [{{"name": "cache archive (npm)", "sha256": "{sha}"}}]}}}}"#
        ),
    );
    write(&root, &format!("cache/archives/t-one.{sha}.tar.gz"), cache);
    file_attempt(&root, "att-001", "t-one", "valid completed", "");
    file_attempt(&root, "att-002", "t-two", "valid completed", "");
    assert!(refusal(&root).contains("account identifiers"));
    let excused = format!(
        r#"{{"schema_version": 1, "unpublished": [{{"file": "bench/targets/t-one/target.json", "sha256": "{sha}", "reason": "Not cleared."}}]}}"#
    );
    write(&root, EXCEPTIONS, excused);
    publish(&root, &mut Forge::default()).unwrap();
}

#[test]
fn the_commands_report_through_their_exit_code() {
    let root = filed("cli");
    let run = |arguments: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_bench-tools"))
            .arg("evidence")
            .args(arguments)
            .arg("--root")
            .arg(&root)
            .env("BENCH_REDACTION_VALUES", root.join("values.json"))
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    let (code, out) = run(&["check-runs"]);
    assert_eq!(code, Some(1));
    assert!(out.starts_with(&unpublished(2, 2)), "{out}");
    let directory = format!("bench/runs/{RUN}");
    let publish = ["publish-run", "--dry-run", "--run", &directory];
    let (code, out) = run(&publish);
    assert_eq!(code, Some(0), "{out}");
    fs::remove_file(root.join("values.json")).unwrap();
    let (code, out) = run(&publish);
    assert_eq!(code, Some(1));
    assert!(out.contains("redaction values file is missing"), "{out}");
    except(&root, &listed(RUN, 2));
    assert_eq!(run(&["check-runs"]).0, Some(0));
}
