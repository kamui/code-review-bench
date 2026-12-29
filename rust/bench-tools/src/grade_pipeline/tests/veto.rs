use super::*;
use crate::{calibration, methodology};

#[allow(dead_code, reason = "this test only decodes the shared corpus")]
#[path = "../../../tests/behavior_contracts/b64.rs"]
mod b64;
#[path = "../../../tests/behavior_contracts/packed.rs"]
mod packed;

const CANDIDATE: &str = "NC-0123456789ab";
const STATE: &str = ".local/test/pipeline-state.json";
const TEST: &str = "veto::veto_replaces_a_grade_naming_the_decided_candidate";

fn corpus() -> R<Value> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let corpus = json(&io(packed::read_to_string(
        &repo.join("tools/behavior_contracts/calibration.v1.json"),
    ))?);
    let case = list(&corpus, "cases")?
        .iter()
        .find(|row| {
            text(row, "id")
                == Ok("calibration-complete-records-pass-and-a-proposal-leaves-impact-unknown")
        })
        .unwrap();
    for file in list(case, "initial")? {
        let decoded =
            |key| String::from_utf8(b64::decode(text(file, key)?)?).map_err(|e| e.to_string());
        let name = decoded("path_b64")?;
        let path = Path::new(&name);
        assert!(
            path.components()
                .all(|p| matches!(p, std::path::Component::Normal(_)))
        );
        save(path, &decoded("bytes_b64")?)?;
    }
    let reference = read_json(&Path::new(CURRENT).join("references.json"))?;
    Ok(field(&list(&reference, "targets")?[0], "revision")?.clone())
}

fn records() -> R<()> {
    let revision = corpus()?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = Path::new(CURRENT);
    save(
        &root.join("claims.json"),
        r#"{"schema_version":1,"claims":[]}"#,
    )?;
    save(
        &root.join("validation-policy.json"),
        r#"{"verdicts":"current-verdicts/v2"}"#,
    )?;
    let mut doc = read_json(&repo.join("bench/schema/examples/current-candidate.example.json"))?;
    let candidate = &mut rows(&mut doc, "candidates")?[0];
    put(candidate, "revision", revision)?;
    let anchor = &mut rows(candidate, "anchors")?[0];
    put(anchor, "item_id", s("item-0"))?;
    put(anchor, "quote", s("A write is lost."))?;
    put(candidate, "claim", s("A write is lost."))?;
    assert_eq!(text(candidate, "id")?, CANDIDATE);
    let source = Path::new("candidate-source.json");
    save(
        source,
        &indented(&obj([
            ("subject", s(CANDIDATE)),
            ("outcome", s("unresolved")),
        ])),
    )?;
    put(
        candidate,
        "source",
        obj([("run", s("runs/run")), ("receipt", pin(source)?)]),
    )?;
    save(&root.join("candidates.json"), &indented(&doc))?;
    fake_grade(false)
}

fn plan() -> Value {
    methodology::plan(&current_grading::Root::new(b".").unwrap()).unwrap()
}

