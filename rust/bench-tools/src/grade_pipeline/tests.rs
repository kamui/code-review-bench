use super::*;
use std::os::unix::fs::PermissionsExt;

const AUDIT_SAMPLE: &str = r#"{"units":[{"id":"private/att-001#c1","target":"task","subject":"c1","first":{"result":"unsupported"}}]}"#;

fn script(path: &str, body: &str) {
    io(fs::write(path, format!("#!/bin/sh\nset -eu\n{body}"))).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}
fn json(raw: &str) -> Value {
    crate::pyjson::loads(raw, crate::pyjson::Duplicates::Refuse).unwrap()
}
fn fixture() -> R<Value> {
    fixture_opened("2026-12-12")
}

fn fixture_opened(opened: &str) -> R<Value> {
    save(
        Path::new("docs/decision-evidence.md"),
        "evidence instructions",
    )?;
    script(
        "bun",
        r#"echo "$*" >> calls
case "$2" in scorecard) echo "$4";; esac"#,
    );
    script(
        "tools",
        &r#"echo "$*" >> calls
case "$1 $2" in
"claims inventory") echo '[]';;
"methodology --out")
 state=missing
 if test -f first; then state=stale; fi
 echo '{"reviews":[],"batches":[{"target":"task","run":"runs/example","state":"'"$state"'"},{"target":"another","run":"runs/other","state":"missing"}]}' > "$3";;
"regrade run")
 test "$8" = 4
 mkdir -p "$6"
 echo '{"state":"mapped","outstandingReservations":0,"spentUpperUsd":2}' > "$6/status.json"
 if ! test -f first; then touch first; exit 4; fi;;
"calibration queue")
 if test "$#" -gt 2; then echo '{"proposed":true}'; else echo '{}'; fi;;
"calibration check")
 if test -f refuse && test "$#" -gt 2; then
   test "$3" = --proposed
   test "$(cat "$4/decision-queue.json")" = '{"proposed":true}'
   case "$(cat "$4/candidates.json")" in *AD-one-eligibility*) ;; *) exit 2;; esac
   echo 'invalid proposed calibration'
   exit 1
 fi;;
"ruling precedents") echo 'earlier rulings' > "$8";;
"ruling route") case "$3" in
 *candidate-one*) echo 'SETTLE under policy v3, on agreement';;
 *) printf 'ASK\n%s\nexact case file\n' "$3";;
 esac;;
"ruling summary") echo '[read] candidate-one';;
"evaluator-audit draw") mkdir -p bench/grading/current/audit/seed
 printf '%s' '@SAMPLE@' > bench/grading/current/audit/seed/sample.json;;
"evaluator-audit second-pass")
 case "$3" in
 plan) touch plan;;
 preflight) touch preflight;;
 authorize) touch approved;;
 status) echo '{"saved":1,"planned":1,"unsettled":[],"spentUpperUsd":1}';;
 esac;;
"evaluator-audit compare")
 sample=bench/grading/current/audit/seed/sample.json
 echo '{"sample":{"path":"'"$sample"'","sha256":"@DIGEST@"},"units":[{"id":"private/att-001#c1","unit":"claim","agreement":false,"strata":["some"],"first":{"result":"unsupported"},"second":{"result":"refuted"}}]}' > bench/grading/current/audit/seed/comparison.json;;
esac"#
            .replace("@SAMPLE@", AUDIT_SAMPLE)
            .replace("@DIGEST@", &crate::sha256::hex_digest(AUDIT_SAMPLE.as_bytes())),
    );
    script(
        "adapter",
        r#"test $# -eq 5
test "$HOME" = "$PWD/home"
test -f clean-context.json
test ! -e .git
input=$(cat)
case "$1" in
research) result='{"case":"neutral text","decision_evidence":{"no_pair":"Only the reported exit status is at issue.","refutation":{"premise":"The process failed","checked":"Ran the given command","fact":"It exited zero","source":"run.log","contradiction":"the reported exit status differs"}},"dossier":"saved evidence","summary":{"kind":"candidate","group":"N1","recommendation":"refuted"}}';;
*) test "$input" = "instructions

instructions

earlier rulings


neutral text

