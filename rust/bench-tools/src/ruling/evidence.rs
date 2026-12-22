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
            if !pairs
                .iter()
                .any(|pair| field(pair, "other_finding").and_then(Value::as_str) == Some(name))
            {
                return Err(format!("missing comparison with {name}"));
            }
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

pub(crate) fn recorded_refutation(repo: &Repo, record: &Value) -> Py<Result<bool, String>> {
    if field(record, "decision_type").and_then(Value::as_str) == Some("candidate")
        && let Some(path) = field(record, "dossier").filter(|p| p.as_str().is_some())
        && let Some(group) = field(record, "group")
    {
        let entries = super::dossier::entries(repo, &repo.path(path)?);
        if entries.items.iter().any(|e| {
            field(e, "group").is_some_and(|g| g.py_eq(group))
                && field(e, "recommendation").and_then(Value::as_str) == Some("refuted")
        }) {
            return Ok(Ok(true));
        }
    }
    if field(record, "decision_type").and_then(Value::as_str) != Some("reconciliation") {
        return Ok(Ok(false));
    }
    let Some(filing) = field(record, "filing") else {
        return Ok(Err(
            "reconciliation needs its filed comparison and unit".into()
        ));
    };
    let Some(pin) = field(filing, "comparison") else {
        return Ok(Err("missing reconciliation comparison".into()));
    };
    if !super::record::pinned(repo, pin)? {
        return Ok(Err("invalid reconciliation comparison pin".into()));
    }
    let doc = repo.load(&repo.path(item(pin, "path")?)?)?;
    let unit = field(filing, "unit").and_then(Value::as_str);
    let row = field(&doc, "units")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|r| unit.is_some() && field(r, "id").and_then(Value::as_str) == unit)
        });
    let Some(row) = row else {
        return Ok(Err("missing reconciliation comparison unit".into()));
    };
    Ok(Ok(field(row, "unit").and_then(Value::as_str)
        == Some("claim")
        && ["first", "second"].iter().any(|k| {
            field(row, k)
                .and_then(|v| field(v, "result"))
                .and_then(Value::as_str)
                == Some("refuted")
        })))
}

pub(super) fn faults(repo: &Repo, record: &Value) -> Py<Vec<String>> {
    let result = field(record, "decision_evidence")
        .ok_or("missing decision_evidence".into())
        .and_then(render);
    let block = match result {
        Ok(block) => block,
        Err(e) => return Ok(vec![e]),
    };
    if let Err(e) =
        recorded_refutation(repo, record)?.and_then(|refuted| requirements(record, refuted))
    {
        return Ok(vec![e]);
    }
    let Some(case) = field(record, "case") else {
        return Ok(vec!["missing neutral case".into()]);
    };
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
}
