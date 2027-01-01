#![forbid(unsafe_code)]

//! Deterministic benchmark tools, one module per tool, behind the `bench-tools` binary.

#[cfg(test)]
extern crate self as bench_tools;

pub mod archive;
pub mod attempt_audit;
pub mod build_packet;
pub mod calibration;
pub mod child;
pub mod claim_grading;
pub mod claims;
pub mod clean_context;
pub mod current_grading;
pub mod delegation;
pub mod derive_packet;
pub mod diff_identity;
pub mod evaluator_audit;
pub mod evidence;
pub mod evidence_inventory;
pub mod execution_policy;
pub mod export_explorer;
pub mod file_attempt;
pub mod forge_capture;
pub mod freeze_commits;
pub mod frozen_forge;
pub mod grade;
pub mod grade_pipeline;
pub mod grading_reports;
pub mod grading_tools;
pub mod grading_validation;
pub mod import_benchmark;
pub mod interrupt;
pub mod leak_check;
pub mod methodology;
pub mod native_artifacts;
pub mod network_gate;
pub mod normalize_review;
pub mod normalize_thermo;
pub mod packet_selection;
pub mod pre_existing;
pub mod provision;
pub mod provision_sandbox;
pub mod prune_workspace;
pub mod pyfs;
pub mod pyjson;
pub mod pyobject;
pub mod pyregex;
pub mod pysemantics;
pub mod pytext;
pub mod pyunicode;
pub mod pyvalue;
pub mod rates;
pub mod redaction;
pub mod regrade;
pub mod removal;
pub mod retire_workspace;
pub mod review_isolation;
pub mod review_queue;
pub mod roster;
pub mod ruling;
pub mod run_amendment;
pub mod run_cell;
pub mod runtime_store;
pub mod schema;
pub mod seal;
pub mod sha256;
pub mod shlex;
pub mod skill_provenance;
pub mod skill_runner;
pub mod step_models;
pub mod subscription_meters;
pub mod timeout;
pub mod upstream;
pub mod usage;

/// The scratch directory `<target>/tmp/<group>`, which follows `CARGO_TARGET_DIR` like the
/// `CARGO_TARGET_TMPDIR` integration tests use. Cargo sets that variable only for integration
/// tests and benches, so unit tests find the target directory from their own binary instead.
#[cfg(test)]
pub(crate) fn test_scratch(group: &str) -> std::path::PathBuf {
    let binary = std::env::current_exe().expect("the test binary's path");
    let deps = binary.parent().expect("the test binary's directory");
    assert_eq!(
        deps.file_name().and_then(|name| name.to_str()),
        Some("deps"),
        "Cargo builds unit test binaries in <target>/<profile>/deps: {}",
        binary.display()
    );
    let target = deps
        .parent()
        .and_then(std::path::Path::parent)
        .expect("the target directory");
    target.join("tmp").join(group)
}

/// Writes `path` from a child process. Until it execs, a command spawned on another test thread holds a copy of every
/// file this process has open, so a file written here can stay open for writing after the write returns. Linux refuses
/// to run such a file (ETXTBSY), and a shared base refuses it as an open writer.
#[cfg(test)]
pub(crate) fn write_in_child(path: &std::path::Path, contents: &[u8]) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("sh")
        .args(["-c", "cat > \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(contents).unwrap();
    assert!(child.wait().unwrap().success());
}