fn fake_grade(replacement: bool) -> R<()> {
    let current = Path::new(CURRENT);
    let queue = plan();
    let batch = &list(&queue, "batches")?[0];
    assert_eq!(text(batch, "state")?, "missing");
    let fingerprint = field(batch, "inputFingerprint")?.clone();
    let candidates = read_json(&current.join("candidates.json"))?;
    let candidate = &list(&candidates, "candidates")?[0];
    assert_eq!(field(candidate, "decision")?.truthy(), replacement);
    let mut claim = json(
        r#"{
        "id":"c1","canonical_id":null,"kind":null,"duplicate_group":null,
        "known_problems":[], "outcome":"unresolved",
        "reason":"Possible lost write", "open":{"kind":"new-problem","would_settle":"Check the lock."},
        "answers":{"true":"yes","this_change":"yes","promised":"yes","promise_source":["written"],"delivered":"no"}
    }"#,
    );
    if replacement {
        put(&mut claim, "outcome", s("refuted"))?;
        put(&mut claim, "reason", s("The lock prevents the race."))?;
        put(&mut claim, "candidate_id", Value::Null)?;
        put(&mut claim, "open", Value::Null)?;
        put(
            &mut claim,
            "answers",
            json(
                r#"{"true":"no","this_change":null,"promised":null,"promise_source":[],"delivered":null}"#,
            ),
        )?;
    } else {
        put(&mut claim, "candidate_id", field(candidate, "id")?.clone())?;
    }
    let anchor = &list(candidate, "anchors")?[0];
    put(&mut claim, "anchor", anchor.clone())?;
    put(
        &mut claim,
        "evidence",
        Value::Array(vec![field(anchor, "review")?.clone()]),
    )?;
    let mut review = json(
        r#"{
        "attempt_id":"att-001","state":"assessed","reason":"One item","not_findings":[],
        "families":[{"family_id":"GT-t1","outcome":"unresolved","claim_ids":[],"sufficiency":"unassessed","cause_only":false,"reason":"Eligibility pending."}],
        "recommendations":[],"advice":[],"remedy_inventory":{"state":"complete","reason":"No fix.","anchors":[]}
    }"#,
    );
    put(&mut review, "claims", Value::Array(vec![claim]))?;
    let references = read_json(&current.join("references.json"))?;
    for family in &list(&list(&references, "targets")?[0], "families")?[1..] {
        let mut row = list(&review, "families")?[0].clone();
        put(&mut row, "family_id", field(family, "id")?.clone())?;
        put(&mut row, "outcome", s("missed"))?;
        put(&mut row, "reason", s("No comment reports it."))?;
        rows(&mut review, "families")?.push(row);
    }
    let dir = Path::new(if replacement {
        "replacement"
    } else {
        "initial"
    });
    let verdicts = dir.join("verdicts.json");
    let receipt = dir.join("receipt.json");
    once(&verdicts, &indented(&review))?;
    once(
        &receipt,
        &indented(&obj([
            ("input_fingerprint", fingerprint.clone()),
            ("provenance", obj([("kind", s("manual"))])),
            ("verdicts_sha256", s(digest(&verdicts)?)),
        ])),
    )?;
    let mut grades = read_json(&current.join("grades.json"))?;
    rows(&mut grades, "batches")?.push(obj([
        ("run", s("runs/run")),
        ("target", s("t-example")),
        ("verdicts", s("current-verdicts/v2")),
        ("input_fingerprint", fingerprint),
        (
            "assessor",
            obj([
                ("kind", s("manual")),
                ("receipt", pin(&receipt)?),
                ("verdicts", pin(&verdicts)?),
            ]),
        ),
        ("reviews", Value::Array(vec![review])),
    ]));
    save(&current.join("grades.json"), &indented(&grades))
}

