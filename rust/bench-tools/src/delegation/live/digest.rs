use super::{BTreeMap, BTreeSet, Repo, Value};
use crate::regrade::{field, list, optional, text};
use std::fmt::Write as _;
use std::path::Path;

fn inline(value: &str) -> String {
    value.replace(['\n', '\r'], " ").replace('<', "&lt;")
}

fn outcome(answer: &Value) -> Result<String, String> {
    let mut label = text(answer, "outcome")?.to_owned();
    if let Some(problem) = optional(answer, "same_fault_as").filter(|p| p.truthy()) {
        let _ = write!(label, " of {}", inline(&problem.py_str()));
    }
    Ok(label)
}

pub(crate) fn verify_markdown(
    repo: &Repo,
    folder: &str,
    round: &str,
    manifest: &Value,
) -> Result<(), String> {
    if optional(manifest, "render_version").is_none()
        && list(manifest, "entries")?.is_empty()
        && optional(manifest, "activity").is_none()
    {
        return Ok(());
    }
    let path = format!("{folder}/digest.md");
    let (report, selected) = render_digest(repo, folder, round, manifest)?;
    let read = Value::Array(selected.into_iter().map(Value::Str).collect());
    let pin = field(manifest, "digest")?;
    if text(pin, "path")? != path
        || text(pin, "sha256")? != super::hex_digest(report.as_bytes())
        || !read.py_eq(field(manifest, "read")?)
    {
        return Err("owner digest differs from the round records".into());
    }
    Ok(())
}

/// The subscription a round graded on; rounds that name none ran on Gemini.
pub fn subscription(activity: &Value) -> &str {
    optional(activity, "gradingSubscription")
        .and_then(Value::as_str)
        .unwrap_or("Gemini")
}

