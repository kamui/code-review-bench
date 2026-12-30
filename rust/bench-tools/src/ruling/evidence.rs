//! The neutral evidence shared by the parties and the owner on one decision.
use super::Repo;
use crate::pyjson::Value;
use crate::pyvalue::{self, Py, item};

pub(crate) fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key)
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    field(value, key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("decision_evidence needs nonblank `{key}`"))
}

pub fn render(evidence: &Value) -> Result<String, String> {
    let mut lines = Vec::new();
    match (field(evidence, "comparisons"), field(evidence, "no_pair")) {
        (None, Some(_)) => lines.push(format!("No pair: {}", text(evidence, "no_pair")?)),
        (Some(Value::Array(pairs)), None) if !pairs.is_empty() => {
            for pair in pairs {
                let left = text(pair, "finding")?;
                let right = text(pair, "other_finding")?;
                if left.trim() == right.trim() {
                    return Err("a comparison needs two distinct findings".into());
                }
                lines.push(format!("Compare {left} with {right}"));
                for (key, label) in [
                    ("causal_identity", "Causal identity"),
                    ("invariant_identity", "Invariant identity"),
                    ("independent_fixability", "Independent fixability"),
                ] {
                    let check = field(pair, key).ok_or_else(|| format!("missing {key}"))?;
                    let answer = text(check, "answer")?;
                    if !matches!(answer, "yes" | "no" | "partial") {
                        return Err(format!("{key} answer must be yes, no or partial"));
                    }
                    lines.push(format!(
                        "{label}: {answer}. Checked: {}. Established: {}. Source: {}.",
                        text(check, "checked")?,
                        text(check, "fact")?,
                        text(check, "source")?
                    ));
                    if answer == "partial" {
                        lines.push(format!(
                            "Overlap or uncertainty: {}",
                            text(check, "partial_reason")?
                        ));
                    }
                }
            }
        }
        _ => {
            return Err(
                "decision_evidence needs either nonempty comparisons or a no_pair reason".into(),
            );
        }
    }
    if let Some(check) = field(evidence, "refutation") {
        lines.push(
            "What checked fact rules out this exact claim in the situation the reviewer describes?"
                .into(),
        );
        lines.push(format!(
            "Claim requires: {}. Checked: {}. Established: {}. Source: {}.",
            text(check, "premise")?,
            text(check, "checked")?,
            text(check, "fact")?,
            text(check, "source")?
        ));
        match (field(check, "contradiction"), field(check, "unknown")) {
            (Some(_), None) => lines.push(format!(
                "These cannot both hold because {}",
                text(check, "contradiction")?
            )),
            (None, Some(_)) => lines.push(format!("Still unknown: {}", text(check, "unknown")?)),
            _ => return Err("refutation needs either contradiction or unknown".into()),
        }
    }
    Ok(lines.join("\n"))
}

pub(crate) fn requirements(record: &Value, grader_refuted: bool) -> Result<(), String> {
    let evidence = field(record, "decision_evidence").ok_or("missing decision_evidence")?;
    let kind = text(record, "decision_type")?;
    let pairs = field(evidence, "comparisons")
        .and_then(Value::as_array)
        .unwrap_or_default();
    if pairs.is_empty()
        && matches!(
            kind,
            "grouping" | "pre-existing-grouping" | "recovery" | "pre-existing-raise"
        )
    {
        return Err(format!("{kind} needs a comparison"));
    }
    let mut refuted = grader_refuted
        || field(record, "reviews")
            .and_then(|r| field(r, "saved_outcome"))
            .and_then(Value::as_str)
            == Some("refuted");
    for answer in field(record, "answers")
        .and_then(Value::as_array)
        .unwrap_or_default()
    {
        let outcome = field(answer, "outcome").and_then(Value::as_str);
        if matches!(outcome, Some("duplicate" | "same-family")) {
            let name = text(answer, "same_fault_as")?;
            require_target(record, name)?;
        }
        if outcome == Some("refuted")
            && field(answer, "by").and_then(Value::as_str) == Some("recommender")
            && field(evidence, "refutation")
                .and_then(|r| field(r, "contradiction"))
                .is_none()
        {
            return Err("a recommended refutation needs a checked contradiction".into());
        }
        refuted |= outcome == Some("refuted");
    }
    if refuted && field(evidence, "refutation").is_none() {
        return Err("missing refutation evidence".into());
    }
    Ok(())
}