fn tool(args: &[&str]) -> R<()> {
    let root = current_grading::Root::new(b".").unwrap();
    let proposed = args.get(3).map(|p| p.as_bytes());
    let mut stdout = Vec::new();
    match args {
        ["current-grading", "check", ..] => {
            let (inventory, docs) =
                current_grading::load_current(&root, proposed.unwrap_or(CURRENT.as_bytes()), true)
                    .unwrap();
            current_grading::coverage_status(&inventory, &docs).unwrap();
            current_grading::redacted_evidence::recheck(&root, &docs.redacted).unwrap();
        }
        ["calibration", op, ..] => {
            if Path::new("replacement").exists() && Path::new("block-checkpoint").exists() {
                io(fs::remove_file("block-checkpoint"))?;
                io(fs::rename(STATE, "saved-state.json"))?;
                io(fs::create_dir(STATE))?;
            }
            match calibration::run(b".", op, CURRENT.as_bytes(), proposed, None, None).unwrap() {
                calibration::Outcome::Done(bytes) => stdout = bytes,
                calibration::Outcome::Problems(bytes) => {
                    return Err(String::from_utf8_lossy(&bytes).into_owned());
                }
                _ => unreachable!(),
            }
        }
        ["ruling", "check", before, after] => {
            let settlement = read_json(Path::new(after))?;
            assert!(field(&settlement, "before")?.py_eq(&pin(Path::new(before))?));
        }
        ["methodology", "--out", file] => save(Path::new(file), &indented(&plan()))?,
        ["grade", "invalidate"] => {
            let report = crate::grade::invalidate(b".", CURRENT.as_bytes()).unwrap();
            assert!(String::from_utf8_lossy(&report).contains("1 stale batch(es) invalidated"));
        }
        [
            "regrade",
            "run",
            "--authorization",
            auth,
            "--directory",
            dir,
            "--workers",
            "4",
        ] => {
            if Path::new("interrupt").exists() {
                return Err("interrupted regrade".into());
            }
            let auth = read_json(Path::new(auth))?;
            let source = read_json(&checked(Path::new("."), field(&auth, "sourcePlan")?)?)?;
            let batches = list(&source, "batches")?;
            assert_eq!(batches.len(), 1);
            assert_eq!(text(&batches[0], "target")?, "t-example");
            assert_eq!(text(&batches[0], "state")?, "stale");
            fake_grade(true)?;
            save(
                &Path::new(dir).join("status.json"),
                r#"{"state":"mapped","outstandingReservations":0,"spentUpperUsd":1}"#,
            )?;
        }
        _ => panic!("unexpected command {args:?}"),
    };
    io(fs::write("stdout", stdout))
}

fn real_checks() -> R<()> {
    io(std::os::unix::fs::symlink(
        io(std::env::current_exe())?,
        "driver",
    ))?;
    script(
        "tools",
        &format!(
            r#"VETO_FIXTURE_ARGS="$(printf '%s\n' "$@")" ./driver --exact grade_pipeline::tests::{TEST} --nocapture >&2
cat stdout"#
        ),
    );
    Ok(())
}

#[test]
fn veto_replaces_a_grade_naming_the_decided_candidate() -> R<()> {
    if let Ok(args) = std::env::var("VETO_FIXTURE_ARGS") {
        assert_eq!(io(std::env::current_dir())?, std::env::temp_dir());
        return tool(&args.lines().collect::<Vec<_>>());
    }
    if !isolated(TEST)? {
        return Ok(());
    }
    let (mut pipeline, ruling, _) = provisional_round_at("t-example", CANDIDATE, &corpus()?)?;
    records()?;
    real_checks()?;
    pipeline.refresh()?;
    let first = plan();
    let original = &list(&first, "batches")?[0];
    assert_eq!(text(original, "state")?, "current");
    let before = pin(Path::new("initial/receipt.json"))?;
    for _ in 0..2 {
        pipeline.veto(&ruling, "refuted", "The lock prevents the race.")?;
        pipeline.check()?;
        assert!(pin(Path::new("initial/receipt.json"))?.py_eq(&before));
        assert!(list(&plan(), "batches")?[0].py_eq(original));
        assert_eq!(pipeline.count("batches")?, 1);
        let grades = read_json(&Path::new(CURRENT).join("grades.json"))?;
        let review = &list(&list(&grades, "batches")?[0], "reviews")?[0];
        assert_eq!(text(&list(review, "claims")?[0], "outcome")?, "refuted");
    }
    Ok(())
}