pub fn render_digest(
    repo: &Repo,
    folder: &str,
    round: &str,
    manifest: &Value,
) -> Result<(String, BTreeSet<String>), String> {
    let entries = list(manifest, "entries")?;
    let activity = field(manifest, "activity")?;
    let mut blind = 0;
    let mut vetoed = BTreeMap::new();
    let mut vetoes = BTreeMap::new();
    for pin in list(manifest, "vetoes")? {
        let review = super::load(repo, pin).map_err(|e| e.describe())?;
        vetoed.insert(text(&review, "ruling")?.to_owned(), review);
    }
    for row in entries {
        if vetoed.contains_key(text(row, "name")?) {
            *vetoes.entry(text(row, "type")?).or_insert(0usize) += 1;
        }
    }
    let quota = optional(activity, "gradingListPriceUsd")
        .map(crate::regrade::Usd::of)
        .transpose()?
        .map(|price| {
            format!(
                " {} subscription usage at list price ${price}.",
                subscription(activity)
            )
        })
        .unwrap_or_default();
    let mut report = format!(
        "# Provisional grading digest for {}\n\n{} batches, upper spend ${}.{quota}\n\n## Circuit breaker\n",
        round,
        field(activity, "batches")?
            .py_str()
            .parse::<u64>()
            .map_err(|_| "invalid batch count")?,
        crate::regrade::Usd::of(field(activity, "spentUpperUsd")?)?
    );
    let mut paused = BTreeSet::new();
    for (kind, n) in vetoes {
        if n >= super::VETO_LIMIT {
            paused.insert(kind);
            let _ = writeln!(
                report,
                "- {kind} paused after {n} vetoes. Review every settlement."
            );
        }
    }
    let held = match optional(manifest, "render_version") {
        None => BTreeSet::new(),
        Some(Value::Int(version)) if version == "2" => {
            let pin = field(manifest, "opening")?;
            if text(pin, "path")? != format!("{folder}/opening.json") {
                return Err("digest must pin its round opening".into());
            }
            let opening = super::load(repo, pin).map_err(|e| e.describe())?;
            if text(&opening, "round")? != round {
                return Err("digest opening names another round".into());
            }
            super::breaker::inherited(repo, &opening).map_err(|e| e.describe())?
        }
        Some(_) => return Err("unsupported digest render version".into()),
    };
    for (kind, source) in &held {
        let _ = writeln!(
            report,
            "- {} still paused after two vetoes in {}.",
            inline(kind),
            inline(source)
        );
    }
    if paused.is_empty() && held.is_empty() {
        report += "\nNo types paused.\n"
    }
    let (mut queue, mut full, mut audit, mut sample) =
        (String::new(), String::new(), String::new(), Vec::new());
    let deferred = match optional(activity, "unregistered") {
        Some(value) => value.as_array().ok_or("invalid deferred list")?,
        None => &[],
    };
    let mut owner = 0;
    let mut totals = BTreeMap::new();
    let mut selected = BTreeSet::new();
    for row in entries {
        let name = text(row, "name")?;
        let kind = text(row, "type")?;
        let tier = text(row, "tier")?;
        let before = super::load(repo, field(row, "before")?).map_err(|e| e.describe())?;
        let case = field(&before, "case")?;
        if !super::pinned(repo, case).map_err(|e| e.describe())? {
            return Err("missing or changed digest case".into());
        }
        let case = text(case, "path")?;
        let case = Path::new(case)
            .strip_prefix(folder)
            .map_err(|_| "case outside round")?
            .display();
        let line = format!("- [{name}]({case}) ({kind}, {})", text(row, "target")?);
        if tier == "blind" {
            blind += 1;
            let _ = writeln!(audit, "{line}");
            continue;
        }
        let mut picks = String::new();
        for party in list(&before, "answers")? {
            let _ = write!(picks, " {} chose {}.", text(party, "by")?, outcome(party)?);
            for k in ["rule_gap", "conflict"] {
                if let Some(value) = optional(party, k).filter(|v| v.truthy()) {
                    let _ = write!(picks, " {k} “{}”.", inline(&value.py_str()));
                }
            }
        }
        if tier == "owner" {
            owner += 1;
            let _ = writeln!(queue, "{line} {}.{picks}", inline(text(row, "reason")?));
            continue;
        }
        let counts = totals.entry((kind, tier)).or_insert([0usize; 3]);
        counts[0] += 1;
        let answer = if tier == "panel" {
            super::summary::majority(repo, &before)
                .map_err(|e| e.describe())?
                .ok_or("missing majority")?
                .0
        } else {
            super::record::recommender(&before)
                .map_err(|e| e.describe())?
                .1
        };
        if text(row, "outcome")? != text(&answer, "outcome")?
            || text(row, "reason")? != text(&answer, "reason")?
        {
            return Err(format!(
                "digest entry {name} differs from the settling answer"
            ));
        }
        let mut line = format!("{line} {} by {tier}.", outcome(&answer)?);
        if let Some(veto) = vetoed.get(name) {
            let _ = write!(
                line,
                " Vetoed to {}. {}",
                text(veto, "outcome")?,
                inline(text(veto, "reason")?)
            );
            counts[1] += 1;
        }
        if field(row, "full")?.truthy() || paused.contains(kind) || vetoed.contains_key(name) {
            let _ = writeln!(full, "{line} {}{picks}", inline(text(row, "reason")?));
            if tier == "new-problem" && !super::proof(repo, &before).map_err(|e| e.describe())? {
                return Err("new problem needs a pinned reproduction or code trace".into());
            }
            if let Some(proof) = optional(&before, "proof") {
                let evidence = Path::new(text(field(proof, "source")?, "path")?)
                    .strip_prefix(folder)
                    .map_err(|_| "proof outside round")?;
                let _ = writeln!(full, "  [Evidence]({})", evidence.display());
            }
            counts[2] += 1;
            selected.insert(name.to_owned());
        } else {
            sample.push((
                text(field(row, "before")?, "sha256")?,
                name,
                kind,
                tier,
                line,
            ));
        }
    }
    if !deferred.is_empty() {
        report += "\n## Deferred candidates\n\n";
        for name in deferred {
            let _ = writeln!(
                report,
                "- {} needs a new round. It was absent from the opening roster.",
                inline(&name.py_str())
            );
        }
    }
    let mut sampled = String::new();
    sample.sort();
    for (_, name, kind, tier, line) in sample.iter().step_by(super::SAMPLE_INTERVAL) {
        let _ = writeln!(sampled, "{line}");
        selected.insert((*name).to_owned());
        totals.get_mut(&(*kind, *tier)).unwrap()[2] += 1;
    }
    for (heading, lines) in [
        ("Owner queue", queue),
        ("Read in full", full),
        ("Blind audit calls", audit),
        ("Sample", sampled),
    ] {
        let _ = writeln!(report, "\n## {heading}\n");
        report += if lines.is_empty() { "None.\n" } else { &lines };
    }
    report += "\n## Counts\n\n";
    let settled: usize = totals.values().map(|counts| counts[0]).sum();
    let _ = writeln!(
        report,
        "| Measure | Count |\n\
             | --- | ---: |\n\
             | Registered rulings | {} |\n\
             | Agent settlements before vetoes | {settled} |\n\
             | Owner questions | {owner} |\n\
             | Blind audit calls | {} |\n\
             | Vetoed settlements | {} |\n\
             | Candidates outside the roster | {} |\n",
        entries.len(),
        blind,
        vetoed.len(),
        deferred.len(),
    );
    if entries.is_empty() {
        report += "No rulings were registered, so this round cannot measure adjudication automation. Owner ratification is still required.\n";
    }
    for ((kind, tier), [settled, vetoes, read]) in totals {
        let _ = writeln!(
            report,
            "- {kind} ({tier}, entry bar met) {settled} settled, {vetoes} vetoed, {read} selected for reading."
        );
    }
    if let Some(reason) = optional(activity, "auditDeferred") {
        let _ = writeln!(
            report,
            "\nAudit deferred pending {}.",
            inline(&reason.py_str())
        );
    }
    Ok((report, selected))
}
