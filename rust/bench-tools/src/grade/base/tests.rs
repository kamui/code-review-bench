use super::*;
use std::cell::Cell;

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new(label: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "bench-tools-grading-base-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn target(archive: &str) -> Value {
    pyjson::loads(
        &format!(
            r#"{{"id": "t-base-1", "head": "fede4c3b4cfbd9a7c8033532181758f85b5b467a",
                "local_base_branch": "main", "merge_base": "2c250a4cb102616a863cfbf61e12b4c1ed797904", "diff_manifest_sha256": "cc",
                "provisioning": {{"dependency_identity": [{{"name": "cache archive (x)", "sha256": "{archive}"}}],
                "platform": "measured at some time"}}}}"#
        ),
        Duplicates::KeepLast,
    )
    .unwrap()
}

fn policy() -> Value {
    pyjson::loads(r#"{"post_clone": ["make fixtures"]}"#, Duplicates::KeepLast).unwrap()
}

fn sh(directory: &Path, script: &str) {
    let done = Command::new("sh")
        .args(["-c", script])
        .current_dir(directory)
        .output()
        .unwrap();
    assert!(done.status.success(), "{script}: {done:?}");
}

/// A provisioner stand-in: a committed checkout at `clone` and a cache beside it.
///
/// Automatic maintenance is off: `git commit` starts it detached, and the lock it takes in `.git` after the build
/// returns looks like a changed base to a controller.
fn build<'a>(count: &'a Cell<usize>) -> impl FnOnce(&Path) -> R<Value> + 'a {
    move |clone: &Path| {
        count.set(count.get() + 1);
        std::fs::create_dir_all(clone).unwrap();
        sh(
            clone,
            "git init -q -b main . && git config maintenance.auto false && export GIT_AUTHOR_DATE='1000000000 +0000' GIT_COMMITTER_DATE='1000000000 +0000' && git -c user.name=t -c user.email=t@e commit -q --allow-empty -m base \
             && git checkout -qb review-head && echo pr > change && git add change \
             && git -c user.name=t -c user.email=t@e commit -qm head \
             && printf 'node_modules\\n' > .git/info/exclude && mkdir node_modules \
             && echo dep > node_modules/dep.js",
        );
        std::fs::create_dir_all(clone.with_file_name("clone-cache")).unwrap();
        Ok(pyjson::loads(r#"{"failures": []}"#, Duplicates::KeepLast).unwrap())
    }
}

#[test]
fn a_base_is_built_once_and_every_later_batch_reuses_it() {
    let scratch = Scratch::new("reuse");
    let wanted = recipe(&target("aa"), &policy());
    let count = Cell::new(0);
    let first = ensure(&scratch.0, &wanted, build(&count)).unwrap();
    let second = ensure(&scratch.0, &wanted, build(&count)).unwrap();
    assert_eq!(count.get(), 1);
    assert_eq!(first.clone, second.clone);
    assert_eq!(first.receipt_sha256, second.receipt_sha256);
    let name = first.clone.parent().unwrap().file_name().unwrap();
    assert!(
        name.to_string_lossy()
            .starts_with("t-base-1.fede4c3b4cfbd9a7c8033532181758f85b5b467a.")
    );
    let other = ensure(&scratch.0, &recipe(&target("bb"), &policy()), build(&count)).unwrap();
    assert_eq!(count.get(), 2, "another cache archive is another base");
    assert_ne!(other.clone, first.clone);
}

#[test]
fn the_measurement_record_does_not_change_the_recipe() {
    let mut measured = target("aa");
    if let Value::Object(fields) = &mut measured
        && let Some(Value::Object(provisioning)) = fields.get_mut("provisioning")
    {
        provisioning.insert("platform".into(), text("measured later"));
    }
    assert!(recipe(&measured, &policy()).py_eq(&recipe(&target("aa"), &policy())));
}

#[test]
fn a_changed_base_is_refused_and_kept_for_inspection() {
    let scratch = Scratch::new("changed");
    let wanted = recipe(&target("aa"), &policy());
    let count = Cell::new(0);
    let base = ensure(&scratch.0, &wanted, build(&count)).unwrap();
    std::fs::write(base.clone.join("stray.txt"), "written after the build").unwrap();
    let Err(Failure::Input(message)) = ensure(&scratch.0, &wanted, build(&count)) else {
        panic!("a changed base was reused");
    };
    assert!(message.contains("its working tree changed"), "{message}");
    assert!(message.contains("remove it to rebuild"), "{message}");
    assert_eq!(count.get(), 1);
    assert!(base.clone.join("stray.txt").is_file());
}

#[test]
fn an_interrupted_build_is_built_again_and_a_failed_one_leaves_nothing() {
    let scratch = Scratch::new("interrupted");
    let wanted = recipe(&target("aa"), &policy());
    let directory = scratch.0.join("grading-bases").join(name(&wanted).unwrap());
    std::fs::create_dir_all(directory.join("clone")).unwrap();
    std::fs::write(directory.join("clone/partial"), "half a checkout").unwrap();
    let count = Cell::new(0);
    let base = ensure(&scratch.0, &wanted, build(&count)).unwrap();
    assert_eq!(count.get(), 1);
    assert!(!base.clone.join("partial").exists());

    let failing = recipe_with_post_clone("exit 1");
    let failed = ensure(&scratch.0, &failing, |clone: &Path| {
        std::fs::create_dir_all(clone).unwrap();
        Err(Failure::Input("post-clone step failed".into()))
    });
    assert!(
        matches!(failed, Err(Failure::Input(ref message)) if message == "post-clone step failed")
    );
    assert!(
        !scratch
            .0
            .join("grading-bases")
            .join(name(&failing).unwrap())
            .exists()
    );
}

fn recipe_with_post_clone(step: &str) -> Value {
    let policy = pyjson::loads(
        &format!(r#"{{"post_clone": ["{step}"]}}"#),
        Duplicates::KeepLast,
    )
    .unwrap();
    recipe(&target("aa"), &policy)
}

#[test]
fn a_command_policy_pinning_a_shared_clone_reports_a_changed_receipt_or_checkout() {
    let scratch = Scratch::new("pinned");
    let wanted = recipe(&target("aa"), &policy());
    let base = ensure(&scratch.0, &wanted, build(&Cell::new(0))).unwrap();
    let pinned = |sha: &str| {
        object(vec![(
            "shared_clone",
            object(vec![
                ("source", text(&base.clone.to_string_lossy())),
                ("receipt_sha256", text(sha)),
            ]),
        )])
    };
    assert_eq!(pinned_problem(&pinned(&base.receipt_sha256)), None);
    assert_eq!(
        pinned_problem(&pinned("0")).as_deref(),
        Some("the shared clone's receipt changed after preparation")
    );
    std::fs::write(base.clone.join("stray.txt"), "x").unwrap();
    assert_eq!(
        pinned_problem(&pinned(&base.receipt_sha256)).as_deref(),
        Some("the shared clone changed: its working tree changed")
    );
    assert_eq!(pinned_problem(&object(Vec::new())), None);
}

fn refuse_drift(label: &str, change: &str) {
    let scratch = Scratch::new(label);
    let wanted = recipe(&target("aa"), &policy());
    let count = Cell::new(0);
    let base = ensure(&scratch.0, &wanted, build(&count)).unwrap();
    let pinned = object(vec![(
        "shared_clone",
        object(vec![
            ("source", text(&base.clone.to_string_lossy())),
            ("receipt_sha256", text(&base.receipt_sha256)),
        ]),
    )]);
    sh(&base.clone, change);
    assert_eq!(
        git(
            &base.clone,
            &["status", "--porcelain", "--untracked-files=all"]
        )
        .unwrap(),
        ""
    );
    assert!(
        ensure(&scratch.0, &wanted, build(&count)).is_err(),
        "{change}"
    );
    assert!(pinned_problem(&pinned).is_some(), "{change}");
    assert_eq!(count.get(), 1);
}

#[test]
fn refuses_a_moved_base_that_empties_the_diff() {
    refuse_drift(
        "base-ref",
        "git branch -f main HEAD && git diff --quiet main..review-head",
    );
}

#[test]
fn refuses_a_moved_review_head_with_unchanged_checkout() {
    refuse_drift(
        "head-ref",
        "git checkout -q --detach && git branch -f review-head main",
    );
}

#[test]
fn refuses_changed_ignored_dependencies() {
    refuse_drift("ignored", "echo bad > node_modules/dep.js");
    refuse_drift("deleted", "rm node_modules/dep.js");
}

#[test]
fn refuses_changed_restored_cache() {
    refuse_drift("cache", "echo bad > ../clone-cache/dep.js");
}

#[test]
fn the_outputs_digest_covers_paths_modes_links_and_contents_in_walk_order() {
    let scratch = Scratch::new("digest");
    let clone = scratch.0.join("clone");
    sh(
        &scratch.0,
        "mkdir -p clone/.git clone/deps clone-cache && echo skipped > clone/.git/HEAD \
         && for n in 10 11 12 13 14 15 16 17 18 19; do echo $n > clone/deps/$n.js; done \
         && ln -s deps/10.js clone/entry && echo cached > clone-cache/archive",
    );
    let mut expected = Vec::new();
    let mut entry = |path: &str, rest: &[u8]| {
        let path = scratch.0.join(path);
        let mode = std::fs::symlink_metadata(&path).unwrap().mode();
        expected.extend_from_slice(path.as_os_str().as_bytes());
        expected.push(0);
        expected.extend_from_slice(&mode.to_be_bytes());
        expected.extend_from_slice(rest);
    };
    entry("clone", b"");
    entry("clone/deps", b"");
    for n in 10..20 {
        entry(
            &format!("clone/deps/{n}.js"),
            &sha256::digest(format!("{n}\n").as_bytes()),
        );
    }
    entry("clone/entry", b"deps/10.js\0");
    entry("clone-cache", b"");
    entry("clone-cache/archive", &sha256::digest(b"cached\n"));
    assert_eq!(
        outputs_sha256(&clone).unwrap(),
        sha256::hex_digest(&expected)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn controller_checks_each_step_and_restarts_cold() {
    const STEP: &str = "BENCH_TEST_SHARED_STEP";
    if let Some(root) = std::env::var_os(STEP) {
        snapshot::connect_controller().unwrap();
        assert!(snapshot::enabled());
        let root = Path::new(&root);
        let wanted = recipe(&target("aa"), &policy());
        let result = ensure(root, &wanted, |clone| {
            let record = build(&Cell::new(0))(clone)?;
            if root.join("external").is_file() {
                std::fs::hard_link(root.join("external"), clone.join("node_modules/link")).unwrap();
            }
            Ok(record)
        });
        if root.join("changed").exists() {
            assert!(result.is_err());
        } else {
            std::fs::write(
                root.join("source"),
                result.unwrap().clone.as_os_str().as_bytes(),
            )
            .unwrap();
        }
        return;
    }
    for fallback in [false, true] {
        let scratch = Scratch::new("controller");
        if fallback {
            std::fs::write(scratch.0.join("external"), "dep").unwrap();
        }
        let run = |controller: &snapshot::Controller| {
            let mut command = Command::new(std::env::current_exe().unwrap());
            let log = scratch.0.join("step.log");
            command
                .args([
                    "--exact",
                    "grade::base::tests::controller_checks_each_step_and_restarts_cold",
                    "--nocapture",
                ])
                .env(STEP, &scratch.0)
                .stderr(std::fs::File::create(&log).unwrap());
            let status = controller.run(&mut command).unwrap();
            let output = std::fs::read_to_string(log).unwrap();
            assert!(status.success(), "{output}");
            output
        };
        let first = snapshot::Controller::default();
        let initial = run(&first);
        let watched = initial.contains("with host watches");
        assert!(initial.contains("full verification"), "{initial}");
        if fallback {
            assert!(!watched);
            assert!(
                !scratch
                    .0
                    .join("external")
                    .metadata()
                    .unwrap()
                    .permissions()
                    .readonly()
            );
        }
        assert_eq!(run(&first).contains("verified snapshot"), watched);
        let second = snapshot::Controller::default();
        assert!(run(&second).contains("full verification"));
        let clone = PathBuf::from(std::fs::read_to_string(scratch.0.join("source")).unwrap());
        let receipt = clone.with_file_name(RECEIPT);
        let saved = std::fs::read(&receipt).unwrap();
        std::fs::write(scratch.0.join("changed"), "").unwrap();
        std::fs::remove_file(&receipt).unwrap();
        run(&first);
        assert!(!receipt.exists());
        std::fs::write(&receipt, &saved).unwrap();
        sh(
            &clone,
            "chmod u+w node_modules/dep.js && echo bad > node_modules/dep.js && chmod a-w node_modules/dep.js",
        );
        run(&second);
        run(&second);
        run(&snapshot::Controller::default());
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "times repeated checks of a synthetic cache on a Linux host with inotify"]
fn second_pass_base_checks() {
    use crate::evaluator_audit::second_pass::Effects;
    use crate::regrade::Host;
    use std::time::Instant;

    let policy_file = Path::new("second-pass-policy.json");
    if policy_file.exists() {
        snapshot::connect_controller().unwrap();
        let (_, pinned) = read_receipt(policy_file).unwrap();
        assert_eq!(pinned_problem(&pinned), None);
        return;
    }
    let scratch = Scratch::new("second-pass");
    let base = ensure(&scratch.0, &recipe(&target("aa"), &policy()), |clone| {
        let result = build(&Cell::new(0))(clone)?;
        let cache = clone.with_file_name("clone-cache");
        std::fs::File::create(cache.join("dependency"))
            .unwrap()
            .set_len(64 * 1024 * 1024)
            .unwrap();
        snapshot::protect(clone).unwrap();
        Ok(result)
    })
    .unwrap();
    let pinned = object(vec![(
        "shared_clone",
        object(vec![
            ("source", text(&base.clone.to_string_lossy())),
            ("receipt_sha256", text(&base.receipt_sha256)),
        ]),
    )]);
    std::fs::write(scratch.0.join(policy_file), canonical(&pinned)).unwrap();

    let args = [
        "--exact".into(),
        "grade::base::tests::second_pass_base_checks".into(),
        "--ignored".into(),
        "--nocapture".into(),
    ];
    let path = std::env::var_os("PATH").unwrap();
    for watched in [false, true, true, false] {
        let host = Host {
            bases: Default::default(),
            root: scratch.0.clone(),
            executable: std::env::current_exe().unwrap(),
            started: Instant::now(),
        };
        let log = scratch.0.join("checks.log");
        std::fs::write(&log, "").unwrap();
        let start = Instant::now();
        for index in 0..8 {
            let mut command = if index % 2 == 0 {
                vec!["grade".into()]
            } else {
                vec!["evaluator-audit".into(), "second".into()]
            };
            command.extend_from_slice(&args);
            let status = if watched {
                host.tool(&command, &log, &path)
            } else {
                host.driver(&command, &log)
            };
            assert_eq!(status.unwrap(), 0);
        }
        let elapsed = start.elapsed();
        let output = std::fs::read_to_string(&log).unwrap();
        let full = output.matches("full verification").count();
        let reused = output.matches("verified snapshot").count();
        println!("{full} full, {reused} reused in {elapsed:?}");
        assert_eq!(
            (full, reused),
            if watched { (1, 7) } else { (8, 0) },
            "{output}"
        );
    }
}
