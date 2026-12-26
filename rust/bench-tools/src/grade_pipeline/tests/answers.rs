use super::*;

const DECIDED: [(&str, &str); 5] = [
    ("ordinary", "refuted"),
    ("ordinary", "problem"),
    ("pre-existing-problem", "admitted"),
    ("pre-existing-problem", "not-admitted"),
    ("ordinary", "cannot-tell"),
];

/// Six candidates, so five are blind audit calls and the last is an ordinary owner question.
struct Round {
    pipeline: Pipeline,
    blind: Vec<(String, &'static str, &'static str)>,
    ordinary: String,
}

fn packet(subject: &str) -> Value {
    obj([
        (
            "family",
            obj([("id", s(subject)), ("title", s("Lost write"))]),
        ),
        (
            "impact",
            obj([
                ("id", s(format!("IM-{subject}"))),
                ("subject", s(subject)),
                ("target", s("task")),
                ("dimension", s("impact")),
            ]),
        ),
        ("claims", Value::Array(vec![])),
        ("rulings", Value::Array(vec![])),
    ])
}

fn supply(subject: &str) -> R<PathBuf> {
    let path = PathBuf::from(format!(
        "docs/research/fixture/cases/candidate-{subject}/admission.json"
    ));
    save(&path, &indented(&packet(subject)))?;
    Ok(path)
}

