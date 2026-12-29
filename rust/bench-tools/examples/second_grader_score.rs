//! `cargo run --release --locked --example second_grader_score -- [KEY=AUDIT_DIR ...]` scores the second grader test of
//! `docs/research/second-grader-opus56-2026-12-25` against the owner's reconciliations. Run it from the repository root.
//!
//! Without arguments it scores the saved December second grader and fails unless every unit's result and agreement
//! equal the round's saved comparison and the fixed counts come out. With arguments it scores the assessments under
//! `AUDIT_DIR/second` for each round named by KEY.

use bench_tools::pyjson::{self, Duplicates, Value};
use bench_tools::{claim_grading, pre_existing, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type R<T> = Result<T, String>;

const MAIN: &str = "bench/grading/current/audit";
const LAST: &str = "bench/editions/last-push/grading/audit";
const STAGE_1: &str = "r3b";
const ROUNDS: [(&str, &str, &str); 5] = [
    (STAGE_1, MAIN, "evaluator-audit-dec19-2026-main-round-3b"),
    ("r1", MAIN, "evaluator-audit-dec19-2026-main"),
    ("r2", MAIN, "evaluator-audit-dec19-2026-main-round-2"),
    ("last", LAST, "evaluator-audit-dec19-2026-last"),
    ("527", LAST, "issue-527-last-push-368ea5c1c816dcd4"),
];

const STAGE_1_CLAIMS: usize = 111;
const STAGE_1_BATCHES: usize = 46;
const STAGE_2_BATCHES: usize = 28;
const CONFIRMED_ERRORS: usize = 56;
const MAX_FALSE_ALARMS: usize = 16;
const MIN_ERRORS_CAUGHT: usize = 51;
const DECEMBER_DISAGREEMENTS: usize = 34;
const DECEMBER_FALSE_ALARMS: usize = 33;

fn at<'a>(value: &'a Value, key: &str) -> R<&'a Value> {
    value
        .as_object()
        .and_then(|object| object.get(key))
        .ok_or_else(|| format!("no field '{key}'"))
}

fn text<'a>(value: &'a Value, key: &str) -> R<&'a str> {
    at(value, key)?
        .as_str()
        .ok_or_else(|| format!("field '{key}' is not text"))
}

fn list<'a>(value: &'a Value, key: &str) -> R<&'a [Value]> {
    at(value, key)?
        .as_array()
        .ok_or_else(|| format!("field '{key}' is not a list"))
}

fn read(path: &Path) -> R<(Value, String)> {
    let raw = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let decoded = std::str::from_utf8(&raw).map_err(|error| error.to_string())?;
    let value = pyjson::loads(decoded, Duplicates::KeepLast)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok((value, sha256::hex_digest(&raw)))
}

type BatchId = (String, String);

fn batch_of(value: &Value) -> R<BatchId> {
    Ok((text(value, "run")?.into(), text(value, "target")?.into()))
}

/// The latest saved second assessment of a batch, checked against its receipt and the drawn grade's inputs.
fn assessment(audit: &Path, batch: &BatchId, fingerprint: &str) -> R<Option<Value>> {
    let run = batch.0.rsplit('/').next().unwrap_or(&batch.0);
    let directory = audit.join("second").join(run).join(&batch.1);
    let Ok(found) = std::fs::read_dir(&directory) else {
        return Ok(None);
    };
    let latest = found
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let number: u64 = name.strip_prefix("assessment-")?.parse().ok()?;
            Some((number, entry.path()))
        })
        .max();
    let Some((_, path)) = latest else {
        return Ok(None);
    };
    let (receipt, _) = read(&path.join("receipt.json"))?;
    let (saved, hash) = read(&path.join("assessment.json"))?;
    let (_, verdicts) = read(&path.join("verdicts.json"))?;
    if text(&receipt, "assessment_sha256")? != hash
        || text(&receipt, "verdicts_sha256")? != verdicts
        || text(&receipt, "input_fingerprint")? != fingerprint
        || batch_of(&saved)? != *batch
    {
        return Err(format!(
            "{}: the files or inputs are not the receipt's",
            path.display()
        ));
    }
    Ok(Some(saved))
}