#[test]
fn an_owner_answer_with_a_supplied_packet_passes_the_current_record_checks() -> R<()> {
    if !isolated("veto::an_owner_answer_with_a_supplied_packet_passes_the_current_record_checks")? {
        return Ok(());
    }
    let mut auth = fixture()?;
    put(&mut auth, "targets", Value::Array(vec![s("t-example")]))?;
    put(&mut auth, "audit", Value::Null)?;
    records()?;
    real_checks()?;
    let current = Path::new(CURRENT);
    let ruling = format!("candidate-{CANDIDATE}");
    let mut pipeline = adopted_round(auth, &[&ruling])?;
    let candidates = read_json(&current.join("candidates.json"))?;
    let revision = field(&list(&candidates, "candidates")?[0], "revision")?;
    saved_question(
        &pipeline,
        &ruling,
        (
            "candidate",
            "t-example",
            obj([("revision", revision.clone()), ("subject", s(CANDIDATE))]),
        ),
        &[
            ("recommender", "problem"),
            ("inspector", "problem"),
            ("assessor", "refuted"),
        ],
    )?;
    pipeline.candidates()?;
    pipeline.digest_v4()?;
    let after = owner_answer(&pipeline, &ruling, "problem")?;

    let cards = current.join("impact-cards");
    let mut card = read_json(&cards.join("GT-t1.json"))?;
    put(&mut card, "family", s(CANDIDATE))?;
    let card_path = cards.join(format!("{CANDIDATE}.json"));
    save(&card_path, &indented(&card))?;
    let references = read_json(&current.join("references.json"))?;
    let mut family = list(&list(&references, "targets")?[0], "families")?[0].clone();
    put(&mut family, "id", s(CANDIDATE))?;
    let decisions = read_json(&current.join("adjudications.json"))?;
    let mut impact = list(&decisions, "decisions")?[0].clone();
    put(&mut impact, "id", s(format!("AD-{CANDIDATE}-impact")))?;
    put(&mut impact, "subject", s(CANDIDATE))?;
    put(
        &mut impact,
        "evidence",
        Value::Array(vec![pin(&card_path)?]),
    )?;
    let packet = pipeline
        .round()?
        .join(format!("cases/{ruling}/admission.json"));
    save(
        &packet,
        &indented(&obj([
            ("family", family),
            ("impact", impact),
            ("claims", Value::Array(vec![])),
            ("rulings", Value::Array(vec![])),
        ])),
    )?;
    pipeline.refresh()?;
    let reviewed = digest(&pipeline.round()?.join("digest.json"))?;
    for _ in 0..2 {
        pipeline.ratify(&reviewed, "yes")?;
        pipeline.check()?;
        assert_eq!(pipeline.count("batches")?, 1);
        put(&mut pipeline.state, "stage", s("awaiting-ratification"))?;
    }
    let decisions = read_json(&current.join("adjudications.json"))?;
    let decision = list(&decisions, "decisions")?.last().unwrap();
    assert_eq!(text(decision, "subject")?, CANDIDATE);
    save(&packet, "{}")?;
    assert!(pipeline.check().is_err());
    assert!(after.is_file());
    Ok(())
}

#[test]
fn a_late_candidate_waits_when_its_regrade_cannot_be_reserved() -> R<()> {
    if !isolated("veto::a_late_candidate_waits_when_its_regrade_cannot_be_reserved")? {
        return Ok(());
    }
    candidate_over_budget(false)
}

#[test]
fn a_ratified_candidate_waits_when_its_regrade_cannot_be_reserved() -> R<()> {
    if !isolated("veto::a_ratified_candidate_waits_when_its_regrade_cannot_be_reserved")? {
        return Ok(());
    }
    candidate_over_budget(true)
}

fn candidate_over_budget(answer_before_ratification: bool) -> R<()> {
    let (mut pipeline, ruling) = round_over_budget("cannot-tell")?;
    let current = Path::new(CURRENT);
    let grades = pin(&current.join("grades.json"))?;
    let candidates = pin(&current.join("candidates.json"))?;
    if answer_before_ratification {
        owner_answer(&pipeline, &ruling, "refuted")?;
    }
    pipeline.ratify(&digest(&pipeline.round()?.join("digest.json"))?, "yes")?;
    if !answer_before_ratification {
        owner_answer(&pipeline, &ruling, "refuted")?;
    }
    for _ in 0..2 {
        pipeline.file_late_answers()?;
        pipeline.check()?;
        assert!(pin(&current.join("grades.json"))?.py_eq(&grades));
        assert!(pin(&current.join("candidates.json"))?.py_eq(&candidates));
        assert!(
            list(&pipeline.state, "pending")?
                .iter()
                .any(|name| name.as_str() == Some(&ruling))
        );
        assert!(!pipeline.dir.join(format!("file-{ruling}")).exists());
    }
    Ok(())
}