fn empty_references() -> R<()> {
    let root = Path::new(CURRENT);
    save(
        &root.join("references.json"),
        r#"{"targets":[{"target":"task","families":[]},{"target":"another","families":[]}]}"#,
    )?;
    save(&root.join("credits.json"), r#"{"rulings":[]}"#)
}

fn round() -> R<Round> {
    round_with_ordinary_on("task")
}

fn round_with_ordinary_on(ordinary_target: &str) -> R<Round> {
    let mut auth = fixture()?;
    put(
        &mut auth,
        "targets",
        Value::Array(
            BTreeSet::from(["task", ordinary_target])
                .into_iter()
                .map(s)
                .collect(),
        ),
    )?;
    put(&mut auth, "budgetCapUsd", int(100))?;
    script("git", "echo grading/fixture");
    empty_references()?;
    let names: BTreeSet<_> = ["a", "b", "c", "d", "e", "f"]
        .map(|id| format!("candidate-{id}"))
        .into();
    let calls = live::audit_calls("seed", &names);
    let id = |name: &String| name.trim_start_matches("candidate-").to_owned();
    let ordinary = id(names.difference(&calls).next().unwrap());
    let blind: Vec<_> = calls
        .iter()
        .zip(DECIDED)
        .map(|(name, (kind, outcome))| (id(name), kind, outcome))
        .collect();
    let target_of = |subject: &str| {
        if subject == ordinary {
            ordinary_target
        } else {
            "task"
        }
    };
    let mut candidates = Vec::new();
    for (subject, kind) in blind
        .iter()
        .map(|(subject, kind, _)| (subject, *kind))
        .chain([(&ordinary, "ordinary")])
    {
        candidates.push(obj([
            ("id", s(subject)),
            ("kind", s(kind)),
            ("target", s(target_of(subject))),
            ("decision", Value::Null),
            ("revision", s("revision")),
            ("claim", s("issue")),
            ("evidence", s("evidence")),
            ("limits", s("limits")),
        ]));
    }
    save(
        &Path::new(CURRENT).join("candidates.json"),
        &indented(&obj([("candidates", Value::Array(candidates))])),
    )?;
    let approved = Path::new("approved-packet.json");
    save(approved, &indented(&packet(&blind[2].0)))?;
    put(
        &mut auth,
        "admissions",
        obj([(blind[2].0.as_str(), pin(approved)?)]),
    )?;
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let mut pipeline = adopted_round(auth, &names)?;
    for (subject, kind, outcome) in blind
        .iter()
        .map(|(subject, kind, outcome)| (subject, *kind, *outcome))
        .chain([(&ordinary, "ordinary", "problem")])
    {
        saved_question(
            &pipeline,
            &format!("candidate-{subject}"),
            (
                if kind == "ordinary" {
                    "candidate"
                } else {
                    "pre-existing-admission"
                },
                target_of(subject),
                obj([("revision", s("revision")), ("subject", s(subject))]),
            ),
            &[
                ("recommender", outcome),
                ("inspector", outcome),
                ("assessor", outcome),
            ],
        )?;
    }
    save(Path::new("approved.json"), &indented(&pipeline.auth))?;
    put(
        &mut pipeline.state,
        "authorization",
        pin(Path::new("approved.json"))?,
    )?;
    put(
        &mut pipeline.state,
        "completed",
        Value::Array(STAGES.map(s).to_vec()),
    )?;
    pipeline.candidates()?;
    pipeline.digest_v4()?;
    pipeline.checkpoint()?;
    for (subject, _, outcome) in &blind {
        owner_answer(&pipeline, &format!("candidate-{subject}"), outcome)?;
    }
    save(Path::new("first"), "")?;
    Ok(Round {
        pipeline,
        blind,
        ordinary,
    })
}

fn reviewed_digest() -> R<String> {
    digest(Path::new("docs/research/fixture/digest.json"))
}

fn decision_on(subject: &str) -> R<Option<Value>> {
    let root = Path::new(CURRENT);
    let candidates = read_json(&root.join("candidates.json"))?;
    let candidate = list(&candidates, "candidates")?
        .iter()
        .find(|row| text(row, "id") == Ok(subject))
        .unwrap();
    let Some(id) = optional(candidate, "decision") else {
        return Ok(None);
    };
    let decisions = read_json(&root.join("adjudications.json"))?;
    let found: Vec<_> = list(&decisions, "decisions")?
        .iter()
        .filter(|row| field(row, "id").is_ok_and(|v| v.py_eq(id)))
        .collect();
    assert_eq!(found.len(), 1);
    Ok(Some(found[0].clone()))
}

fn problems(key: &str) -> R<Vec<String>> {
    let references = read_json(&Path::new(CURRENT).join("references.json"))?;
    optional(&list(&references, "targets")?[0], key)
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(|row| text(row, "id").map(str::to_owned))
        .collect()
}

fn resume(pipeline: &Pipeline) -> R<()> {
    execute(
        Command::Resume {
            dir: pipeline.dir.clone(),
        },
        pipeline.executable.clone(),
    )
}

#[test]
fn ratification_files_the_owner_answers_on_candidates() -> R<()> {
    if !isolated("answers::ratification_files_the_owner_answers_on_candidates")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let filed = [
        ("eligibility", "refuted"),
        ("eligibility", "eligible"),
        ("pre-existing-admission", "admitted"),
        ("pre-existing-admission", "not-admitted"),
    ];
    for ((subject, _, answer), (dimension, outcome)) in blind.iter().zip(filed) {
        let decision = decision_on(subject)?.ok_or(format!("{subject} was not filed"))?;
        let after = pipeline
            .round()?
            .join(format!("rulings/candidate-{subject}.after.json"));
        assert_eq!(text(&decision, "settled_by")?, "owner");
        assert_eq!(text(&decision, "dimension")?, dimension);
        assert_eq!(text(&decision, "outcome")?, outcome);
        assert!(field(&decision, "receipt")?.py_eq(&pin(&after)?));
        assert_eq!(text(&decision, "receipt_scope")?, format!("\"{answer}\""));
        assert!(read(&after)?.contains(text(&decision, "receipt_scope")?));
    }
    assert_eq!(problems("families")?, [blind[1].0.clone()]);
    assert_eq!(problems("pre_existing_problems")?, [blind[2].0.clone()]);
    assert!(decision_on(&blind[4].0)?.is_none());
    assert!(decision_on(&ordinary)?.is_none());
    let mut pending = [&blind[4].0, &ordinary].map(|id| format!("candidate-{id}"));
    pending.sort();
    assert_eq!(
        list(&pipeline.state, "pending")?
            .iter()
            .map(Value::py_str)
            .collect::<Vec<_>>(),
        pending
    );
    Ok(())
}

#[test]
fn an_answer_after_ratification_is_filed_once() -> R<()> {
    if !isolated("answers::an_answer_after_ratification_is_filed_once")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let receipt = Path::new("docs/research/fixture/ratification.json");
    let saved = read(receipt)?;
    let calls = read(Path::new("calls"))?;
    resume(&pipeline)?;
    assert_eq!(read(Path::new("calls"))?, calls);

    let late = owner_answer(&pipeline, &format!("candidate-{ordinary}"), "problem")?;
    let missing = resume(&pipeline).unwrap_err();
    assert!(missing.contains("admission.json"), "{missing}");
    assert!(decision_on(&ordinary)?.is_none());
    supply(&ordinary)?;
    save(Path::new("refuse"), "")?;
    assert!(resume(&pipeline).is_err());
    io(fs::remove_file("refuse"))?;
    resume(&pipeline)?;
    let decision = decision_on(&ordinary)?.ok_or("not filed")?;
    assert!(field(&decision, "receipt")?.py_eq(&pin(&late)?));
    assert_eq!(text(&decision, "outcome")?, "eligible");
    assert_eq!(read(receipt)?, saved);
    let records = ["adjudications.json", "references.json", "candidates.json"]
        .map(|name| read(&Path::new(CURRENT).join(name)).unwrap());
    let regrades = read(Path::new("calls"))?.matches("regrade run").count();
    assert_eq!(regrades, 6);
    resume(&pipeline)?;
    assert_eq!(
        records,
        ["adjudications.json", "references.json", "candidates.json"]
            .map(|name| read(&Path::new(CURRENT).join(name)).unwrap())
    );
    assert_eq!(
        read(Path::new("calls"))?.matches("regrade run").count(),
        regrades
    );
    Ok(())
}

#[test]
fn a_label_answered_after_ratification_is_filed() -> R<()> {
    if !isolated("answers::a_label_answered_after_ratification_is_filed")? {
        return Ok(());
    }
    let mut auth = fixture()?;
    script("git", "echo grading/fixture");
    let (_, filing) = inspected_proposal("other-material")?;
    put(&mut auth, "bands", Value::Array(vec![filing.clone()]))?;
    let mut names = BTreeSet::from(["label-one".to_owned()]);
    for id in 0.. {
        names.insert(format!("candidate-{id}"));
        if !live::audit_calls("seed", &names).contains("label-one") {
            break;
        }
    }
    let roster: Vec<_> = names.iter().map(String::as_str).collect();
    let mut pipeline = adopted_round(auth, &roster)?;
    let mut candidates = Vec::new();
    for name in names.iter().filter(|name| *name != "label-one") {
        let subject = s(name.trim_start_matches("candidate-"));
        candidates.push(obj([
            ("id", subject.clone()),
            ("target", s("task")),
            ("decision", Value::Null),
            ("revision", s("revision")),
            ("claim", s("issue")),
            ("evidence", s("evidence")),
            ("limits", s("limits")),
        ]));
        let filing = obj([("revision", s("revision")), ("subject", subject)]);
        saved_question(
            &pipeline,
            name,
            ("candidate", "task", filing),
            &[
                ("recommender", "refuted"),
                ("inspector", "refuted"),
                ("assessor", "refuted"),
            ],
        )?;
        owner_answer(&pipeline, name, "refuted")?;
    }
    save(
        &Path::new(CURRENT).join("candidates.json"),
        &indented(&obj([("candidates", Value::Array(candidates))])),
    )?;
    saved_question(
        &pipeline,
        "label-one",
        ("band", "task", filing),
        &[
            ("recommender", "other-material"),
            ("inspector", "other-material"),
        ],
    )?;
    save(Path::new("approved.json"), &indented(&pipeline.auth))?;
    for (key, value) in [
        ("authorization", pin(Path::new("approved.json"))?),
        ("completed", Value::Array(STAGES.map(s).to_vec())),
    ] {
        put(&mut pipeline.state, key, value)?;
    }
    pipeline.candidates()?;
    pipeline.bands()?;
    pipeline.digest_v4()?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let label = || -> R<Value> {
        let decisions = read_json(&Path::new(CURRENT).join("adjudications.json"))?;
        Ok(list(&decisions, "decisions")?[1].clone())
    };
    assert_eq!(text(&label()?, "status")?, "proposed");
    for outcome in ["not-applicable", "unknown"] {
        owner_answer(&pipeline, "label-one", outcome)?;
        resume(&pipeline)?;
        assert_eq!(text(&label()?, "status")?, "proposed");
        let state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
        assert_eq!(list(&state, "pending")?[0].as_str(), Some("label-one"));
    }
    let after = owner_answer(&pipeline, "label-one", "other-material")?;
    for _ in 0..2 {
        resume(&pipeline)?;
        assert_eq!(text(&label()?, "status")?, "approved");
        assert!(field(&label()?, "receipt")?.py_eq(&pin(&after)?));
        let state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
        assert!(list(&state, "pending")?.is_empty());
    }
    Ok(())
}

#[test]
fn a_late_answer_needs_a_valid_record_and_a_known_duplicate() -> R<()> {
    if !isolated("answers::a_late_answer_needs_a_valid_record_and_a_known_duplicate")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let ruling = format!("candidate-{ordinary}");
    let after = owner_answer(&pipeline, &ruling, "refuted")?;
    let mut answer = read_json(&after)?;
    put(&mut answer, "miss", Value::Null)?;
    save(&after, &indented(&answer))?;
    let refused = resume(&pipeline).unwrap_err();
    assert!(refused.contains("`miss` must name its cause"), "{refused}");
    assert!(decision_on(&ordinary)?.is_none());

    owner_answer(&pipeline, &ruling, "duplicate")?;
    let mut answer = read_json(&after)?;
    put(&mut answer, "same_fault_as", s("GT-unknown"))?;
    save(&after, &indented(&answer))?;
    resume(&pipeline)?;
    assert!(decision_on(&ordinary)?.is_none());
    let state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
    assert!(
        list(&state, "pending")?
            .iter()
            .any(|name| name.as_str() == Some(&ruling))
    );

    put(&mut answer, "same_fault_as", s(&blind[1].0))?;
    save(&after, &indented(&answer))?;
    resume(&pipeline)?;
    let decision = decision_on(&ordinary)?.ok_or("not filed")?;
    assert_eq!(text(&decision, "outcome")?, "eligible");
    assert!(text(&decision, "reason")?.contains(&format!("duplicate of {}", blind[1].0)));
    assert_eq!(problems("families")?, [blind[1].0.clone()]);
    Ok(())
}

#[test]
fn a_changed_receipt_files_no_late_answer() -> R<()> {
    if !isolated("answers::a_changed_receipt_files_no_late_answer")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    let ruling = format!("candidate-{ordinary}");
    let after = owner_answer(&pipeline, &ruling, "cannot-tell")?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let path = Path::new("docs/research/fixture/ratification.json");
    let mut receipt = read_json(path)?;
    rows(&mut receipt, "owner_answers")?
        .retain(|answer| text(answer, "path") != Ok(shown(&after).as_str()));
    save(path, &indented(&receipt))?;
    owner_answer(&pipeline, &ruling, "refuted")?;
    let refused = resume(&pipeline).unwrap_err();
    assert!(refused.contains("round.json pins"), "{refused}");
    assert!(decision_on(&ordinary)?.is_none());
    Ok(())
}

#[test]
fn an_answer_does_not_decide_a_changed_candidate() -> R<()> {
    if !isolated("answers::an_answer_does_not_decide_a_changed_candidate")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    owner_answer(&pipeline, &format!("candidate-{ordinary}"), "refuted")?;
    let path = Path::new(CURRENT).join("candidates.json");
    let asked = read_json(&path)?;
    for (key, value) in [
        ("revision", "later"),
        ("target", "another"),
        ("kind", "pre-existing-problem"),
    ] {
        let mut changed = asked.clone();
        let candidate = rows(&mut changed, "candidates")?
            .iter_mut()
            .find(|row| text(row, "id") == Ok(&ordinary))
            .unwrap();
        put(candidate, key, s(value))?;
        save(&path, &indented(&changed))?;
        let refused = resume(&pipeline).unwrap_err();
        assert!(refused.contains("changed since its question"), "{refused}");
        assert!(decision_on(&ordinary)?.is_none());
    }
    save(&path, &indented(&asked))?;
    resume(&pipeline)?;
    assert!(decision_on(&ordinary)?.is_some());
    Ok(())
}

#[test]
fn a_duplicate_waits_for_its_problem_to_be_approved() -> R<()> {
    if !isolated("answers::a_duplicate_waits_for_its_problem_to_be_approved")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    let family = |state: &str| -> R<()> {
        let path = Path::new(CURRENT).join("references.json");
        let mut references = read_json(&path)?;
        let families = rows(&mut rows(&mut references, "targets")?[0], "families")?;
        families.retain(|row| text(row, "id") != Ok("GT-open"));
        families.push(obj([
            ("id", s("GT-open")),
            ("eligibility", obj([("state", s(state))])),
        ]));
        save(&path, &indented(&references))
    };
    let duplicate = |subject: &str| -> R<()> {
        let after = owner_answer(&pipeline, &format!("candidate-{subject}"), "duplicate")?;
        let mut answer = read_json(&after)?;
        put(&mut answer, "same_fault_as", s("GT-open"))?;
        save(&after, &indented(&answer))
    };
    family("pending")?;
    duplicate(&blind[0].0)?;
    duplicate(&ordinary)?;
    let late = pipeline
        .round()?
        .join(format!("rulings/candidate-{ordinary}.after.json"));
    let answer = read(&late)?;
    io(fs::remove_file(&late))?;
    let refused = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(refused.contains("no approved problem"), "{refused}");
    assert!(!pipeline.round()?.join("ratification.json").exists());

    owner_answer(&pipeline, &format!("candidate-{}", blind[0].0), "refuted")?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    save(&late, &answer)?;
    resume(&pipeline)?;
    assert!(decision_on(&ordinary)?.is_none());
    family("approved")?;
    resume(&pipeline)?;
    assert!(decision_on(&ordinary)?.is_some());
    Ok(())
}

#[test]
fn a_duplicate_can_name_a_problem_the_same_ratification_admits() -> R<()> {
    if !isolated("answers::a_duplicate_can_name_a_problem_the_same_ratification_admits")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ..
    } = round()?;
    let (duplicate, problem) = (&blind[0].0, &blind[1].0);
    assert!(duplicate < problem);
    supply(problem)?;
    let after = owner_answer(&pipeline, &format!("candidate-{duplicate}"), "duplicate")?;
    let mut answer = read_json(&after)?;
    put(&mut answer, "same_fault_as", s("GT-unknown"))?;
    save(&after, &indented(&answer))?;
    let refused = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(refused.contains("no approved problem"), "{refused}");
    assert!(!pipeline.round()?.join("ratification.json").exists());

    put(&mut answer, "same_fault_as", s(problem))?;
    save(&after, &indented(&answer))?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let decision = decision_on(duplicate)?.ok_or("not filed")?;
    assert_eq!(text(&decision, "outcome")?, "eligible");
    assert_eq!(problems("families")?, [problem.as_str()]);
    Ok(())
}