/// The unit's result in a review, by the rule `bench-tools evaluator-audit compare` applies.
fn result(unit: &Value, review: &Value) -> R<String> {
    let claims = list(review, "claims")?;
    let subject = at(unit, "subject")?;
    match text(unit, "unit")? {
        "claim" => {
            let claim = claims
                .iter()
                .find(|claim| at(claim, "id").is_ok_and(|id| id.py_eq(subject)))
                .ok_or("the assessment holds no such claim")?;
            let anchor = at(claim, "anchor")?;
            let first = at(unit, "first")?;
            if !at(anchor, "item_id")?.py_eq(at(first, "item_id")?)
                || !at(anchor, "quote")?.py_eq(at(first, "quote")?)
            {
                return Err("the assessment re-quoted a claim".into());
            }
            Ok(text(claim, "outcome")?.into())
        }
        "family-review" => {
            let mut answers = Vec::new();
            for claim in claims {
                for entry in list(claim, "known_problems")? {
                    if at(entry, "family_id")?.py_eq(subject) {
                        answers.push(at(entry, "says_what")?);
                    }
                }
            }
            Ok(match claim_grading::item_fact(&answers) {
                "yes" => "caught",
                "cannot-tell" => "unresolved",
                _ => "missed",
            }
            .into())
        }
        "control-review" => {
            let any = |outcomes: &[&str]| {
                claims
                    .iter()
                    .any(|claim| text(claim, "outcome").is_ok_and(|had| outcomes.contains(&had)))
            };
            Ok(if any(&["refuted", "unproven"]) {
                "alarmed"
            } else if any(&["unresolved"]) {
                "unresolved"
            } else {
                "silent"
            }
            .into())
        }
        "pre-existing-review" => {
            let mut saved = Vec::new();
            for claim in claims {
                let Value::Object(mut kept) =
                    pre_existing::saved_claim(claim).map_err(|_| "unreadable claim")?
                else {
                    return Err("a saved claim is not an object".into());
                };
                kept.insert("id".into(), at(claim, "id")?.clone());
                saved.push(Value::Object(kept));
            }
            let mut problem = pyjson::Object::default();
            problem.insert("id".into(), subject.clone());
            let found = pre_existing::assessment(&Value::Object(problem), &saved, true)
                .map_err(|_| "unreadable pre-existing entry")?;
            Ok(text(&found, "outcome")?.into())
        }
        other => Err(format!("unknown unit kind {other}")),
    }
}

/// What one round's units came to for the candidate second grader.
#[derive(Default)]
struct Round {
    errors: usize,
    error_batches: BTreeSet<BatchId>,
    batches: usize,
    assessed: usize,
    scored: usize,
    caught: Vec<String>,
    missed: Vec<String>,
    unscored_errors: Vec<String>,
    false_alarms: Vec<String>,
    new_disputes: Vec<String>,
}

impl Round {
    fn disagreements(&self) -> usize {
        self.caught.len() + self.false_alarms.len() + self.new_disputes.len()
    }
}

fn score(saved: &Path, candidate: Option<&Path>) -> R<Round> {
    let (sample, _) = read(&saved.join("sample.json"))?;
    let (grades, grades_hash) = read(&saved.join("grades.json"))?;
    if text(at(&sample, "grades")?, "sha256")? != grades_hash {
        return Err("grades.json is not the file the sample pins".into());
    }
    let (comparison, _) = read(&saved.join("comparison.json"))?;
    let (reconciliation, _) = read(&saved.join("reconciliation.json"))?;
    let mut fingerprints = BTreeMap::new();
    for batch in list(&grades, "batches")? {
        fingerprints.insert(batch_of(batch)?, text(batch, "input_fingerprint")?);
    }
    let mut december = BTreeMap::new();
    for row in list(&comparison, "units")? {
        let result = text(at(row, "second")?, "result")?;
        december.insert(text(row, "id")?, (result, at(row, "agreement")?.truthy()));
    }
    let mut findings = BTreeMap::new();
    for row in list(&reconciliation, "decisions")? {
        findings.insert(text(row, "unit")?, text(row, "finding")?);
    }
    let mut round = Round::default();
    let mut assessments = BTreeMap::new();
    for batch in list(&sample, "batches")? {
        let batch = batch_of(batch)?;
        let fingerprint = fingerprints.get(&batch).ok_or("a batch has no grade")?;
        let found = assessment(candidate.unwrap_or(saved), &batch, fingerprint)?;
        round.batches += 1;
        round.assessed += usize::from(found.is_some());
        assessments.insert(batch, found);
    }
    for unit in list(&sample, "units")? {
        let id = text(unit, "id")?;
        let batch = batch_of(unit)?;
        let finding = findings.get(id).copied();
        if finding == Some("first-error") {
            round.errors += 1;
            round.error_batches.insert(batch.clone());
        }
        let Some(assessment) = assessments.get(&batch).and_then(Option::as_ref) else {
            if finding == Some("first-error") {
                round.unscored_errors.push(id.into());
            }
            continue;
        };
        let attempt = at(unit, "attempt")?;
        let review = list(assessment, "reviews")?
            .iter()
            .find(|review| at(review, "attempt_id").is_ok_and(|had| had.py_eq(attempt)))
            .ok_or_else(|| format!("{id}: no such review"))?;
        let given = result(unit, review).map_err(|error| format!("{id}: {error}"))?;
        let first = text(at(unit, "first")?, "result")?;
        let agrees = given == first;
        if candidate.is_none() && december.get(id) != Some(&(given.as_str(), agrees)) {
            return Err(format!("{id}: not the result the saved comparison holds"));
        }
        round.scored += 1;
        let line = format!("{id}: {first} -> {given}");
        match (finding, agrees) {
            (Some("first-error"), false) => round.caught.push(line),
            (Some("first-error"), true) => round.missed.push(line),
            (Some("first-correct"), false) => round.false_alarms.push(line),
            (None, false) => round.new_disputes.push(line),
            (Some("first-correct") | None, true) => {}
            (Some(other), _) => return Err(format!("{id}: unknown finding {other}")),
        }
    }
    Ok(round)
}