fn round_over_budget(question: &str) -> R<(Pipeline, String)> {
    let mut auth = fixture()?;
    put(&mut auth, "targets", Value::Array(vec![s("t-example")]))?;
    put(&mut auth, "audit", Value::Null)?;
    put(&mut auth, "budgetCapUsd", int(1))?;
    records()?;
    real_checks()?;
    let current = Path::new(CURRENT);
    let ruling = format!("candidate-{CANDIDATE}");
    let mut names = BTreeSet::from([ruling.clone()]);
    for i in 0.. {
        names.insert(format!("candidate-{i}"));
        if !live::audit_calls("seed", &names).contains(&ruling) {
            break;
        }
    }
    let roster: Vec<_> = names.iter().map(String::as_str).collect();
    let mut pipeline = adopted_round(auth, &roster)?;
    let current_candidates = read_json(&current.join("candidates.json"))?;
    let revision = field(&list(&current_candidates, "candidates")?[0], "revision")?;
    for name in &names {
        let answer = if name == &ruling {
            question
        } else {
            "cannot-tell"
        };
        saved_question(
            &pipeline,
            name,
            (
                "candidate",
                "t-example",
                obj([
                    ("revision", revision.clone()),
                    ("subject", s(name.trim_start_matches("candidate-"))),
                ]),
            ),
            &[
                ("recommender", answer),
                ("inspector", answer),
                ("assessor", answer),
            ],
        )?;
        let before = pipeline
            .round()?
            .join(format!("rulings/{name}.before.json"));
        pipeline.route_v4(&before)?;
        if name != &ruling {
            owner_answer(&pipeline, name, "cannot-tell")?;
        }
    }
    pipeline.digest_v4()?;
    pipeline.refresh()?;
    Ok((pipeline, ruling))
}

fn veto_command(pipeline: &Pipeline, ruling: &str) -> R<()> {
    execute(
        Command::Veto {
            ruling: ruling.to_owned(),
            dir: pipeline.dir.clone(),
            outcome: "suggestion".to_owned(),
            reason: "The write is optional.".to_owned(),
        },
        pipeline.executable.clone(),
    )
}

fn saved_state(pipeline: &Pipeline) -> R<Value> {
    read_json(&pipeline.dir.join("pipeline-state.json"))
}

fn settle(pipeline: &Pipeline, ruling: &str) -> R<()> {
    let round = pipeline.round()?;
    let before = round.join(format!("rulings/{ruling}.before.json"));
    let after = round.join(format!("rulings/{ruling}.after.json"));
    let mut settlement = json(
        r#"{"contract":2,"settled_by":"agents","asked":0,"by_default":false,"ground":null,
        "miss":null,"lesson":null,"state":"provisional","tier":"unanimous","outcome":"refuted"}"#,
    );
    put(&mut settlement, "ruling", s(ruling))?;
    put(&mut settlement, "before", pin(&before)?)?;
    put(&mut settlement, "policy", pin(pipeline.policy())?)?;
    save(&after, &indented(&settlement))?;
    let path = round.join(format!("digest/{ruling}.json"));
    let mut row = read_json(&path)?;
    for (key, value) in [
        ("after", pin(&after)?),
        ("tier", s("unanimous")),
        ("full", Value::Bool(true)),
        ("outcome", s("refuted")),
        ("reason", s("Permanent data loss.")),
    ] {
        put(&mut row, key, value)?;
    }
    save(&path, &indented(&row))
}