fn require_target(record: &Value, family: &str) -> Result<(), String> {
    let pairs = field(record, "decision_evidence")
        .and_then(|e| field(e, "comparisons"))
        .and_then(Value::as_array)
        .unwrap_or_default();
    if pairs
        .iter()
        .any(|pair| field(pair, "other_finding").and_then(Value::as_str) == Some(family))
    {
        Ok(())
    } else {
        Err(format!("missing comparison with {family}"))
    }
}

fn contradiction(record: &Value) -> Result<(), String> {
    if field(record, "decision_evidence")
        .and_then(|e| field(e, "refutation"))
        .and_then(|r| field(r, "contradiction"))
        .is_none()
    {
        return Err("a proposed refutation needs a checked contradiction".into());
    }
    Ok(())
}

/// What the evidence for one disagreement between two graders lacks. `row` holds its `unit` and both answers.
pub(crate) fn audit_requirements(record: &Value, row: &Value, subject: &str) -> Result<(), String> {
    let kind = text(row, "unit")?;
    let pairs = field(record, "decision_evidence")
        .and_then(|e| field(e, "comparisons"))
        .and_then(Value::as_array)
        .unwrap_or_default();
    let require_pair = |claim: &str, family: &str| {
        if pairs.iter().any(|p| {
            field(p, "finding").and_then(Value::as_str) == Some(claim)
                && field(p, "other_finding").and_then(Value::as_str) == Some(family)
        }) {
            Ok(())
        } else {
            Err(format!("missing comparison of {claim} with {family}"))
        }
    };
    for party in ["first", "second"] {
        let answer = field(row, party).ok_or_else(|| format!("missing {party} grader"))?;
        if kind == "claim" {
            if let Some(families) = field(answer, "says_what").and_then(Value::as_object) {
                for (family, _) in families.iter() {
                    require_pair(subject, family)?;
                }
            }
        } else if matches!(kind, "family-review" | "pre-existing-review") {
            for claim in field(answer, "claim_ids")
                .and_then(Value::as_array)
                .ok_or("missing credit claim_ids")?
            {
                require_pair(claim.as_str().ok_or("invalid credit claim id")?, subject)?;
            }
        }
    }
    if kind == "claim" {
        let result = |party| text(field(row, party).ok_or("missing grader")?, "result");
        return grader_refutation(record, result("first")?, result("second")?);
    }
    Ok(())
}

fn grader_refutation(record: &Value, first: &str, second: &str) -> Result<(), String> {
    if first == "refuted"
        && field(record, "answers")
            .and_then(Value::as_array)
            .is_some_and(|answers| {
                answers
                    .iter()
                    .any(|v| field(v, "outcome").and_then(Value::as_str) == Some("first-correct"))
            })
    {
        contradiction(record)?;
    }
    requirements(record, first == "refuted" || second == "refuted")
}