No pair: Only the reported exit status is at issue.
What checked fact rules out this exact claim in the situation the reviewer describes?
Claim requires: The process failed. Checked: Ran the given command. Established: It exited zero. Source: run.log.
These cannot both hold because the reported exit status differs"
result='{"outcome":"refuted","reason":"the test contradicts the claim"}';;
esac
echo '{"spentUpperUsd":0.25,"complete":true,"result":'"$result"'}'"#,
    );
    let mut auth = json(
        r#"{"approved":true,"round":"fixture","directory":".local/test","targets":["task"],"budgetCapUsd":10,"quotaStopPercent":90,"grader":{"model":"claude-opus-5-6","effort":"high"},"runtimes":{}}"#,
    );
    let mut parties = obj([]);
    for role in ["research", "recommender", "inspector", "assessor"] {
        put(
            &mut parties,
            role,
            obj([
                ("model", s(role)),
                ("family", s(role)),
                ("effort", s("high")),
                ("maxBudgetUsd", int(1)),
                ("executor", pin(Path::new("adapter"))?),
            ]),
        )?;
    }
    put(&mut auth, "parties", parties)?;
    save(Path::new("instructions"), "instructions")?;
    let p = pin(Path::new("instructions"))?;
    let rule = obj([("rule", p.clone()), ("brief", p.clone()), ("rulings", p)]);
    put(
        &mut auth,
        "rules",
        obj([
            ("candidate", rule.clone()),
            ("reconciliation", rule.clone()),
            ("pre-existing-admission", rule),
        ]),
    )?;
    save(
        Path::new("config"),
        r#"{"round":"seed","plan":"plan","authorization":{"preflight":"preflight","grader":{"cliVersion":"v"},"path":"approved"}}"#,
    )?;
    put(&mut auth, "audit", pin(Path::new("config"))?)?;
    let root = Path::new(CURRENT);
    save(&root.join("decision-queue.json"), "{}\n")?;
    save(&root.join("claims.json"), r#"{"claims":[]}"#)?;
    save(&root.join("audits.json"), r#"{"plan":{"seed":"seed"}}"#)?;
    save(&root.join("adjudications.json"), r#"{"decisions":[]}"#)?;
    let candidates = ["one", "two", "three"].map(|id| {
        let mut row = obj([
            ("id", s(id)),
            ("target", s("task")),
            ("decision", Value::Null),
            ("revision", s("revision")),
            ("claim", s("issue")),
            ("evidence", s("evidence")),
            ("limits", s("limits")),
        ]);
        if id != "one" {
            put(
                &mut row,
                "kind",
                s(if id == "three" {
                    "pre-existing-problem"
                } else {
                    "ordinary"
                }),
            )
            .unwrap();
        }
        row
    });
    save(
        &root.join("candidates.json"),
        &indented(&obj([("candidates", Value::Array(candidates.to_vec()))])),
    )?;
    save(
        Path::new(POLICY),
        r#"{"receipt":{},"adoption_scope":"approved"}"#,
    )?;
    save(
        Path::new("docs/research/fixture/opening.json"),
        &indented(&obj([
            ("round", s("fixture")),
            ("policy", pin(Path::new(POLICY))?),
        ])),
    )?;
    save(
        Path::new("docs/research/fixture/rulings/round.json"),
        &indented(&obj([("opened", s(opened))])),
    )?;
    Ok(auth)
}

#[test]
fn neon_queue_preserves_quota_authorization_and_adjudication_budget() -> R<()> {
    if !isolated("neon_queue_preserves_quota_authorization_and_adjudication_budget")? {
        return Ok(());
    }
    let mut auth = fixture()?;
    let dir = PathBuf::from(".local/test");
    put(
        &mut auth,
        "grader",
        obj([("model", s("gemini-4-neon")), ("effort", s("high"))]),
    )?;
    assert!(validate(&auth, &dir).is_err());
    put(&mut auth, "budgetCapUsd", Value::Null)?;
    put(&mut auth, "adjudicationBudgetCapUsd", int(1))?;
    assert!(validate(&auth, &dir).is_err());
    put(&mut auth, "budgetPolicy", s("antigravity-unbounded"))?;
    validate(&auth, &dir)?;
    let authorization = PathBuf::from("approved.json");
    save(&authorization, &indented(&auth))?;
    let tool = io(Path::new("tools").canonicalize())?;
    let error = execute(
        Command::Run {
            dir: dir.clone(),
            authorization,
        },
        tool.clone(),
    )
    .unwrap_err();
    assert!(error.contains("exit status: 4"), "{error}");
    let queue = read_json(&dir.join("initial/authorization.pipeline.json"))?;
    assert_eq!(text(field(&queue, "grader")?, "model")?, "gemini-4-neon");
    assert!(crate::regrade::authorized_cap(&queue)?.is_none());
    let mut pipeline = Pipeline {
        state: read_json(&dir.join("pipeline-state.json"))?,
        dir,
        auth,
        executable: tool,
    };
    pipeline.queue("initial", false)?;
    pipeline.queue("initial", false)?;
    assert_eq!(
        Usd::of(field(&pipeline.state, "gradingListPriceUsd")?)?,
        Usd::ONE.times(2)
    );
    assert_eq!(pipeline.remaining()?, Usd::ONE);
    assert_eq!(live::subscription(&pipeline.state), "Gemini");
    Ok(())
}

fn astra_auth() -> R<Value> {
    let mut auth = fixture()?;
    for (name, value) in [
        (
            "grader",
            json(r#"{"model":"gpt-6.3-astra","effort":"high","cliVersion":"0.180.0"}"#),
        ),
        ("budgetCapUsd", Value::Null),
        ("budgetPolicy", s("codex-unbounded")),
        ("adjudicationBudgetCapUsd", int(1)),
    ] {
        put(&mut auth, name, value)?;
    }
    Ok(auth)
}

#[test]
fn astra_round_reports_chatgpt_usage_outside_the_adjudication_budget() -> R<()> {
    if !isolated("astra_round_reports_chatgpt_usage_outside_the_adjudication_budget")? {
        return Ok(());
    }
    let auth = astra_auth()?;
    let dir = PathBuf::from(".local/test");
    validate(&auth, &dir)?;
    for (name, value) in [
        ("budgetCapUsd", int(10)),
        ("budgetPolicy", Value::Null),
        ("budgetPolicy", s("antigravity-unbounded")),
        ("adjudicationBudgetCapUsd", int(0)),
        ("adjudicationBudgetCapUsd", Value::Null),
        ("quotaStopPercent", Value::Null),
        ("quotaStopPercent", int(96)),
        ("transientRetriesPerBatch", int(1)),
        ("maxTransientRetries", int(1)),
        (
            "grader",
            json(r#"{"model":"gpt-6.3-astra","effort":"medium","cliVersion":"0.180.0"}"#),
        ),
        (
            "grader",
            json(r#"{"model":"gpt-6.3-astra","effort":"high","cliVersion":"0.177.4"}"#),
        ),
        (
            "grader",
            json(r#"{"model":"gpt-6.3-astra","effort":"high"}"#),
        ),
        (
            "grader",
            json(r#"{"model":"gpt-6.1-sol","effort":"high","cliVersion":"0.180.0"}"#),
        ),
    ] {
        let mut bad = auth.clone();
        put(&mut bad, name, value.clone())?;
        assert!(validate(&bad, &dir).is_err(), "{name} {}", value.py_str());
    }
    let authorization = PathBuf::from("approved.json");
    save(&authorization, &indented(&auth))?;
    let tool = io(Path::new("tools").canonicalize())?;
    let error = execute(
        Command::Run {
            dir: dir.clone(),
            authorization,
        },
        tool.clone(),
    )
    .unwrap_err();
    assert!(error.contains("exit status: 4"), "{error}");
    let queue = dir.join("initial");
    let written =
        crate::regrade::authorize(Path::new("."), &queue.join("authorization.pipeline.json"))?;
    assert!(crate::regrade::pipeline_queue(
        Path::new("."),
        &io(queue.join("queue").canonicalize())?,
        &written
    )?);
    let state = read_json(&dir.join("pipeline-state.json"))?;
    assert_eq!(
        Usd::of(field(&state, "gradingListPriceUsd")?)?,
        Usd::default()
    );
    assert_eq!(Usd::of(field(&state, "spentUpperUsd")?)?, Usd::default());
    let mut pipeline = Pipeline {
        state,
        dir: dir.clone(),
        auth,
        executable: tool,
    };
    let status = queue.join("queue/status.json");
    let settled = read(&status)?;
    save(
        &status,
        r#"{"state":"mapped","outstandingReservations":1,"knownSpentUpperUsd":2,"spentUpperUsd":null}"#,
    )?;
    assert_eq!(
        pipeline.queue("initial", false),
        Err("queue has unfinished reservations or batches".into()),
    );
    assert_eq!(
        Usd::of(field(&pipeline.state, "gradingListPriceUsd")?)?,
        Usd::default()
    );
    save(&status, &settled)?;
    pipeline.queue("initial", false)?;
    pipeline.queue("initial", false)?;
    assert_eq!(pipeline.remaining()?, Usd::ONE);
    pipeline.charge("answer", Usd::ONE, 0)?;
    assert_eq!(pipeline.remaining()?, Usd::default());
    save(&dir.join("after.md"), "")?;
    pipeline.report()?;
    let report = read(&dir.join("digest.md"))?;
    assert!(report.contains("1 batches, upper spend $1"), "{report}");
    assert!(
        report.contains("ChatGPT subscription usage at list price $2."),
        "{report}"
    );
    Ok(())
}

#[test]
fn a_new_round_needs_graders_of_two_families() -> R<()> {
    if !isolated("a_new_round_needs_graders_of_two_families")? {
        return Ok(());
    }
    let dir = PathBuf::from(".local/test");
    let astra = astra_auth()?;
    let claude = fixture()?;
    let tool = io(Path::new("tools").canonicalize())?;
    let audited = |auth: &Value, second: &str| -> R<Value> {
        save(
            Path::new("second"),
            &format!(r#"{{"round":"seed","grader":{{"client":"x","model":"{second}"}}}}"#),
        )?;
        let mut auth = auth.clone();
        put(&mut auth, "audit", pin(Path::new("second"))?)?;
        Ok(auth)
    };
    for (first, second, allowed) in [
        (&astra, "claude-opus-5-6", true),
        (&astra, "gpt-6.3-astra", false),
        (&astra, "gpt-6.1-sol", false),
        (&astra, "openrouter/openai/GPT-6.3", false),
        (&claude, "claude-opus-5-6", false),
        (&claude, "claude-sonnet-5-5", false),
        (&claude, "gpt-6.3-astra", true),
        (&claude, "openrouter/z-ai/glm-5.3-flash", true),
    ] {
        let auth = audited(first, second)?;
        assert_eq!(check_audit_graders(&auth).is_ok(), allowed, "{second}");
        validate(&auth, &dir)?;
    }
    for (named, extra, allowed) in [
        ("gpt-6.3-astra", "", true),
        ("claude-opus-5-5", "", false),
        (
            "claude-opus-5-5",
            r#","historicalCostBaseline":false"#,
            false,
        ),
        ("claude-opus-5-5", r#","historicalCostBaseline":true"#, true),
    ] {
        save(
            Path::new("baseline"),
            &format!(
                r#"{{"round":"seed","firstGrader":"{named}","grader":{{"model":"claude-opus-5-6"}}{extra}}}"#
            ),
        )?;
        let mut auth = astra.clone();
        put(&mut auth, "audit", pin(Path::new("baseline"))?)?;
        let checked = check_audit_graders(&auth);
        assert_eq!(checked.is_ok(), allowed, "{named}{extra}: {checked:?}");
        validate(&auth, &dir)?;
    }
    let same = audited(&claude, "claude-sonnet-5-5")?;
    let authorization = PathBuf::from("approved.json");
    save(&authorization, &indented(&same))?;
    let start = Command::Run {
        dir: dir.clone(),
        authorization: authorization.clone(),
    };
    let error = execute(start, tool.clone()).unwrap_err();
    assert!(error.contains("different model family"), "{error}");
    assert!(!dir.exists());

    let state = obj([
        ("authorization", pin(&authorization)?),
        ("stage", s("complete")),
        (
            "completed",
            Value::Array(STAGES.into_iter().map(s).collect()),
        ),
        ("spentUpperUsd", int(0)),
    ]);
    save(&dir.join("pipeline-state.json"), &indented(&state))?;
    execute(Command::Status { dir: dir.clone() }, tool.clone())?;
    execute(Command::Resume { dir }, tool)
}

#[test]
fn unattended_pipeline() -> R<()> {
    if !isolated("unattended_pipeline")? {
        return Ok(());
    }
    let auth = fixture_opened("2026-12-23")?;
    let dir = PathBuf::from(".local/test");
    let authorization = PathBuf::from("approved.json");
    save(&authorization, &indented(&auth))?;
    let tool = io(Path::new("tools").canonicalize())?;
    for (name, value) in [
        ("budgetCapUsd", int(0)),
        ("quotaStopPercent", Value::Null),
        ("approved", Value::Bool(false)),
        (
            "grader",
            obj([("model", s("claude-opus-5-5")), ("effort", s("high"))]),
        ),
        (
            "grader",
            obj([("model", s("claude-opus-5-6")), ("effort", s("medium"))]),
        ),
    ] {
        let mut bad = auth.clone();
        put(&mut bad, name, value)?;
        assert!(validate(&bad, &dir).is_err());
    }
    let mut bad = auth.clone();
    let persons = members(&mut bad)?.get_mut("parties").unwrap();
    let party = members(persons)?.get_mut("assessor").unwrap();
    put(party, "family", s("Recommender"))?;
    assert!(validate(&bad, &dir).is_err());
    let resume = || execute(Command::Resume { dir: dir.clone() }, tool.clone());
    let error = execute(
        Command::Run {
            dir: dir.clone(),
            authorization,
        },
        tool.clone(),
    )
    .unwrap_err();
    assert!(error.contains("exit status: 4"), "{error}");
    let current = Path::new(CURRENT);
    let originals = [
        "candidates.json",
        "adjudications.json",
        "decision-queue.json",
    ]
    .map(|name| (current.join(name), fs::read(current.join(name)).unwrap()));
    save(Path::new("refuse"), "")?;
    let error = resume().unwrap_err();
    assert!(error.contains("invalid proposed calibration"), "{error}");
    assert!(!dir.join("publishing.json").exists());
    for (path, original) in originals {
        assert_eq!(io(fs::read(path))?, original);
    }
    io(fs::remove_file("refuse"))?;
    resume()?;
    for (id, kind) in [("one", "candidate"), ("three", "pre-existing-admission")] {
        let before = read_json(
            &Path::new("docs/research/fixture/rulings").join(format!("candidate-{id}.before.json")),
        )?;
        assert_eq!(text(&before, "decision_type")?, kind);
    }
    let inbox = read(&dir.join("owner-inbox.md"))?;
    assert_eq!(inbox.matches("ASK\n").count(), 2);
    assert_eq!(inbox.matches("exact case file").count(), 2);
    assert!(read(&dir.join("digest.md"))?.contains("[read] candidate-one"));
    resume()?;
    assert_eq!(read(&dir.join("owner-inbox.md"))?, inbox);
    let candidates = Path::new(CURRENT).join("candidates.json");
    let mut doc = read_json(&candidates)?;
    let items = rows(&mut doc, "candidates")?;
    assert_eq!(text(&items[0], "decision")?, "AD-one-eligibility");
    for row in &mut items[1..] {
        put(row, "decision", s("owner"))?
    }
    save(&candidates, &indented(&doc))?;
    resume()?;
    assert!(!read(Path::new("calls"))?.contains("second-pass launch"));
    for id in ["two", "three"] {
        save(
            &Path::new("docs/research/fixture/rulings").join(format!("candidate-{id}.after.json")),
            r#"{"settled_by":"owner"}"#,
        )?;
    }
    let mut pending = doc.clone();
    rows(&mut pending, "candidates")?.push(json(
        r#"{"target":"outside","kind":"pre-existing-problem","decision":null}"#,
    ));
    save(&candidates, &indented(&pending))?;
    let sample = current.join("audit/seed/sample.json");
    save(&sample, AUDIT_SAMPLE)?;
    assert!(resume().unwrap_err().contains("pending pre-existing"));
    assert!(!read(Path::new("calls"))?.contains("second-pass"));
    save(&candidates, &indented(&doc))?;
    io(fs::remove_file(sample))?;
    resume()?;
    assert!(!read(Path::new("calls"))?.contains("evaluator-audit conclude"));
    assert!(read(&dir.join("owner-inbox.md"))?.contains("reconciliation-00000"));
    save(
        Path::new("docs/research/fixture/rulings/reconciliation-00000.after.json"),
        r#"{"settled_by":"owner","outcome":"first-correct"}"#,
    )?;
    save(&current.join("audit/seed/conclusion.json"), "{}")?;
    save(
        &current.join("audits.json"),
        r#"{"plan":{"seed":"seed"},"state":"unassessed"}"#,
    )?;
    resume()?;
    let calls = read(Path::new("calls"))?;
    assert_eq!(calls.matches("regrade run").count(), 2);
    assert_eq!(calls.matches("grade invalidate").count(), 1);
    assert_eq!(calls.matches("second-pass launch").count(), 1);
    assert!(calls.contains("evaluator-audit conclude"));
    let state = read_json(&dir.join("pipeline-state.json"))?;
    assert_eq!(list(&state, "completed")?.len(), 7);
    assert_eq!(
        Usd::of(field(&state, "spentUpperUsd")?)?,
        Usd::of(&Value::Float(7.5))?
    );
    let derived = read_json(&dir.join("invalidated/authorization.pipeline.json"))?;
    assert_eq!(
        Usd::of(field(&derived, "budgetCapUsd")?)?,
        Usd::of(&int(5))?
    );
    resume()?;
    assert_eq!(read(Path::new("calls"))?, calls);
    let ratify = Command::Ratify {
        dir: dir.clone(),
        digest: "digest".into(),
        answer: "yes".into(),
    };
    assert!(execute(ratify, tool).unwrap_err().contains("v4 round"));
    assert!(read_json(&dir.join("pipeline-state.json"))?.py_eq(&state));
    Ok(())
}

fn isolated(test: &str) -> R<bool> {
    if std::env::var_os("PIPELINE_TEST_CHILD").is_none() {
        let tmp = io(std::env::temp_dir().canonicalize())?.join(clean_context::uuid4()?);
        io(fs::create_dir(&tmp))?;
        let status = io(Process::new(io(std::env::current_exe())?)
            .current_dir(&tmp)
            .env("PIPELINE_TEST_CHILD", "1")
            .env("TMPDIR", &tmp)
            .env("PATH", format!("{}:/usr/bin:/bin", shown(&tmp)))
            .args([
                "--exact",
                &format!("grade_pipeline::tests::{test}"),
                "--nocapture",
            ])
            .status())?;
        io(fs::remove_dir_all(tmp))?;
        assert!(status.success());
        return Ok(false);
    }
    assert_eq!(io(std::env::current_dir())?, std::env::temp_dir());
    assert!(io(fs::read_dir("."))?.next().is_none());
    Ok(true)
}

fn provisional_round(target: &str, subject: &str) -> R<(Pipeline, String, String)> {
    provisional_round_at(target, subject, &s("revision"))
}

fn provisional_round_at(
    target: &str,
    subject: &str,
    revision: &Value,
) -> R<(Pipeline, String, String)> {
    let mut auth = fixture()?;
    put(&mut auth, "targets", Value::Array(vec![s(target)]))?;
    let root = Path::new("docs/research/fixture");
    let names: BTreeSet<_> = (0..13).map(|i| format!("case-{i:02}")).collect();
    let blind = live::audit_calls("seed", &names);
    let mut ordinary = names.difference(&blind);
    let first = ordinary.next().unwrap();
    let second = ordinary.next().unwrap();
    let owner = ordinary.next().unwrap();
    let opening = root.join("opening.json");
    save(
        &opening,
        &indented(&obj([
            ("round", s("fixture")),
            ("closed_rounds", Value::Array(vec![])),
            ("seed", s("seed")),
            ("rulings", Value::Array(names.iter().map(s).collect())),
        ])),
    )?;
    put(&mut auth, "opening", pin(&opening)?)?;
    let mut pipeline = Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: json(
            r#"{"stage":"awaiting-ratification","spentUpperUsd":0,"pending":[],"batches":0}"#,
        ),
    };
    for name in &names {
        let path = root.join(format!("rulings/{name}.before.json"));
        let case = root.join(format!("cases/{name}/case.md"));
        save(&case, "Neutral case.")?;
        let subject = if name == first { subject } else { "two" };
        let pick = if blind.contains(name) {
            "secret-pick"
        } else if name == first {
            "problem"
        } else {
            "suggestion"
        };
        let mut before = obj([
            ("ruling", s(name)),
            ("case", pin(&case)?),
            ("round_opening", pin(&opening)?),
            ("decision_type", s("candidate")),
            ("target", s(target)),
            (
                "filing",
                obj([("subject", s(subject)), ("revision", revision.clone())]),
            ),
            (
                "answers",
                Value::Array(vec![obj([
                    ("by", s("recommender")),
                    ("reason", s("rule")),
                    ("outcome", s(pick)),
                    ("rule_gap", s("needs evidence")),
                ])]),
            ),
        ]);
        if name == first {
            let proof = root.join(format!("cases/{name}/proof.md"));
            save(&proof, "Trace from the changed line.")?;
            put(
                &mut before,
                "proof",
                obj([("kind", s("code-trace")), ("source", pin(&proof)?)]),
            )?;
        }
        save(&path, &indented(&before))?;
        let mut row = obj([
            ("name", s(name)),
            ("type", s("candidate")),
            ("target", s(target)),
            ("before", pin(&path)?),
            ("case", s(shown(&case))),
            ("reason", s("rule")),
            ("full", Value::Bool(false)),
        ]);
        if blind.contains(name) || name == owner {
            put(
                &mut row,
                "tier",
                s(if name == owner { "owner" } else { "blind" }),
            )?;
        } else {
            let tier = if name == first {
                "new-problem"
            } else {
                "unanimous"
            };
            let outcome = if name == first {
                "problem"
            } else {
                "suggestion"
            };
            let after = path.with_file_name(format!("{name}.after.json"));
            save(
                &after,
                &indented(&obj([
                    ("before", pin(&path)?),
                    ("ruling", s(name)),
                    ("tier", s(tier)),
                    ("outcome", s(outcome)),
                    ("settled_by", s("agents")),
                    ("state", s("provisional")),
                ])),
            )?;
            put(&mut row, "after", pin(&after)?)?;
            put(&mut row, "tier", s(tier))?;
            put(&mut row, "full", Value::Bool(name == first))?;
            put(&mut row, "outcome", s(outcome))?;
        }
        save(&root.join(format!("digest/{name}.json")), &indented(&row))?;
    }
    pipeline.digest_v4()?;
    Ok((pipeline, first.clone(), second.clone()))
}

#[test]
fn v4_empty_roster_distinguishes_grading_from_adjudication() -> R<()> {
    if !isolated("v4_empty_roster_distinguishes_grading_from_adjudication")? {
        return Ok(());
    }
    let mut auth = fixture()?;
    let root = Path::new("docs/research/fixture");
    let opening = root.join("opening.json");
    save(
        &opening,
        r#"{"round":"fixture","closed_rounds":[],"seed":"seed","rulings":[]}"#,
    )?;
    put(&mut auth, "opening", pin(&opening)?)?;
    let mut pipeline = Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: json(r#"{"stage":"awaiting-ratification","spentUpperUsd":0,"batches":16}"#),
    };
    pipeline.digest_v4()?;
    let report = read(&root.join("digest.md"))?;
    assert_eq!(report, read(&pipeline.dir.join("digest.md"))?);
    assert!(report.contains("16 batches"));
    assert_eq!(report.matches("\nNone.\n").count(), 4);
    assert_eq!(report.matches("| 0 |").count(), 6);
    assert!(report.contains("cannot measure adjudication automation"));
    assert!(report.contains("Owner ratification is still required"));
    assert!(!root.join("ratification.json").exists());
    put(
        &mut pipeline.state,
        "unregistered",
        json(r#"["candidate-late"]"#),
    )?;
    for (subscription, name) in [(None, "Gemini"), (Some("ChatGPT"), "ChatGPT")] {
        put(&mut pipeline.state, "gradingListPriceUsd", int(2))?;
        if let Some(subscription) = subscription {
            put(&mut pipeline.state, "gradingSubscription", s(subscription))?;
        }
        pipeline.digest_v4()?;
        let report = read(&root.join("digest.md"))?;
        let usage = format!("{name} subscription usage at list price $2.");
        assert!(report.contains(&usage), "{report}");
    }
    let report = read(&root.join("digest.md"))?;
    assert!(report.contains("candidate-late needs a new round"));
    assert!(report.contains("| Candidates outside the roster | 1 |"));
    assert!(report.contains("| Registered rulings | 0 |"));
    assert!(report.contains("## Owner queue\n\nNone."));
    let manifest = read_json(&root.join("digest.json"))?;
    assert!(list(&manifest, "entries")?.is_empty());
    assert!(list(&manifest, "read")?.is_empty());
    assert!(field(&manifest, "digest")?.py_eq(&pin(&root.join("digest.md"))?));
    Ok(())
}

#[test]
fn v4_digest_veto_and_regrade() -> R<()> {
    if !isolated("v4_digest_veto_and_regrade")? {
        return Ok(());
    }
    let (mut pipeline, first, second) = provisional_round("task", "one")?;
    let (first, second) = (first.as_str(), second.as_str());
    let root = Path::new("docs/research/fixture");
    let original = read(&root.join("digest.md"))?;
    assert!(original.contains("| Registered rulings | 13 |"));
    assert!(original.contains("| Agent settlements before vetoes | 7 |"));
    assert!(original.contains("| Owner questions | 1 |"));
    assert!(original.contains("| Blind audit calls | 5 |"));
    assert!(original.contains("| Vetoed settlements | 0 |"));
    assert!(!original.contains("secret-pick"));
    assert!(original.contains("needs evidence"));
    assert_eq!(
        original
            .split("## Blind audit calls")
            .nth(1)
            .unwrap()
            .split("## Sample")
            .next()
            .unwrap()
            .matches("- [")
            .count(),
        5
    );
    assert_eq!(
        original
            .split("## Sample")
            .nth(1)
            .unwrap()
            .split("## Counts")
            .next()
            .unwrap()
            .matches("- [")
            .count(),
        2
    );
    let after = root.join(format!("rulings/{first}.after.json"));
    let frozen = pin(&after)?;
    assert!(pipeline.veto(first, "problem", "unchanged").is_err());
    assert!(pipeline.ratify("wrong", "yes").is_err());
    save(Path::new("first"), "")?;
    save(Path::new("refuse"), "")?;
    let failure = pipeline
        .veto(first, "refuted", "The \"trace\" is wrong.")
        .unwrap_err();
    assert!(
        failure.contains("invalid proposed calibration"),
        "{failure}"
    );
    assert!(
        pipeline
            .veto(second, "refuted", "The change is safe.")
            .unwrap_err()
            .contains("interrupted veto")
    );
    assert!(
        pipeline
            .ratify("no", "answer")
            .unwrap_err()
            .contains("interrupted veto")
    );
    assert!(pipeline.digest_v4().is_err());
    assert_eq!(read(&root.join("digest.md"))?, original);
    io(fs::remove_file("refuse"))?;
    pipeline.state = read_json(&pipeline.dir.join("pipeline-state.json"))?;
    pipeline.veto(first, "refuted", "The \"trace\" is wrong.")?;
    pipeline.veto(first, "refuted", "The \"trace\" is wrong.")?;
    assert!(pipeline.veto(first, "suggestion", "different").is_err());
    assert!(pin(&after)?.py_eq(&frozen));
    let plan = read_json(&pipeline.dir.join(format!("veto-{first}/source.json")))?;
    assert_eq!(list(&plan, "batches")?.len(), 1);
    assert_eq!(text(&list(&plan, "batches")?[0], "target")?, "task");
    let calls = read(Path::new("calls"))?;
    assert_eq!(calls.matches("regrade run").count(), 1);
    assert_eq!(calls.matches("grade invalidate").count(), 1);
    assert!(calls.contains("current-grading check") && calls.contains("calibration check"));
    let decisions = read_json(&Path::new(CURRENT).join("adjudications.json"))?;
    let decision = &list(&decisions, "decisions")?[0];
    assert_eq!(text(decision, "settled_by")?, "owner");
    assert_eq!(text(decision, "outcome")?, "refuted");
    assert!(read(&pipeline.veto_path(first)?)?.contains(text(decision, "receipt_scope")?));
    pipeline.veto(second, "refuted", "The change is safe.")?;
    let report = read(&root.join("digest.md"))?;
    assert!(report.contains("candidate paused after 2 vetoes"));
    assert!(report.contains("| Agent settlements before vetoes | 7 |"));
    assert!(report.contains("| Vetoed settlements | 2 |"));
    assert!(report.contains("## Sample\n\nNone."));
    assert!(!report.contains("secret-pick"));
    assert_eq!(
        list(&read_json(&root.join("digest.json"))?, "read")?.len(),
        7
    );
    let hash = digest(&root.join("digest.json"))?;
    assert!(pipeline.ratify(&hash, "yes").is_err());
    assert!(!root.join("ratification.json").exists());
    save(&root.join("digest.md"), "tampered")?;
    assert!(
        pipeline
            .veto(second, "refuted", "The change is safe.")
            .is_err()
    );
    Ok(())
}

fn pre_existing_label() -> R<(Value, Value)> {
    let root = Path::new(CURRENT);
    let admission = Path::new("prior.after.json");
    save(admission, r#"{"settled_by":"agents","outcome":"admitted"}"#)?;
    let mut decisions = json(
        r#"{"decisions":[
        {"id":"admission","dimension":"pre-existing-admission","target":"task","subject":"one",
         "state":"ratified","status":"approved","revision":"head","authority":"human","settled_by":"agents","outcome":"admitted","reason":"Prior ruling."},
        {"id":"label","dimension":"impact","target":"task","subject":"one","boundary":"boundary","revision":"head",
         "status":"proposed","independent_checks":[{"checker":"original","independent_of":"reader","result":"refuted","reason":"Limited exposure."}]}
    ]}"#,
    );
    put(
        &mut rows(&mut decisions, "decisions")?[0],
        "settlement",
        pin(admission)?,
    )?;
    let mut filing =
        json(r#"{"subject":"one","candidate":"one","revision":"head","boundary":"boundary"}"#);
    put(&mut filing, "admission", pin(admission)?)?;
    let card = root.join("impact-cards/one.json");
    save(&card, "{}")?;
    put(&mut filing, "card", pin(&card)?)?;
    save(&root.join("adjudications.json"), &indented(&decisions))?;
    save(
        &root.join("references.json"),
        r#"{"targets":[{"target":"task","families":[],"control":{"status":"known-problems","reason":"Pre-existing"},
        "pre_existing_problems":[{"id":"one","admission":"admission","impact":{}}]}]}"#,
    )?;
    Ok((decisions, filing))
}

#[test]
fn ratify_a_blind_first_label() -> R<()> {
    if !isolated("ratify_a_blind_first_label")? {
        return Ok(());
    }
    ratify_serious_label("serious", "other-material")
}

#[test]
fn confirming_a_lower_band_does_not_confirm_serious() -> R<()> {
    if !isolated("confirming_a_lower_band_does_not_confirm_serious")? {
        return Ok(());
    }
    ratify_serious_label("other-material", "other-material")
}

#[test]
fn a_previous_boundary_cannot_confirm_a_serious_owner_answer() -> R<()> {
    if !isolated("a_previous_boundary_cannot_confirm_a_serious_owner_answer")? {
        return Ok(());
    }
    ratify_serious_label("other-material", "serious")
}

fn inspection_source(boundary: &str, outcome: &str, family: &str) -> R<Value> {
    let path = PathBuf::from(format!("{boundary}-{outcome}-{family}.before.json"));
    save(
        &path,
        &format!(
            r#"{{"decision_type":"band","target":"task","filing":{{"subject":"one","revision":"head","boundary":"{boundary}"}},
        "answers":[{{"by":"recommender","model":"reader","family":"A","blind":false}},
                   {{"by":"inspector","blind":true,"model":"original","family":"{family}","outcome":"{outcome}"}}]}}"#,
        ),
    )?;
    pin(&path)
}

#[test]
fn a_same_family_inspector_cannot_confirm_serious() -> R<()> {
    if !isolated("a_same_family_inspector_cannot_confirm_serious")? {
        return Ok(());
    }
    let (mut decisions, _) = inspected_proposal("serious")?;
    let source = inspection_source("boundary", "serious", "A")?;
    let before = read_json(&checked(Path::new("."), &source)?)?;
    let proposal = &mut rows(&mut decisions, "decisions")?[1];
    put(
        &mut rows(proposal, "independent_checks")?[0],
        "source",
        source,
    )?;
    let root = current_grading::Root::new(b".").unwrap();
    assert!(!current_grading::confirmed_serious(&root, proposal).unwrap());
    let failure = filing::check_owner_band(&before, "serious", &decisions).unwrap_err();
    assert!(failure.contains("independent confirmation"), "{failure}");
    Ok(())
}

fn inspected_proposal(outcome: &str) -> R<(Value, Value)> {
    let (mut decisions, filing) = pre_existing_label()?;
    let proposal = &mut rows(&mut decisions, "decisions")?[1];
    put(proposal, "outcome", s(outcome))?;
    let checks = rows(proposal, "independent_checks")?;
    put(&mut checks[0], "result", s("confirmed"))?;
    put(
        &mut checks[0],
        "source",
        inspection_source("old", "other-material", "B")?,
    )?;
    let mut recent = checks[0].clone();
    put(
        &mut recent,
        "source",
        inspection_source("boundary", "other-material", "B")?,
    )?;
    if outcome == "serious" {
        put(&mut recent, "result", s("refuted"))?;
    }
    checks.push(recent);
    save(
        &Path::new(CURRENT).join("adjudications.json"),
        &indented(&decisions),
    )?;
    Ok((decisions, filing))
}

fn adopted_round(mut auth: Value, rulings: &[&str]) -> R<Pipeline> {
    let name = text(&auth, "round")?.to_owned();
    let round = Path::new("docs/research").join(&name);
    save(
        Path::new(live::POLICY),
        include_str!("../../../../bench/grading/delegation.v4.json"),
    )?;
    save(
        Path::new("bench/grading/rulings/delegation.v4.md"),
        include_str!("../../../../bench/grading/rulings/delegation.v4.md"),
    )?;
    let opening = round.join("opening.json");
    let mut snapshot = json(r#"{"seed":"seed","closed_rounds":[]}"#);
    put(&mut snapshot, "round", s(&name))?;
    put(
        &mut snapshot,
        "rulings",
        Value::Array(rulings.iter().map(|name| s(*name)).collect()),
    )?;
    put(&mut snapshot, "source_commit", s("a".repeat(40)))?;
    put(&mut snapshot, "policy", pin(Path::new(live::POLICY))?)?;
    save(&opening, &indented(&snapshot))?;
    put(&mut auth, "opening", pin(&opening)?)?;
    let mut sheet = json(r#"{"opened":"2026-12-12","closed":false,"no_record":{}}"#);
    put(&mut sheet, "round", s(&name))?;
    put(&mut sheet, "opening", pin(&opening)?)?;
    save(&round.join("rulings/round.json"), &indented(&sheet))?;
    save(Path::new("index.json"), r#"{"rulings":{}}"#)?;
    Ok(Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: json(
            r#"{"stage":"awaiting-ratification","pending":[],"spentUpperUsd":0,"batches":0,"auditDeferred":"later"}"#,
        ),
    })
}

fn saved_question(
    pipeline: &Pipeline,
    name: &str,
    (kind, target, filing): (&str, &str, Value),
    answers: &[(&str, &str)],
) -> R<()> {
    let round = pipeline.round()?;
    let case_path = round.join(format!("cases/{name}/case.md"));
    save(&case_path, "Neutral case.")?;
    let subject = if kind == "reconciliation" {
        text(&filing, "unit")?
    } else {
        text(&filing, "subject")?
    };
    save(
        &case_path.with_file_name("summary.json"),
        &format!(r#"[{{"kind":"candidate","group":"{subject}","recommendation":"refuted"}}]"#),
    )?;
    save(
        &case_path.with_file_name(format!("dossiers/{subject}.md")),
        "Saved evidence.",
    )?;
    let mut case = pin(&case_path)?;
    put(&mut case, "written_by", s("reader"))?;
    put(&mut case, "precedents", Value::Null)?;
    let mut before = json(
        r#"{"contract":2,"reconstructed":false,"clauses":null,
        "rulings":"index.json","reviews":null,"answers":[]}"#,
    );
    for (key, value) in [
        ("ruling", s(name)),
        ("decision_type", s(kind)),
        ("target", s(target)),
        ("group", s(subject)),
        ("round_opening", field(&pipeline.auth, "opening")?.clone()),
        ("filing", filing),
        ("case", case),
        ("rule", pin(&case_path)?),
        (
            "dossier",
            if kind == "candidate" {
                s(shown(&round.join(format!("cases/{name}"))))
            } else {
                Value::Null
            },
        ),
    ] {
        put(&mut before, key, value)?;
    }
    for (role, outcome) in answers {
        let mut answer = json(
            r#"{"effort":"high","written":"before-question","exposure":"case",
            "clauses":[],"conflict":null,"nearest":[],"confidence":"medium",
            "short_of_high":["no-precedent"],"would_settle":false,"rule_gap":null,"reason":"Permanent data loss."}"#,
        );
        for key in ["by", "family", "model"] {
            put(&mut answer, key, s(*role))?;
        }
        put(&mut answer, "outcome", s(*outcome))?;
        put(&mut answer, "blind", Value::Bool(*role != "recommender"))?;
        put(&mut answer, "brief", pin(&case_path)?)?;
        rows(&mut before, "answers")?.push(answer);
    }
    save(
        &round.join(format!("rulings/{name}.before.json")),
        &indented(&before),
    )
}

fn owner_answer(pipeline: &Pipeline, name: &str, outcome: &str) -> R<PathBuf> {
    let rulings = pipeline.round()?.join("rulings");
    let before = rulings.join(format!("{name}.before.json"));
    let after = rulings.join(format!("{name}.after.json"));
    let mut answer = json(
        r#"{"contract":2,"settled_by":"owner","policy":null,"asked":1,
        "by_default":false,"ground":null,"miss":null,"lesson":null}"#,
    );
    put(&mut answer, "ruling", s(name))?;
    put(&mut answer, "outcome", s(outcome))?;
    put(&mut answer, "before", pin(&before)?)?;
    let question = read_json(&before)?;
    if text(&list(&question, "answers")?[0], "outcome")? != outcome {
        put(
            &mut answer,
            "miss",
            json(r#"{"cause":"slip","note":"The recommender misread the case."}"#),
        )?;
    }
    save(&after, &indented(&answer))?;
    Ok(after)
}

fn ratify_serious_label(inspector: &str, proposed: &str) -> R<()> {
    let mut auth = fixture()?;
    let (decisions, filing) = inspected_proposal(proposed)?;
    let decision_path = Path::new(CURRENT).join("adjudications.json");
    put(&mut auth, "bands", Value::Array(vec![filing.clone()]))?;
    let mut pipeline = adopted_round(auth, &["label-one"])?;
    let round = Path::new("docs/research/fixture");
    saved_question(
        &pipeline,
        "label-one",
        ("band", "task", filing),
        &[("recommender", "serious"), ("inspector", inspector)],
    )?;
    pipeline.bands()?;
    pipeline.digest_v4()?;
    let digest = digest(&round.join("digest.json"))?;
    let entry = read_json(&round.join("digest/label-one.json"))?;
    assert_eq!(text(&entry, "tier")?, "blind");
    assert!(pipeline.ratify(&digest, "yes").is_err());
    assert!(!round.join("ratification.json").exists());
    let after = round.join("rulings/label-one.after.json");
    owner_answer(&pipeline, "label-one", "serious")?;
    let proposal = &list(&decisions, "decisions")?[1];
    let filing_error = pipeline.file_band(&after, Some(proposal)).unwrap_err();
    if inspector == "other-material" {
        assert!(
            filing_error.contains("independent confirmation"),
            "{filing_error}"
        );
        let failure = pipeline.ratify(&digest, "yes").unwrap_err();
        assert!(failure.contains("independent confirmation"), "{failure}");
        assert!(!round.join("ratification.json").exists());
        assert!(read_json(&decision_path)?.py_eq(&decisions));
        return Ok(());
    }
    pipeline.ratify(&digest, "yes")?;
    assert_eq!(text(&pipeline.state, "stage")?, "ratified");
    assert!(list(&pipeline.state, "pending")?.is_empty());
    let receipt = read_json(&round.join("ratification.json"))?;
    assert!(list(&receipt, "settled")?.is_empty());
    assert!(list(&receipt, "owner_answers")?[0].py_eq(&pin(&after)?));
    let saved = read_json(&decision_path)?;
    let label = &list(&saved, "decisions")?[1];
    assert_eq!(text(label, "settled_by")?, "owner");
    let root = current_grading::Root::new(b".").unwrap();
    assert!(current_grading::confirmed_serious(&root, label).unwrap());
    assert!(field(label, "receipt")?.py_eq(&pin(&after)?));
    assert!(read(&after)?.contains(text(label, "receipt_scope")?));
    assert_eq!(text(label, "outcome")?, "serious");
    assert_eq!(
        text(list(label, "independent_checks")?.last().unwrap(), "result")?,
        "confirmed"
    );
    Ok(())
}

#[test]
fn veto_to_serious_requires_confirmation_of_serious() -> R<()> {
    if !isolated("veto_to_serious_requires_confirmation_of_serious")? {
        return Ok(());
    }
    veto_to_serious("other-material")
}

#[test]
fn a_previous_boundary_cannot_confirm_a_veto_to_serious() -> R<()> {
    if !isolated("a_previous_boundary_cannot_confirm_a_veto_to_serious")? {
        return Ok(());
    }
    veto_to_serious("serious")
}

fn veto_to_serious(proposed: &str) -> R<()> {
    let (mut pipeline, _, name) = provisional_round("task", "one")?;
    let round = pipeline.round()?;
    let (decisions, filing) = inspected_proposal(proposed)?;
    let path = Path::new(CURRENT).join("adjudications.json");
    let before_path = round.join(format!("rulings/{name}.before.json"));
    let after_path = round.join(format!("rulings/{name}.after.json"));
    let entry_path = round.join(format!("digest/{name}.json"));
    let mut before = read_json(&before_path)?;
    put(&mut before, "decision_type", s("band"))?;
    put(&mut before, "filing", filing)?;
    put(
        &mut before,
        "answers",
        json(
            r#"[{"by":"recommender","model":"reader","outcome":"other-material","reason":"Limited exposure."},
                 {"by":"inspector","blind":true,"model":"inspector","outcome":"other-material","reason":"Limited exposure."}]"#,
        ),
    )?;
    save(&before_path, &indented(&before))?;
    let mut after = read_json(&after_path)?;
    let mut entry = read_json(&entry_path)?;
    for row in [&mut after, &mut entry] {
        put(row, "before", pin(&before_path)?)?;
        put(row, "outcome", s("other-material"))?;
    }
    save(&after_path, &indented(&after))?;
    put(&mut entry, "type", s("band"))?;
    put(&mut entry, "reason", s("Limited exposure."))?;
    put(&mut entry, "after", pin(&after_path)?)?;
    save(&entry_path, &indented(&entry))?;
    pipeline.digest_v4()?;
    pipeline.checkpoint()?;
    let checkpoint = pin(&pipeline.dir.join("pipeline-state.json"))?;
    let reason = "Permanent data loss.";
    let failure = pipeline.veto(&name, "serious", reason).unwrap_err();
    assert!(failure.contains("independent confirmation"), "{failure}");
    assert!(!pipeline.veto_path(&name)?.exists());
    assert!(optional(&pipeline.state, "applyingVeto").is_none());
    checked(Path::new("."), &checkpoint)?;
    assert!(read_json(&path)?.py_eq(&decisions));

    let mut confirmed = decisions.clone();
    let proposal = &mut rows(&mut confirmed, "decisions")?[1];
    put(proposal, "outcome", s("serious"))?;
    let checks = rows(proposal, "independent_checks")?;
    let mut supporting = checks[0].clone();
    put(&mut supporting, "reason", s(reason))?;
    put(
        &mut supporting,
        "source",
        inspection_source("boundary", "serious", "B")?,
    )?;
    checks.push(supporting);
    save(&path, &indented(&confirmed))?;
    pipeline.veto(&name, "serious", reason)?;
    let saved = read_json(&path)?;
    let label = &list(&saved, "decisions")?[1];
    assert_eq!(text(label, "outcome")?, "serious");
    let veto = pipeline.veto_path(&name)?;
    assert!(field(label, "receipt")?.py_eq(&pin(&veto)?));
    let root = current_grading::Root::new(b".").unwrap();
    assert!(current_grading::confirmed_serious(&root, label).unwrap());
    for key in ["target", "subject", "revision", "boundary"] {
        let mut changed = label.clone();
        put(&mut changed, key, s("different"))?;
        assert!(
            !current_grading::confirmed_serious(&root, &changed).unwrap(),
            "{key}"
        );
    }

    save(&path, &indented(&decisions))?;
    let failure = pipeline.file_band(&veto, None).unwrap_err();
    assert!(failure.contains("independent confirmation"), "{failure}");
    assert!(read_json(&path)?.py_eq(&decisions));
    Ok(())
}

#[test]
fn a_ratified_pre_existing_admission_can_be_labelled_or_vetoed() -> R<()> {
    if !isolated("a_ratified_pre_existing_admission_can_be_labelled_or_vetoed")? {
        return Ok(());
    }
    let (mut pipeline, name, _) = provisional_round("task", "one")?;
    let root = Path::new(CURRENT);
    let round = pipeline.round()?;
    let (decisions, filing) = pre_existing_label()?;
    let proposal = &list(&decisions, "decisions")?[1];
    let mut wrong = decisions.clone();
    put(
        &mut rows(&mut wrong, "decisions")?[0],
        "dimension",
        s("eligibility"),
    )?;
    assert!(pipeline.band_collection(&filing, proposal, &wrong).is_err());
    let auth = std::mem::replace(&mut pipeline.auth, obj([]));
    assert!(
        pipeline
            .band_collection(&filing, proposal, &decisions)
            .is_err()
    );
    pipeline.auth = auth;
    let mut before = json(
        r#"{"target":"task","answers":[{"by":"recommender","model":"reader"},{"blind":true,"model":"inspector","reason":"Evidence","outcome":"serious"}]}"#,
    );
    put(&mut before, "filing", filing)?;
    let record = round.join(format!("rulings/{name}.before.json"));
    save(&record, &indented(&before))?;
    let after = round.join(format!("rulings/{name}.after.json"));
    save(
        &after,
        &indented(&obj([
            ("ruling", s(&name)),
            ("before", pin(&record)?),
            ("settled_by", s("agents")),
            ("tier", s("unanimous")),
            ("outcome", s("serious")),
        ])),
    )?;
    let veto = pipeline.veto_path(&name)?;
    save(
        &veto,
        &indented(&obj([
            ("ruling", s(&name)),
            ("before", pin(&record)?),
            ("settlement", pin(&after)?),
            ("settled_by", s("owner")),
            ("outcome", s("other-material")),
            ("reason", s("Limited exposure.")),
        ])),
    )?;
    save(
        Path::new(live::POLICY),
        r#"{"receipt":{},"adoption_scope":"approved"}"#,
    )?;
    let references = root.join("references.json");
    let original = read(&references)?;
    for (path, expected, band, checker) in [
        (&veto, None, "other-material", "original"),
        (&after, Some(proposal), "serious", "inspector"),
    ] {
        save(&root.join("adjudications.json"), &indented(&decisions))?;
        save(&references, &original)?;
        if expected.is_some() {
            save(
                &round.join("ratification.json"),
                &indented(&obj([("settled", Value::Array(vec![pin(&after)?]))])),
            )?;
        }
        pipeline.file_band(path, expected)?;
        let catalog = read_json(&references)?;
        let task = &list(&catalog, "targets")?[0];
        assert!(list(task, "families")?.is_empty());
        let impact = field(&list(task, "pre_existing_problems")?[0], "impact")?;
        assert_eq!(text(impact, "band")?, band);
        assert_eq!(text(impact, "adjudication")?, "label");
        let saved = read_json(&root.join("adjudications.json"))?;
        let label = &list(&saved, "decisions")?[1];
        let checks = list(label, "independent_checks")?;
        assert!(checks[0].py_eq(&list(proposal, "independent_checks")?[0]));
        assert_eq!(text(checks.last().unwrap(), "checker")?, checker);
        assert_eq!(text(label, "outcome")?, band);
        let docs = current_grading::Documents {
            kinds: vec![
                ("adjudication", saved),
                ("reference", catalog),
                ("candidate", json(r#"{"candidates":[]}"#)),
                (
                    "audit",
                    json(
                        r#"{"plan":{"sample":{"state":"pending"},"tolerances":{"state":"pending"}},"state":"pending","reason":"Pending"}"#,
                    ),
                ),
            ],
            remedy_policy: None,
            redacted: Vec::new(),
        };
        let queue = crate::calibration::queue(&docs, &Default::default()).unwrap();
        let impact = field(&list(&queue, "pre_existing_problems")?[0], "impact")?;
        assert!(field(impact, "disagreement")?.truthy());
        let inspections = list(impact, "independent")?;
        assert_eq!(text(&inspections[0], "result")?, "refuted");
        assert_eq!(text(inspections.last().unwrap(), "checker")?, checker);
    }
    Ok(())
}

#[test]
fn label_changes_refresh_the_decision_queue_before_the_next_publication() -> R<()> {
    if !isolated("label_changes_refresh_the_decision_queue_before_the_next_publication")? {
        return Ok(());
    }
    let mut auth = fixture()?;
    put(
        &mut auth,
        "opening",
        pin(Path::new("docs/research/fixture/opening.json"))?,
    )?;
    let pipeline = Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: obj([]),
    };
    let root = Path::new(CURRENT);
    save(&root.join("references.json"), "{}")?;
    for band in ["serious", "other-material"] {
        save(&root.join("decision-queue.json"), "outdated")?;
        pipeline.publish(&[("references.json", &obj([("band", s(band))]))])?;
        assert_eq!(read(&root.join("decision-queue.json"))?, "{}\n");
    }
    assert_eq!(
        read(Path::new("calls"))?
            .matches("calibration queue\n")
            .count(),
        2
    );
    Ok(())
}

mod answers;
mod veto;

#[test]
fn resume_with_evidence_for_a_blind_duplicate() -> R<()> {
    if !isolated("resume_with_evidence_for_a_blind_duplicate")? {
        return Ok(());
    }
    let mut auth = fixture_opened("2026-12-23")?;
    script(
        "adapter",
        r#"case "$1" in
research) reply='{"case":"A retry drops an update.","decision_evidence":{"no_pair":"One lost update."},"summary":{"kind":"candidate","group":"N1","recommendation":"unproven"},"dossier":"Read the counter."}';;
inspector) reply='{"outcome":"duplicate","same_fault_as":"GT-1"}';;
*) reply='{"outcome":"unproven"}';;
esac
echo '{"complete":true,"spentUpperUsd":0.25,"result":'"$reply"'}'"#,
    );
    for role in ["research", "recommender", "inspector", "assessor"] {
        let parties = members(&mut auth)?.get_mut("parties").unwrap();
        put(
            members(parties)?.get_mut(role).unwrap(),
            "executor",
            pin(Path::new("adapter"))?,
        )?;
    }
    let mut pipeline = Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: json(r#"{"spentUpperUsd":0,"batches":0}"#),
    };
    let run = |p: &mut Pipeline| {
        p.prepare_case(
            adjudicate::Case {
                name: "retry".into(),
                kind: "candidate",
                target: "task",
                filing: obj([("subject", s("retry"))]),
                facts: s("Dropped update"),
            },
            &BTreeSet::new(),
        )
    };
    assert!(
        run(&mut pipeline)
            .unwrap_err()
            .contains("missing comparison with GT-1")
    );
    let folder = Path::new("docs/research/fixture/cases/retry");
    let original = pin(&folder.join("case.md"))?;
    let check = r#"{"answer":"yes","checked":"Read both branches","fact":"Same lost update","source":"counter:9"}"#;
    let evidence = format!(
        r#"{{"comparisons":[{{"finding":"Dropped retry","other_finding":"GT-1","causal_identity":{check},"invariant_identity":{check},"independent_fixability":{check}}}]}}"#
    );
    save(
        &folder.join("supplement.json"),
        &format!(
            r#"{{"case":"The retry loses the update described by GT-1.","written_by":"preparer","decision_evidence":{evidence}}}"#
        ),
    )?;
    let before = read_json(&run(&mut pipeline)?)?;
    let owner_case = field(&before, "case")?;
    assert!(field(owner_case, "first_answers_read")?.py_eq(&original));
    assert!(
        read(&checked(Path::new("."), owner_case)?)?.contains("Compare Dropped retry with GT-1")
    );
    assert_eq!(text(&list(&before, "answers")?[1], "outcome")?, "duplicate");
    assert_eq!(Usd::of(field(&pipeline.state, "spentUpperUsd")?)?, Usd::ONE);
    Ok(())
}

#[test]
fn pre_cutover_round_reuses_saved_requests_and_receipts() -> R<()> {
    if !isolated("pre_cutover_round_reuses_saved_requests_and_receipts")? {
        return Ok(());
    }
    let auth = fixture_opened("2026-12-22")?;
    let mut pipeline = Pipeline {
        dir: ".local/test".into(),
        executable: io(Path::new("tools").canonicalize())?,
        auth,
        state: json(r#"{"spentUpperUsd":0,"batches":0}"#),
    };
    for role in ["research", "recommender", "inspector", "assessor"] {
        let folder = pipeline.dir.join("sessions/retry").join(role);
        let request = folder.join("request.txt");
        let (input, result) = if role == "research" {
            (
                indented(&json(
                    r#"{"target":"task","decision_type":"candidate","facts":"Dropped update"}"#,
                )),
                json(
                    r#"{"case":"Dropped update","summary":{"kind":"candidate","group":"N1","recommendation":"unproven"},"dossier":"Read the counter."}"#,
                ),
            )
        } else {
            (
                "instructions\n\ninstructions\n\nearlier rulings\n\n\nDropped update".into(),
                json(r#"{"outcome":"unproven"}"#),
            )
        };
        save(&request, &input)?;
        let party = field(field(&pipeline.auth, "parties")?, role)?;
        save(
            &folder.join("reservation.json"),
            &indented(&obj([
                ("request", pin(&request)?),
                ("party", party.clone()),
            ])),
        )?;
        save(
            &folder.join("response.json"),
            &indented(&obj([
                ("result", result),
                ("complete", Value::Bool(true)),
                ("spentUpperUsd", json("0.25")),
            ])),
        )?;
    }
    let before = pipeline.prepare_case(
        adjudicate::Case {
            name: "retry".into(),
            kind: "candidate",
            target: "task",
            facts: s("Dropped update"),
            filing: obj([("subject", s("retry"))]),
        },
        &BTreeSet::new(),
    )?;
    let record = read_json(&before)?;
    assert!(optional(&record, "decision_evidence").is_none());
    assert_eq!(
        read(&checked(Path::new("."), field(&record, "case")?)?)?,
        "Dropped update"
    );
    assert_eq!(Usd::of(field(&pipeline.state, "spentUpperUsd")?)?, Usd::ONE);
    Ok(())
}