fn refused_veto() -> R<(Pipeline, String)> {
    let (mut pipeline, ruling) = round_over_budget("refuted")?;
    settle(&pipeline, &ruling)?;
    pipeline.digest_v4()?;
    script("git", "echo grading/fixture");
    save(Path::new("approved.json"), &indented(&pipeline.auth))?;
    for (key, value) in [
        ("authorization", pin(Path::new("approved.json"))?),
        ("completed", Value::Array(STAGES.map(s).to_vec())),
    ] {
        put(&mut pipeline.state, key, value)?;
    }
    pipeline.checkpoint()?;
    let records = || {
        ["grades.json", "candidates.json", "adjudications.json"]
            .map(|name| read(&Path::new(CURRENT).join(name)).unwrap())
    };
    let original = records();
    let error = veto_command(&pipeline, &ruling).unwrap_err();
    assert!(error.contains("budget"), "{error}");
    assert!(!pipeline.veto_path(&ruling)?.exists());
    assert_eq!(records(), original);
    let state = saved_state(&pipeline)?;
    assert!(field(&state, "applyingVeto").is_err());
    assert_eq!(text(&state, "error")?, error);
    Ok((pipeline, ruling))
}

#[test]
fn a_round_can_be_ratified_after_a_veto_over_budget_is_refused() -> R<()> {
    if !isolated("veto::a_round_can_be_ratified_after_a_veto_over_budget_is_refused")? {
        return Ok(());
    }
    let (pipeline, ruling) = refused_veto()?;
    let current = Path::new(CURRENT);
    let audits = read_json(&current.join("audits.json"))?;
    let seed = text(field(&audits, "plan")?, "seed")?;
    save(&current.join(format!("audit/{seed}/sample.json")), "{}")?;
    execute(
        Command::Ratify {
            dir: pipeline.dir.clone(),
            digest: digest(&pipeline.round()?.join("digest.json"))?,
            answer: "yes".to_owned(),
        },
        pipeline.executable.clone(),
    )?;
    let state = saved_state(&pipeline)?;
    assert_eq!(text(&state, "stage")?, "ratified");
    assert!(optional(&state, "error").is_none());
    assert!(
        list(&state, "pending")?
            .iter()
            .any(|name| name.as_str() == Some(&ruling))
    );
    Ok(())
}

#[test]
fn a_veto_that_invalidates_no_batch_needs_no_budget() -> R<()> {
    if !isolated("veto::a_veto_that_invalidates_no_batch_needs_no_budget")? {
        return Ok(());
    }
    let (pipeline, ruling) = refused_veto()?;
    let grades_path = Path::new(CURRENT).join("grades.json");
    let mut grades = read_json(&grades_path)?;
    rows(&mut grades, "batches")?.clear();
    save(&grades_path, &indented(&grades))?;
    pipeline.refresh()?;
    veto_command(&pipeline, &ruling)?;
    assert!(pipeline.veto_path(&ruling)?.is_file());
    assert!(optional(&saved_state(&pipeline)?, "error").is_none());
    Ok(())
}

#[test]
fn an_interrupted_veto_resumes_when_the_budget_no_longer_covers_a_regrade() -> R<()> {
    if !isolated("veto::an_interrupted_veto_resumes_when_the_budget_no_longer_covers_a_regrade")? {
        return Ok(());
    }
    let (mut pipeline, ruling, _) = provisional_round_at("t-example", CANDIDATE, &corpus()?)?;
    put(&mut pipeline.auth, "budgetCapUsd", int(2))?;
    records()?;
    real_checks()?;
    pipeline.refresh()?;
    save(Path::new("interrupt"), "")?;
    let error = pipeline
        .veto(&ruling, "refuted", "The lock prevents the race.")
        .unwrap_err();
    assert!(error.contains("interrupted regrade"), "{error}");
    assert!(pipeline.veto_path(&ruling)?.is_file());
    assert_eq!(text(&pipeline.state, "applyingVeto")?, ruling);
    io(fs::remove_file("interrupt"))?;
    put(&mut pipeline.state, "spentUpperUsd", int(1))?;
    pipeline.veto(&ruling, "refuted", "The lock prevents the race.")?;
    assert!(optional(&pipeline.state, "applyingVeto").is_none());
    assert_eq!(pipeline.count("batches")?, 1);
    Ok(())
}