pub(crate) fn check_requirements(repo: &Repo, record: &Value) -> Result<(), String> {
    requirements(record, false)?;
    let path_of = |pin: &Value| {
        repo.path(item(pin, "path").map_err(|e| e.describe())?)
            .map_err(|e| e.describe())
    };
    if field(record, "decision_type").and_then(Value::as_str) == Some("candidate")
        && let Some(path) = field(record, "dossier").filter(|p| p.as_str().is_some())
        && let Some(group) = field(record, "group")
    {
        let entries = super::dossier::entries(repo, &repo.path(path).map_err(|e| e.describe())?);
        for entry in entries
            .items
            .iter()
            .filter(|entry| field(entry, "group").is_some_and(|g| g.py_eq(group)))
        {
            match field(entry, "recommendation").and_then(Value::as_str) {
                Some("refuted") => contradiction(record)?,
                Some("duplicate") => {
                    require_target(record, text(entry, "family_id")?)?;
                }
                _ => {}
            }
        }
    }
    if field(record, "decision_type").and_then(Value::as_str) != Some("reconciliation") {
        return Ok(());
    }
    let filing = field(record, "filing").ok_or("missing reconciliation filing")?;
    let pin = field(filing, "comparison").ok_or("missing reconciliation comparison")?;
    if !super::record::pinned(repo, pin).map_err(|e| e.describe())? {
        return Err("invalid reconciliation comparison pin".into());
    }
    let doc = repo.load(&path_of(pin)?).map_err(|e| e.describe())?;
    let id = text(filing, "unit")?;
    fn unit<'a>(document: &'a Value, id: &str) -> Result<&'a Value, String> {
        field(document, "units")
            .and_then(Value::as_array)
            .and_then(|rows| {
                rows.iter()
                    .find(|row| field(row, "id").and_then(Value::as_str) == Some(id))
            })
            .ok_or_else(|| format!("missing reconciliation unit {id}"))
    }
    let row = match unit(&doc, id) {
        Ok(row) => row,
        Err(missing) => {
            let row = field(record, "ruling")
                .and_then(Value::as_str)
                .and_then(|name| name.strip_prefix("reconciliation-"))
                .and_then(|index| index.parse::<usize>().ok())
                .and_then(|index| field(&doc, "units")?.as_array()?.get(index))
                .ok_or(missing)?;
            let subject = text(row, "subject")?;
            let suffix = format!("/{}#{subject}", text(row, "attempt")?);
            if field(row, "id").is_some()
                || !matches!(field(row, "canonical"), Some(Value::Bool(false)))
                || !id.ends_with(&suffix)
            {
                return Err(format!("wrong supplemental reconciliation unit {id}"));
            }
            let first = text(row, "first")?;
            let second = text(row, "second")?;
            return match text(row, "unit")? {
                "claim" => grader_refutation(record, first, second),
                "family-review" if [first, second].contains(&"caught") => {
                    require_target(record, subject)
                }
                "pre-existing-review" if [first, second].contains(&"raised") => {
                    require_target(record, subject)
                }
                _ => Ok(()),
            };
        }
    };
    if text(row, "unit")? == "control-review" {
        return Ok(());
    }
    let sample_pin = field(&doc, "sample").ok_or("missing reconciliation sample pin")?;
    if !super::record::pinned(repo, sample_pin).map_err(|e| e.describe())? {
        return Err("invalid reconciliation sample pin".into());
    }
    let sample = repo.load(&path_of(sample_pin)?).map_err(|e| e.describe())?;
    audit_requirements(record, row, text(unit(&sample, id)?, "subject")?)
}