#[test]
fn an_interrupted_regrade_finishes_before_an_answer_on_another_target() -> R<()> {
    if !isolated("answers::an_interrupted_regrade_finishes_before_an_answer_on_another_target")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round_with_ordinary_on("another")?;
    io(fs::rename("tools", "other-tools"))?;
    script(
        "tools",
        r#"filed() { grep -c "\"target\": \"$1\"" bench/grading/current/adjudications.json || true; }
state() { if test "$(filed "$1")" = "$(cat "graded-$1" 2>/dev/null || echo 0)"; then echo current; else echo stale; fi; }
case "$1 $2" in
"methodology --out")
 if test -f interrupt && grep -q 'duplicate of' bench/grading/current/adjudications.json; then exit 9; fi
 echo '{"reviews":[],"batches":[{"target":"task","run":"runs/example","state":"'"$(state task)"'"},{"target":"another","run":"runs/other","state":"'"$(state another)"'"}]}' > "$3";;
"current-grading check")
 if test "$#" = 2 && test "$(state task) $(state another)" != "current current"; then echo 'grade fingerprint is stale'; exit 1; fi;;
"grade invalidate")
 for target in task another; do filed "$target" > "graded-$target"; done;;
"regrade run")
 for target in task another; do
  if grep -q "\"target\": \"$target\"" "$(dirname "$4")/source.json"; then filed "$target" > "graded-$target"; fi
 done
 echo "$*" >> calls
 mkdir -p "$6"
 echo '{"state":"mapped","outstandingReservations":0,"spentUpperUsd":2}' > "$6/status.json";;
