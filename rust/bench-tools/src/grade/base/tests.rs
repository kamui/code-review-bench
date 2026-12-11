use super::*;
use std::cell::Cell;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Scratch {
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
            r#"{{"id": "t-base-1", "head": "2c250a4cb102616a863cfbf61e12b4c1ed797904",
                "merge_base": "2222222222222222222222222222222222222222", "diff_manifest_sha256": "cc",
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
fn build<'a>(count: &'a Cell<usize>) -> impl FnOnce(&Path) -> R<Value> + 'a {
    move |clone: &Path| {
        count.set(count.get() + 1);
        std::fs::create_dir_all(clone).unwrap();
        sh(
            clone,
            "git init -q . && GIT_AUTHOR_DATE='1000000000 +0000' GIT_COMMITTER_DATE='1000000000 +0000' git -c user.name=t -c user.email=t@e commit -q --allow-empty -m base \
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
            .starts_with("t-base-1.2c250a4cb102616a863cfbf61e12b4c1ed797904.")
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