pub(super) fn faults(repo: &Repo, record: &Value) -> Py<Vec<String>> {
    let result = field(record, "decision_evidence")
        .ok_or("missing decision_evidence".into())
        .and_then(render);
    let block = match result {
        Ok(block) => block,
        Err(e) => return Ok(vec![e]),
    };
    if let Err(e) = check_requirements(repo, record) {
        return Ok(vec![e]);
    }
    let Some(case) = field(record, "case") else {
        return Ok(vec!["missing neutral case".into()]);
    };
    if let Some(original) = field(case, "first_answers_read")
        && !super::record::pinned(repo, original)?
    {
        return Ok(vec![
            "first_answers_read must pin the case the parties read before the supplement".into(),
        ]);
    }
    if !super::record::pinned(repo, case)?
        || !pyvalue::read_text(&repo.path(item(case, "path")?)?)?.contains(&block)
    {
        return Ok(vec![
            "the pinned neutral case must include the rendered decision_evidence".into(),
        ]);
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::{Duplicates, loads};
    fn json(s: &str) -> Value {
        loads(s, Duplicates::Refuse).unwrap()
    }
    const CHECK: &str = r#"{"answer":"partial","checked":"Read both branches","fact":"Both drop updates","source":"src/a:10","partial_reason":"Only one handles retries"}"#;
    fn pair(other: &str) -> String {
        format!(
            r#"{{"finding":"Dropped retry","other_finding":"{other}","causal_identity":{CHECK},"invariant_identity":{CHECK},"independent_fixability":{CHECK}}}"#
        )
    }
    #[test]
    fn rejects_incomplete_neutral_evidence() {
        let good = format!(r#"{{"comparisons":[{}]}}"#, pair("GT-1"));
        assert!(render(&json(&good)).is_ok());
        for (from, to) in [
            ("Dropped retry", " "),
            ("GT-1", ""),
            ("partial\"", "none\""),
            ("Read both branches", " "),
            ("Both drop updates", ""),
            ("src/a:10", "\t"),
            ("Only one handles retries", " "),
        ] {
            assert!(
                render(&json(&good.replace(from, &to.replace('\t', "\\t")))).is_err(),
                "{from}"
            );
        }
        for bad in [
            r#"{}"#,
            r#"{"comparisons":[]}"#,
            r#"{"no_pair":" ","comparisons":[]}"#,
            r#"{"no_pair":" "}"#,
        ] {
            assert!(render(&json(bad)).is_err());
        }
        for key in [
            "finding",
            "other_finding",
            "causal_identity",
            "invariant_identity",
            "independent_fixability",
            "answer",
            "checked",
            "fact",
            "source",
            "partial_reason",
        ] {
            assert!(
                render(&json(&good.replace(&format!("\"{key}\""), "\"omitted\""))).is_err(),
                "{key}"
            );
        }
    }
    #[test]
    fn every_named_pair_and_disputed_refutation_needs_evidence() {
        let no_pair = r#""no_pair":"One reported exit status.""#;
        let disputed = r#","refutation":{"premise":"Exit was nonzero","checked":"Read log","fact":"Log lacks status","source":"run.log","unknown":"Original exit status"}"#;
        let record = |kind: &str, answers: &str, fields: &str| {
            json(&format!(
                r#"{{"decision_type":"{kind}","answers":[{answers}],"decision_evidence":{{{fields}}}}}"#
            ))
        };
        let valid = |r: &Value, refuted| {
            render(field(r, "decision_evidence").unwrap())
                .and_then(|_| requirements(r, refuted))
                .is_ok()
        };
        for kind in [
            "grouping",
            "pre-existing-grouping",
            "recovery",
            "pre-existing-raise",
        ] {
            assert!(!valid(&record(kind, "", no_pair), false));
        }
        assert!(valid(&record("band", "", no_pair), false));
        let answers = r#"{"by":"recommender","outcome":"unproven"},{"blind":true,"outcome":"duplicate","same_fault_as":"GT-1"},{"blind":true,"outcome":"refuted"}"#;
        assert!(!valid(
            &record("candidate", answers, &format!("{no_pair}{disputed}")),
            false
        ));
        let pairs = format!(r#""comparisons":[{},{}]"#, pair("GT-1"), pair("GT-2"));
        assert!(!valid(&record("candidate", answers, &pairs), false));
        assert!(valid(
            &record("candidate", answers, &format!("{pairs}{disputed}")),
            false
        ));
        let differing = answers.replace(
            r#""outcome":"unproven""#,
            r#""outcome":"duplicate","same_fault_as":"GT-2""#,
        );
        assert!(!valid(
            &record(
                "candidate",
                &differing,
                &format!(r#""comparisons":[{}]{disputed}"#, pair("GT-1"))
            ),
            false
        ));
        assert!(valid(
            &record("candidate", &differing, &format!("{pairs}{disputed}")),
            false
        ));
        assert!(!valid(&record("reconciliation", "", no_pair), true));
        assert!(valid(
            &record("reconciliation", "", &format!("{no_pair}{disputed}")),
            true
        ));
        let proposed = r#"{"by":"recommender","outcome":"refuted"}"#;
        assert!(!valid(
            &record("candidate", proposed, &format!("{no_pair}{disputed}")),
            false
        ));
        let contradiction = disputed
            .replace(
                "\"unknown\":\"Original exit status\"",
                "\"contradiction\":\"The saved status was zero\"",
            )
            .replace("Log lacks status", "Log records exit zero");
        let complete = format!("{no_pair}{contradiction}");
        assert!(valid(&record("candidate", proposed, &complete), false));
        for key in ["premise", "checked", "fact", "source", "contradiction"] {
            assert!(!valid(
                &record(
                    "candidate",
                    proposed,
                    &complete.replace(&format!("\"{key}\""), "\"omitted\"")
                ),
                false
            ));
        }
        assert!(!valid(
            &record("candidate", proposed, &complete.replace("run.log", " ")),
            false
        ));
    }

    #[test]
    fn reconciliation_checks_each_named_credit_pair_and_the_endorsed_grade() {
        let review = json(
            r#"{"id":"att#GT-1","unit":"family-review","first":{"claim_ids":["c4","c5"]},"second":{"claim_ids":[]}}"#,
        );
        let recon = |e: &str| {
            json(&format!(
                r#"{{"decision_type":"reconciliation","answers":[{{"outcome":"first-correct"}}],"decision_evidence":{{{e}}}}}"#
            ))
        };
        let one = pair("GT-1").replace("Dropped retry", "c4");
        let both = format!("{one},{}", pair("GT-1").replace("Dropped retry", "c5"));
        assert!(
            audit_requirements(
                &recon(&format!(r#""comparisons":[{one}]"#)),
                &review,
                "GT-1"
            )
            .is_err()
        );
        assert!(
            audit_requirements(
                &recon(&format!(r#""comparisons":[{both}]"#)),
                &review,
                "GT-1"
            )
            .is_ok()
        );
        let claim = json(
            r#"{"id":"att#c1","unit":"claim","first":{"result":"refuted"},"second":{"result":"unproven"}}"#,
        );
        let unknown = r#""no_pair":"One exit status","refutation":{"unknown":"Status was lost"}"#;
        assert!(audit_requirements(&recon(unknown), &claim, "c1").is_err());
        assert!(
            audit_requirements(
                &recon(&unknown.replace("unknown", "contradiction")),
                &claim,
                "c1"
            )
            .is_ok()
        );
    }

    #[test]
    fn reconciliation_preserves_the_pinned_samples_exact_subject() {
        use std::fs;
        let dir = std::env::temp_dir().join(crate::clean_context::uuid4().unwrap());
        fs::create_dir(&dir).unwrap();
        let save = |path: &str, document: String| {
            fs::write(dir.join(path), &document).unwrap();
            format!(
                r#"{{"path":"{path}","sha256":"{}"}}"#,
                crate::sha256::hex_digest(document.as_bytes())
            )
        };
        let subject = "pre-existing:section#c1";
        let family = "GT#1";
        let unit = format!("attempt#{subject}");
        let sample = save(
            "sample.json",
            format!(r#"{{"units":[{{"id":"{unit}","subject":"{subject}"}}]}}"#),
        );
        let compared = save(
            "comparison.json",
            format!(
                r#"{{"sample":{sample},"units":[{{"id":"{unit}","unit":"claim","first":{{"result":"problem","says_what":{{"{family}":"yes"}}}},"second":{{"result":"unproven"}}}}]}}"#
            ),
        );
        let repo = Repo::new(dir.as_os_str().as_encoded_bytes());
        for (name, valid) in [(subject, true), ("c1", false), ("section#c1", false)] {
            let comparison = pair(family).replace("Dropped retry", name);
            let record = json(&format!(
                r#"{{"decision_type":"reconciliation","filing":{{"comparison":{compared},"unit":"{unit}"}},"answers":[],"decision_evidence":{{"comparisons":[{comparison}]}}}}"#
            ));
            assert_eq!(check_requirements(&repo, &record).is_ok(), valid, "{name}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dossier_duplicate_requires_its_own_target() {
        use std::fs;
        let dir = std::env::temp_dir().join(crate::clean_context::uuid4().unwrap());
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("summary.json"), r#"[{"kind":"candidate","group":"N1","recommendation":"duplicate","family_id":"GT-1"}]"#).unwrap();
        let repo = Repo::new(dir.as_os_str().as_encoded_bytes());
        for (fields, valid) in [
            (r#""no_pair":"Unproven.""#.to_owned(), false),
            (format!(r#""comparisons":[{}]"#, pair("GT-2")), false),
            (format!(r#""comparisons":[{}]"#, pair("GT-1")), true),
        ] {
            let record = json(&format!(
                r#"{{"decision_type":"candidate","group":"N1","dossier":".","answers":[{{"outcome":"unproven"}}],"decision_evidence":{{{fields}}}}}"#
            ));
            assert_eq!(check_requirements(&repo, &record).is_ok(), valid);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn supplemental_credit_compares_the_reviewed_failure_with_the_bound_subject() {
        use std::fs;
        let dir = std::env::temp_dir().join(crate::clean_context::uuid4().unwrap());
        fs::create_dir(&dir).unwrap();
        let repo = Repo::new(dir.as_os_str().as_encoded_bytes());
        for (unit, first, second, needs_pair) in [
            ("family-review", "missed", "caught", true),
            ("family-review", "caught", "missed", true),
            ("pre-existing-review", "raised", "not-raised", true),
            ("pre-existing-review", "not-raised", "raised", true),
            ("family-review", "missed", "missed", false),
            ("pre-existing-review", "not-raised", "not-raised", false),
        ] {
            let doc = format!(
                r#"{{"units":[{{"attempt":"att-005","subject":"GT-r4","unit":"{unit}","first":"{first}","second":"{second}","canonical":false}}]}}"#
            );
            let path = format!("{unit}-{first}-{second}.json");
            fs::write(dir.join(&path), &doc).unwrap();
            let digest = crate::sha256::hex_digest(doc.as_bytes());
            for (fields, has_subject) in [
                (r#""no_pair":"No review finding.""#.into(), false),
                (format!(r#""comparisons":[{}]"#, pair("GT-other")), false),
                (format!(r#""comparisons":[{}]"#, pair("GT-r4")), true),
            ] {
                let record = json(&format!(
                    r#"{{"decision_type":"reconciliation","ruling":"reconciliation-00000","filing":{{"unit":"run/att-005#GT-r4","comparison":{{"path":"{path}","sha256":"{digest}"}}}},"decision_evidence":{{{fields}}}}}"#
                ));
                assert_eq!(
                    check_requirements(&repo, &record).is_ok(),
                    !needs_pair || has_subject,
                    "{unit} {first} {second} {fields}"
                );
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn supplemental_claim_uses_the_bound_row_and_scalar_outcomes() {
        use std::fs;
        let dir = std::env::temp_dir().join(crate::clean_context::uuid4().unwrap());
        fs::create_dir(&dir).unwrap();
        let doc = r#"{"units":[{"attempt":"att-1","subject":"c1","unit":"claim","canonical":false,"first":"unproven","second":"refuted"}]}"#;
        fs::write(dir.join("comparison.json"), doc).unwrap();
        let digest = crate::sha256::hex_digest(doc.as_bytes());
        let repo = Repo::new(dir.as_os_str().as_encoded_bytes());
        let check = |index, id, extra| {
            check_requirements(
                &repo,
                &json(&format!(
                    r#"{{"decision_type":"reconciliation","ruling":"reconciliation-{index:05}","filing":{{"unit":"{id}","comparison":{{"path":"comparison.json","sha256":"{digest}"}}}},"decision_evidence":{{"no_pair":"One claim."{extra}}}}}"#
                )),
            )
        };
        let evidence = r#","refutation":{"unknown":"No log"}"#;
        assert!(
            check(0, "run/att-1#c1", "")
                .unwrap_err()
                .contains("missing refutation")
        );
        assert!(check(0, "run/att-1#c1", evidence).is_ok());
        for (index, id) in [
            (0, "run/att-2#c1"),
            (0, "run/att-1#c2"),
            (1, "run/att-1#c1"),
        ] {
            assert!(check(index, id, evidence).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