*) exec ./other-tools "$@";;
esac"#,
    );
    let problem = &blind[1].0;
    supply(problem)?;
    let after = owner_answer(&pipeline, &format!("candidate-{}", blind[0].0), "duplicate")?;
    let mut answer = read_json(&after)?;
    put(&mut answer, "same_fault_as", s(problem))?;
    save(&after, &indented(&answer))?;
    save(Path::new("interrupt"), "")?;
    let stopped = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(stopped.contains("exit status: 9"), "{stopped}");
    assert!(decision_on(&blind[0].0)?.is_some());

    io(fs::remove_file("interrupt"))?;
    owner_answer(&pipeline, &format!("candidate-{ordinary}"), "problem")?;
    let packet_path = supply(&ordinary)?;
    let mut admission = packet(&ordinary);
    put(
        members(&mut admission)?.get_mut("impact").unwrap(),
        "target",
        s("another"),
    )?;
    save(&packet_path, &indented(&admission))?;
    pipeline.state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    assert!(decision_on(&ordinary)?.is_some());
    assert_eq!(read(Path::new("calls"))?.matches("regrade run").count(), 5);
    Ok(())
}

#[test]
fn an_answer_during_an_interrupted_ratification_keeps_the_receipt() -> R<()> {
    if !isolated("answers::an_answer_during_an_interrupted_ratification_keeps_the_receipt")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ordinary,
    } = round()?;
    supply(&blind[1].0)?;
    save(Path::new("refuse"), "")?;
    assert!(pipeline.ratify(&reviewed_digest()?, "yes").is_err());
    io(fs::remove_file("refuse"))?;
    let receipt = Path::new("docs/research/fixture/ratification.json");
    let saved = read(receipt)?;
    owner_answer(&pipeline, &format!("candidate-{ordinary}"), "problem")?;
    supply(&ordinary)?;
    pipeline.state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    assert_eq!(read(receipt)?, saved);
    for subject in [&blind[0].0, &ordinary] {
        assert!(decision_on(subject)?.is_some());
    }

    let changed = owner_answer(
        &pipeline,
        &format!("candidate-{}", blind[0].0),
        "suggestion",
    )?;
    let refused = pipeline.answer_filing(&changed).unwrap_err();
    assert!(refused.contains("changed after ratification"), "{refused}");
    Ok(())
}