#[test]
fn a_veto_resumes_after_losing_the_checkpoint_of_its_digest() -> R<()> {
    if !isolated("veto::a_veto_resumes_after_losing_the_checkpoint_of_its_digest")? {
        return Ok(());
    }
    resume_after_digest_interruption(false)
}

#[test]
fn a_veto_resumes_when_only_its_report_was_replaced() -> R<()> {
    if !isolated("veto::a_veto_resumes_when_only_its_report_was_replaced")? {
        return Ok(());
    }
    resume_after_digest_interruption(true)
}

fn resume_after_digest_interruption(only_report: bool) -> R<()> {
    let reason = "The lock prevents the race.";
    let (mut pipeline, ruling, _) = provisional_round_at("t-example", CANDIDATE, &corpus()?)?;
    records()?;
    real_checks()?;
    pipeline.refresh()?;
    let round = pipeline.round()?;
    let (manifest, report) = (round.join("digest.json"), round.join("digest.md"));
    let (old_manifest, old_report) = (read(&manifest)?, read(&report)?);
    save(Path::new("block-checkpoint"), "")?;
    pipeline.veto(&ruling, "refuted", reason).unwrap_err();
    assert_ne!(read(&manifest)?, old_manifest);
    assert_ne!(read(&report)?, old_report);
    if only_report {
        save(&manifest, &old_manifest)?;
    }
    io(fs::remove_dir(STATE))?;
    io(fs::rename("saved-state.json", STATE))?;
    pipeline.state = saved_state(&pipeline)?;
    assert_eq!(text(&pipeline.state, "applyingVeto")?, ruling);

    let interrupted = read(&manifest)?;
    save(&manifest, "{}")?;
    let error = pipeline.veto(&ruling, "refuted", reason).unwrap_err();
    assert!(error.contains("changed"), "{error}");
    assert_eq!(read(&manifest)?, "{}");
    save(&manifest, &interrupted)?;

    for _ in 0..2 {
        pipeline.veto(&ruling, "refuted", reason)?;
        let state = saved_state(&pipeline)?;
        assert!(optional(&state, "applyingVeto").is_none());
        assert!(field(&state, "digest")?.py_eq(&pin(&manifest)?));
        assert_eq!(pipeline.count("batches")?, 1);
    }
    save(&manifest, "{}")?;
    let error = pipeline.veto(&ruling, "refuted", reason).unwrap_err();
    assert_eq!(error, "digest changed since the checkpoint");
    Ok(())
}

#[test]
fn a_resume_keeps_the_error_of_an_unfinished_veto() -> R<()> {
    if !isolated("veto::a_resume_keeps_the_error_of_an_unfinished_veto")? {
        return Ok(());
    }
    let (mut pipeline, ruling) = refused_veto()?;
    put(&mut pipeline.state, "applyingVeto", s(ruling))?;
    put(&mut pipeline.state, "error", s("interrupted regrade"))?;
    pipeline.checkpoint()?;
    execute(
        Command::Resume {
            dir: pipeline.dir.clone(),
        },
        pipeline.executable.clone(),
    )?;
    assert_eq!(
        text(&saved_state(&pipeline)?, "error")?,
        "interrupted regrade"
    );
    Ok(())
}

#[test]
fn a_veto_that_cannot_be_staged_leaves_no_draft() -> R<()> {
    if !isolated("veto::a_veto_that_cannot_be_staged_leaves_no_draft")? {
        return Ok(());
    }
    let (mut pipeline, ruling) = refused_veto()?;
    put(
        &mut pipeline.auth,
        "runs",
        Value::Array(vec![s("runs/other")]),
    )?;
    let error = pipeline
        .veto(&ruling, "suggestion", "The write is optional.")
        .unwrap_err();
    assert!(error.contains("unapproved batch"), "{error}");
    assert_eq!(io(fs::read_dir(pipeline.dir.join("filing")))?.count(), 0);
    Ok(())
}