fn require(holds: bool, what: &str) -> R<()> {
    if holds {
        Ok(())
    } else {
        Err(format!("check failed: {what}"))
    }
}

fn show(title: &str, lines: &[String]) {
    println!("  {title}: {}", lines.len());
    for line in lines {
        println!("    {line}");
    }
}

fn run() -> R<()> {
    let mut candidates = BTreeMap::new();
    for argument in std::env::args().skip(1) {
        let (key, directory) = argument.split_once('=').ok_or("expected KEY=AUDIT_DIR")?;
        require(
            ROUNDS.iter().any(|(known, ..)| *known == key),
            "a known round key",
        )?;
        candidates.insert(key.to_string(), PathBuf::from(directory));
    }
    let december = candidates.is_empty();
    let mut rounds = BTreeMap::new();
    for (key, folder, name) in ROUNDS {
        if !december && !candidates.contains_key(key) {
            continue;
        }
        let round = score(
            &Path::new(folder).join(name),
            candidates.get(key).map(PathBuf::as_path),
        )?;
        println!(
            "{key} ({name}): {} of {} batches assessed, {} units scored",
            round.assessed, round.batches, round.scored
        );
        println!("  disagreements: {}", round.disagreements());
        show("confirmed errors caught", &round.caught);
        show("confirmed errors missed", &round.missed);
        show("confirmed errors not assessed", &round.unscored_errors);
        if december {
            println!("  false alarms: {}", round.false_alarms.len());
        } else {
            show("false alarms", &round.false_alarms);
            show(
                "disputes the December second grader did not raise, with no owner answer",
                &round.new_disputes,
            );
        }
        rounds.insert(key, round);
    }
    let caught: usize = rounds.values().map(|round| round.caught.len()).sum();
    if december {
        let first = &rounds[STAGE_1];
        let errors: usize = rounds.values().map(|round| round.errors).sum();
        let stage_2: usize = rounds
            .iter()
            .filter(|(key, _)| **key != STAGE_1)
            .map(|(_, round)| round.error_batches.len())
            .sum();
        require(first.scored == STAGE_1_CLAIMS, "111 stage 1 claims")?;
        require(first.batches == STAGE_1_BATCHES, "46 stage 1 batches")?;
        require(
            first.disagreements() == DECEMBER_DISAGREEMENTS,
            "34 stage 1 disagreements",
        )?;
        require(
            first.false_alarms.len() == DECEMBER_FALSE_ALARMS,
            "33 stage 1 false alarms",
        )?;
        require(stage_2 == STAGE_2_BATCHES, "28 stage 2 batches")?;
        require(errors == CONFIRMED_ERRORS, "56 confirmed errors")?;
        require(caught == CONFIRMED_ERRORS, "56 confirmed errors flagged")?;
        println!("The December second grader's saved verdicts reproduce every fixed count.");
        return Ok(());
    }
    let verdict = |passed: bool| if passed { "PASS" } else { "FAIL" };
    if let Some(first) = rounds.get(STAGE_1) {
        if first.scored == STAGE_1_CLAIMS {
            let alarms = first.false_alarms.len();
            println!(
                "Stage 1: {alarms} false alarms, at most {MAX_FALSE_ALARMS} allowed: {}",
                verdict(alarms <= MAX_FALSE_ALARMS)
            );
        } else {
            println!(
                "Stage 1 is incomplete: {} of {STAGE_1_CLAIMS} claims scored; no pass or failure",
                first.scored
            );
        }
    }
    let answered: usize = rounds
        .values()
        .map(|round| round.caught.len() + round.missed.len())
        .sum();
    if answered == CONFIRMED_ERRORS {
        println!(
            "Both stages: {caught} of {CONFIRMED_ERRORS} confirmed errors caught, at least {MIN_ERRORS_CAUGHT} \
             needed: {}",
            verdict(caught >= MIN_ERRORS_CAUGHT)
        );
    } else {
        println!(
            "Confirmed errors: {caught} caught of {answered} assessed, of {CONFIRMED_ERRORS}; no pass or failure yet"
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("second_grader_score: {error}");
            ExitCode::FAILURE
        }
    }
}