#[test]
fn an_admission_packet_can_follow_the_outcome() -> R<()> {
    if !isolated("answers::an_admission_packet_can_follow_the_outcome")? {
        return Ok(());
    }
    let Round {
        mut pipeline,
        blind,
        ..
    } = round()?;
    let subject = &blind[1].0;
    let refused = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(
        refused.contains(&format!("cases/candidate-{subject}/admission.json")),
        "{refused}"
    );
    let round = pipeline.round()?;
    assert!(!round.join("ratification.json").exists());
    assert!(decision_on(&blind[0].0)?.is_none());

    let supplied = supply(subject)?;
    let mut wrong = packet(subject);
    put(&mut wrong, "family", obj([("id", s("another"))]))?;
    save(&supplied, &indented(&wrong))?;
    let refused = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(refused.contains("does not bind"), "{refused}");
    assert!(!round.join("ratification.json").exists());

    supply(subject)?;
    let conflicting = supply(&blind[2].0)?;
    let refused = pipeline.ratify(&reviewed_digest()?, "yes").unwrap_err();
    assert!(refused.contains("the authorization names"), "{refused}");
    assert!(!round.join("ratification.json").exists());
    io(fs::remove_file(conflicting))?;
    pipeline.ratify(&reviewed_digest()?, "yes")?;
    let record = round.join(format!("admissions/candidate-{subject}.json"));
    let saved = read_json(&record)?;
    assert!(field(&saved, "packet")?.py_eq(&pin(&supplied)?));
    let decision = decision_on(subject)?.unwrap();
    assert!(field(&saved, "decision")?.py_eq(field(&decision, "receipt")?));
    for expected in [pin(&record)?, pin(&supplied)?] {
        assert!(
            list(&decision, "evidence")?
                .iter()
                .any(|entry| entry.py_eq(&expected))
        );
    }
    Ok(())
}

#[test]
fn a_veto_can_admit_a_problem_with_a_supplied_packet() -> R<()> {
    if !isolated("answers::a_veto_can_admit_a_problem_with_a_supplied_packet")? {
        return Ok(());
    }
    let (mut pipeline, _, name) = provisional_round("task", "one")?;
    empty_references()?;
    let reason = "The write is lost.";
    let refused = pipeline.veto(&name, "problem", reason).unwrap_err();
    assert!(
        refused.contains(&format!("cases/{name}/admission.json")),
        "{refused}"
    );
    assert!(!pipeline.veto_path(&name)?.exists());
    let supplied = pipeline
        .round()?
        .join(format!("cases/{name}/admission.json"));
    save(&supplied, &indented(&packet("two")))?;
    save(Path::new("refuse"), "")?;
    assert!(pipeline.veto(&name, "problem", reason).is_err());
    let mut corrected = packet("two");
    put(
        &mut corrected,
        "family",
        obj([("id", s("two")), ("title", s("Corrected"))]),
    )?;
    save(&supplied, &indented(&corrected))?;
    io(fs::remove_file("refuse"))?;
    for _ in 0..2 {
        pipeline.veto(&name, "problem", reason)?;
        assert_eq!(problems("families")?, ["two"]);
        let decision = decision_on("two")?.unwrap();
        assert_eq!(text(&decision, "outcome")?, "eligible");
        assert!(
            list(&decision, "evidence")?
                .iter()
                .any(|entry| entry.py_eq(&pin(&supplied).unwrap()))
        );
    }
    Ok(())
}
