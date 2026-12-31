mod breaker;
mod digest;
pub(crate) use digest::verify_markdown;
pub use digest::{render_digest, subscription};

use super::*;
use crate::sha256::hex_digest;
use std::collections::{BTreeMap, BTreeSet};

pub const POLICY: &str = "bench/grading/delegation.v4.json";
const POLICY_HASH: &str = "81207bde4b5a0c5c6f87103f364aec7e6dfc2a60e33ce5371a6b2e472aa945d7";

pub fn adopted(repo: &Repo) -> Py<Value> {
    let path = repo.join(POLICY);
    if repo.digest(&path)? != POLICY_HASH {
        return Err(Raised::Value(
            "policy v4 differs from the adopted terms".into(),
        ));
    }
    let value = repo.load(&path)?;
    if !pinned(repo, item(&value, "receipt")?)? {
        return Err(Raised::Value(
            "policy v4 adoption receipt missing or changed".into(),
        ));
    }
    Ok(value)
}

pub fn audit_calls(seed: &str, names: &BTreeSet<String>) -> BTreeSet<String> {
    let mut ranked: Vec<_> = names
        .iter()
        .map(|name| (hex_digest(format!("{seed}:{name}").as_bytes()), name))
        .collect();
    ranked.sort();
    ranked
        .into_iter()
        .take(5)
        .map(|(_, name)| name.clone())
        .collect()
}

fn local(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub fn audit_roster(opening: &Value) -> Py<BTreeSet<String>> {
    if item(opening, "seed")?
        .as_str()
        .is_none_or(|s| s.trim().is_empty())
    {
        return Err(Raised::Value("v4 needs a round seed".into()));
    }
    let mut names = BTreeSet::new();
    for ruling in array(opening, "rulings")? {
        let name = ruling.as_str().unwrap_or_default();
        if !local(name) || !names.insert(name.to_string()) {
            return Err(Raised::Value("invalid or duplicate v4 ruling name".into()));
        }
    }
    if names.is_empty() {
        return Err(Raised::Value("empty v4 ruling roster".into()));
    }
    Ok(names)
}

fn blind(opening: &Value, before: &Value) -> Py<bool> {
    let names = audit_roster(opening)?;
    let name = item(before, "ruling")?.as_str().unwrap_or_default();
    if !names.contains(name) {
        return Err(Raised::Value("ruling was not registered at opening".into()));
    }
    Ok(audit_calls(&item(opening, "seed")?.py_str(), &names).contains(name))
}

/// Whether the v4 round that `before` opened under reserves it as one of the owner's blind audit calls.
pub fn reserved(repo: &Repo, before: &Value) -> Py<bool> {
    blind(&load(repo, item(before, "round_opening")?)?, before)
}

fn array<'a>(value: &'a Value, key: &str) -> Py<&'a [Value]> {
    item(value, key)?
        .as_array()
        .ok_or_else(|| Raised::Value(format!("v4 {key} must be a list")))
}

fn pinned(repo: &Repo, pin: &Value) -> Py<bool> {
    let Some(path) = pin
        .as_object()
        .and_then(|p| p.get("path"))
        .and_then(Value::as_str)
    else {
        return Ok(false);
    };
    let source = repo.join(path);
    Ok(!path.split('/').any(|part| matches!(part, "" | "." | ".."))
        && crate::pyfs::resolve(source.as_bytes()) == source.as_bytes()
        && record::pinned(repo, pin)?)
}

fn load(repo: &Repo, pin: &Value) -> Py<Value> {
    if !pinned(repo, pin)? {
        return Err(Raised::Value("missing or changed v4 receipt".into()));
    }
    repo.load(&repo.path(item(pin, "path")?)?)
}

pub fn tier_name(tier: v4::Tier, answer: &Value) -> Py<&'static str> {
    Ok(if pyvalue::is(item(answer, "outcome")?, "problem") {
        "new-problem"
    } else if tier == v4::Tier::Panel {
        "panel"
    } else {
        "unanimous"
    })
}

pub fn proof(repo: &Repo, before: &Value) -> Py<bool> {
    let Value::Object(proof) = get(before, "proof")? else {
        return Ok(false);
    };
    let Some(pin) = proof.get("source") else {
        return Ok(false);
    };
    let Some(kind) = proof.get("kind").and_then(Value::as_str) else {
        return Ok(false);
    };
    let Some(name) = item(before, "ruling")?.as_str().filter(|s| local(s)) else {
        return Ok(false);
    };
    let opening = item(item(before, "round_opening")?, "path")?.py_str();
    let folder = summary::parent(&opening);
    let expected = format!("{folder}/cases/{name}/proof.md");
    if !pyvalue::is(get(pin, "path")?, &expected) || !pinned(repo, pin)? {
        return Ok(false);
    }
    let content = pyvalue::read_text(&repo.join(&expected))?;
    Ok(match kind {
        "code-trace" => !content.trim().is_empty(),
        "reproduction" => get(item(item(before, "filing")?, "revision")?, "head")?
            .as_str()
            .is_some_and(|head| {
                head.len() == 40
                    && head.bytes().all(|b| b.is_ascii_hexdigit())
                    && content
                        .split(|c: char| !c.is_ascii_hexdigit())
                        .any(|part| part == head)
            }),
        _ => false,
    })
}

pub(crate) fn independent(before: &Value) -> Py<bool> {
    let (_, first) = record::recommender(before)?;
    if record::same_family(before)? {
        return Ok(false);
    }
    let mut roles = BTreeSet::new();
    for answer in array(before, "answers")? {
        let role = item(answer, "by")?
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if role.is_empty() || !roles.insert(role.clone()) {
            return Ok(false);
        }
        let blind = role != "recommender";
        if !matches!(item(answer, "blind")?, Value::Bool(flag) if *flag == blind) {
            return Ok(false);
        }
        for key in ["model", "family"] {
            let Some(a) = get(answer, key)?.as_str() else {
                return Ok(false);
            };
            let Some(b) = get(&first, key)?.as_str() else {
                return Ok(false);
            };
            if a.trim().is_empty() || blind && a.trim().eq_ignore_ascii_case(b.trim()) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

#[derive(PartialEq, Debug)]
pub(super) enum Reading {
    Unread,
    Read,
    Vetoed,
}

pub(crate) fn veto_outcome(kind: &str, outcome: &str) -> bool {
    matches!(
        (kind, outcome),
        (
            "candidate",
            "problem" | "suggestion" | "minor-defect" | "refuted" | "outside-scope" | "unproven"
        ) | ("pre-existing-admission", "admitted" | "not-admitted")
            | ("band", "serious" | "other-material")
            | (
                "reconciliation",
                "first-error" | "first-correct" | "undetermined"
            )
    )
}

fn valid_veto(veto: &Value, round: &Value, row: &Value) -> Py<bool> {
    let outcome = item(veto, "outcome")?;
    Ok(item(veto, "settlement")?.py_eq(item(row, "after")?)
        && item(veto, "round")?.py_eq(round)
        && pyvalue::is(item(veto, "settled_by")?, "owner")
        && item(veto, "target")?.py_eq(item(row, "target")?)
        && item(veto, "ruling")?.py_eq(item(row, "name")?)
        && item(veto, "before")?.py_eq(item(row, "before")?)
        && !outcome.py_eq(item(row, "outcome")?)
        && veto_outcome(
            item(row, "type")?.as_str().unwrap_or_default(),
            outcome.as_str().unwrap_or_default(),
        )
        && item(veto, "reason")?
            .as_str()
            .is_some_and(|s| !s.trim().is_empty()))
}

pub(crate) const SAMPLE_INTERVAL: usize = 5;
pub(crate) const VETO_LIMIT: usize = 2;

fn full_read(before: &Value, tier: &str, first: bool) -> Py<bool> {
    if first || tier != "unanimous" {
        return Ok(true);
    }
    for a in array(before, "answers")? {
        if get(a, "rule_gap")?.truthy() || get(a, "conflict")?.truthy() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn previous_setup<'a>(
    history: impl DoubleEndedIterator<Item = &'a Pair>,
    kind: &Value,
    tier: &str,
) -> Py<Option<(Value, Vec<Value>)>> {
    for prior in history.rev() {
        if prior.after.truthy()
            && item(&prior.before, "decision_type")?.py_eq(kind)
            && v3::settled_by_agents(prior)?
            && pyvalue::is(get(&prior.after, "tier")?, tier)
        {
            return setup(&prior.before).map(Some);
        }
    }
    Ok(None)
}

fn receipts_by_path<'a>(
    repo: &Repo,
    receipt: &'a Value,
    key: &str,
) -> Py<BTreeMap<String, &'a Value>> {
    let mut pins = BTreeMap::new();
    for pin in array(receipt, key)? {
        if !pinned(repo, pin)? || pins.insert(item(pin, "path")?.py_str(), pin).is_some() {
            return Err(Raised::Value(format!(
                "missing, duplicate or changed {key} record"
            )));
        }
    }
    Ok(pins)
}

pub(crate) fn check_receipt(repo: &Repo, opening: &Value, receipt: &Value) -> Py<()> {
    let pairs = summary::ordered_records(repo)?;
    reviewed(repo, opening, receipt, &pairs).map(|_| ())
}

fn reviewed(
    repo: &Repo,
    opening_pin: &Value,
    receipt: &Value,
    pairs: &[Pair],
) -> Py<BTreeMap<String, Reading>> {
    let opening = load(repo, opening_pin)?;
    let round = item(&opening, "round")?;
    let invalid = || Raised::Value(format!("invalid ratification for {}", round.py_str()));
    let policy = item(receipt, "policy")?;
    if !item(receipt, "round")?.py_eq(round)
        || !policy.py_eq(item(&opening, "policy")?)
        || !pyvalue::is(item(policy, "path")?, POLICY)
        || !pyvalue::is(item(policy, "sha256")?, POLICY_HASH)
        || !pinned(repo, policy)?
        || item(receipt, "answer")?
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(invalid());
    }
    let digest = load(repo, item(receipt, "digest")?)?;
    let mut roster = if array(&opening, "rulings")?.is_empty() {
        BTreeSet::new()
    } else {
        audit_roster(&opening)?
    };
    let blind = audit_calls(&item(&opening, "seed")?.py_str(), &roster);
    let folder = summary::parent(item(opening_pin, "path")?.as_str().ok_or_else(invalid)?);
    let mut records = BTreeMap::new();
    let mut earlier = None;
    for (index, pair) in pairs
        .iter()
        .enumerate()
        .filter(|(_, p)| p.round.py_eq(round))
    {
        if !pair.opening.py_eq(opening_pin)
            || !item(&pair.before, "round_opening")?.py_eq(opening_pin)
            || records
                .insert(item(&pair.before, "ruling")?.py_str(), pair)
                .is_some()
        {
            return Err(invalid());
        }
        if earlier.is_none() {
            earlier = Some(opening_rounds(repo, index, pairs)?);
        }
    }
    if !pinned(repo, item(&digest, "digest")?)? || records.len() != roster.len() {
        return Err(invalid());
    }
    let closed = earlier.unwrap_or_default();
    let history = pairs
        .iter()
        .filter(|p| closed.iter().any(|r| r.py_eq(&p.round)));
    let mut accepted = receipts_by_path(repo, receipt, "settled")?;
    let mut answers = receipts_by_path(repo, receipt, "owner_answers")?;
    let mut vetoes = receipts_by_path(repo, &digest, "vetoes")?;
    let mut readings = BTreeMap::new();
    let mut counts = BTreeMap::new();
    let mut candidates = Vec::new();
    for row in array(&digest, "entries")? {
        let name = item(row, "name")?.as_str().ok_or_else(invalid)?;
        let pair = records.get(name).ok_or_else(invalid)?;
        let before = item(row, "before")?;
        let kind = item(row, "type")?.as_str().ok_or_else(invalid)?;
        let tier = item(row, "tier")?.as_str().ok_or_else(invalid)?;
        if !roster.remove(name)
            || (tier == "blind") != blind.contains(name)
            || !pyvalue::is(item(&pair.before, "decision_type")?, kind)
            || !item(&pair.before, "target")?.py_eq(item(row, "target")?)
            || pair.path != format!("{folder}/rulings/{name}.before.json")
            || !pyvalue::is(item(before, "path")?, &pair.path)
            || !pinned(repo, before)?
        {
            return Err(invalid());
        }
        let after_path = format!("{folder}/rulings/{name}.after.json");
        let after = &pair.after;
        if matches!(tier, "blind" | "owner") {
            if let Some(pin) = answers.remove(&after_path) {
                if !load(repo, pin)?.py_eq(after) {
                    return Err(invalid());
                }
            } else if tier == "blind" {
                return Err(invalid());
            }
            if pyvalue::has(row, "after")?
                || after.truthy()
                    && (!pyvalue::is(item(after, "settled_by")?, "owner")
                        || !item(after, "before")?.py_eq(before)
                        || !item(after, "contract")?.py_eq(&Value::Int("2".into())))
            {
                return Err(invalid());
            }
            continue;
        }
        let settlement = item(row, "after")?;
        let setup = setup(&pair.before)?;
        let first = previous_setup(history.clone(), item(row, "type")?, tier)?
            .is_none_or(|old| !same_setup(&old, &setup));
        let full =
            full_read(&pair.before, tier, first)? || pyvalue::is(item(row, "outcome")?, "admitted");
        if !matches!(tier, "unanimous" | "panel" | "new-problem")
            || !matches!(item(row, "full")?, Value::Bool(value) if *value == full)
            || !pyvalue::is(item(settlement, "path")?, &after_path)
            || !load(repo, settlement)?.py_eq(after)
            || !pyvalue::is(item(after, "settled_by")?, "agents")
            || !pyvalue::is(item(after, "state")?, "provisional")
            || !item(after, "policy")?.py_eq(policy)
            || !item(after, "before")?.py_eq(before)
            || !item(after, "tier")?.py_eq(item(row, "tier")?)
            || !item(after, "outcome")?.py_eq(item(row, "outcome")?)
        {
            return Err(invalid());
        }
        let veto_path = format!("{folder}/vetoes/{name}.json");
        let reading = if let Some(pin) = vetoes.remove(&veto_path) {
            let veto = load(repo, pin)?;
            if !valid_veto(&veto, round, row)? {
                return Err(invalid());
            }
            *counts.entry(kind).or_insert(0usize) += 1;
            Reading::Vetoed
        } else {
            if pyvalue::is_file(&repo.join(&veto_path))
                || !accepted
                    .remove(&after_path)
                    .is_some_and(|pin| pin.py_eq(settlement))
            {
                return Err(invalid());
            }
            if !full {
                candidates.push((item(before, "sha256")?.py_str(), name, kind));
            }
            Reading::Read
        };
        readings.insert(name.to_owned(), reading);
    }
    if !roster.is_empty() || !accepted.is_empty() || !answers.is_empty() || !vetoes.is_empty() {
        return Err(invalid());
    }
    check_reads(&mut readings, candidates, &counts, item(&digest, "read")?)?;
    verify_markdown(repo, folder, &round.py_str(), &digest).map_err(Raised::Value)?;
    Ok(readings)
}

fn check_reads(
    readings: &mut BTreeMap<String, Reading>,
    mut candidates: Vec<(String, &str, &str)>,
    counts: &BTreeMap<&str, usize>,
    saved: &Value,
) -> Py<()> {
    candidates.retain(|(_, _, kind)| counts.get(kind).copied().unwrap_or_default() < VETO_LIMIT);
    candidates.sort();
    for (i, (_, name, _)) in candidates.iter().enumerate() {
        if i % SAMPLE_INTERVAL != 0 {
            readings.insert(name.to_string(), Reading::Unread);
        }
    }
    let read = Value::Array(
        readings
            .iter()
            .filter(|(_, r)| **r != Reading::Unread)
            .map(|(n, _)| pyvalue::text(n))
            .collect(),
    );
    if !read.py_eq(saved) {
        return Err(Raised::Value(
            "digest read list differs from the required full review and sample".into(),
        ));
    }
    Ok(())
}

pub(super) fn ratification(
    repo: &Repo,
    before: &Value,
    after: &Value,
    receipt_pin: &Value,
) -> Py<Reading> {
    let pairs = summary::ordered_records(repo)?;
    let opening = item(before, "round_opening")?;
    let receipt = load(repo, receipt_pin)?;
    let mut readings = reviewed(repo, opening, &receipt, &pairs)?;
    if pairs
        .iter()
        .any(|p| p.before.py_eq(before) && p.after.py_eq(after))
        && let Some(reading) = readings.remove(&item(before, "ruling")?.py_str())
    {
        return Ok(reading);
    }
    Err(Raised::Value("not a ratified settlement".into()))
}

fn reopened(repo: &Repo, opening: &Value, kind: &Value, paused: &Value) -> Py<bool> {
    let Some(pin) = get(opening, "reopen")?
        .as_object()
        .and_then(|o| o.get(&kind.py_str()))
    else {
        return Ok(false);
    };
    let answer = load(repo, pin)?;
    Ok(pyvalue::is(get(&answer, "settled_by")?, "owner")
        && get(&answer, "round")?.py_eq(paused)
        && get(&answer, "decision_type")?.py_eq(kind)
        && pyvalue::is(get(&answer, "outcome")?, "reopen")
        && get(&answer, "answer")?
            .as_str()
            .is_some_and(|s| !s.trim().is_empty()))
}

fn history(
    repo: &Repo,
    policy: &v4::Policy,
    pairs: &[Pair],
    pos: usize,
    gates: &v4::Gates,
    tier: &str,
    reasons: &mut Vec<String>,
) -> Py<bool> {
    let pair = &pairs[pos];
    let kind = item(&pair.before, "decision_type")?;
    let closed = opening_rounds(repo, pos, pairs)?;
    let history: Vec<_> = pairs
        .iter()
        .filter(|p| closed.iter().any(|round| round.py_eq(&p.round)))
        .cloned()
        .collect();
    let mut targets = BTreeSet::new();
    let (mut passed, mut stands) = (0, 0);
    let last = previous_setup(history.iter(), kind, tier)?;
    let mut readings = BTreeMap::new();
    let mut previous_round = None;
    for (i, prior) in history.iter().enumerate() {
        if previous_round != prior.round.as_str() {
            previous_round = prior.round.as_str();
            readings.clear();
            if prior.opening.truthy()
                && let Some(policy) = load(repo, &prior.opening)?
                    .as_object()
                    .and_then(|o| o.get("policy"))
                && pyvalue::is(get(policy, "path")?, POLICY)
            {
                let sheet =
                    repo.load(&repo.join(&format!("{}/round.json", summary::parent(&prior.path))))?;
                let ratification = get(&sheet, "ratification")?;
                if ratification.truthy() {
                    let receipt = load(repo, ratification)?;
                    readings = reviewed(repo, &prior.opening, &receipt, pairs)?;
                }
            }
        }
        if !prior.after.truthy() {
            continue;
        }
        let agents = v3::settled_by_agents(prior)?;
        if !item(&prior.before, "decision_type")?.py_eq(kind) {
            continue;
        }
        let read = if agents && get(&prior.after, "tier")?.truthy() {
            readings
                .remove(&item(&prior.before, "ruling")?.py_str())
                .ok_or_else(|| Raised::Value("missing v4 ratification".into()))?
        } else {
            Reading::Unread
        };
        let vetoed = read == Reading::Vetoed;
        if !summary::eligible(&prior.before)? || !independent(&prior.before)? {
            continue;
        }
        let counted = match v4::count(repo, policy, i, &history, gates)? {
            v4::Counted::Unread if read != Reading::Unread => v4::choose(
                repo,
                policy,
                &prior.before,
                gates,
                vec![prior.after.clone()],
            )?,
            counted => counted,
        };
        if let v4::Counted::Passed {
            tier: prior_tier,
            settled,
            stands: stood,
            ..
        } = counted
        {
            if tier_name(prior_tier, &settled)? != tier {
                continue;
            }
            passed += 1;
            let changed = vetoed || agents && v3::changed(repo, i, &history, None)?;
            stands += u64::from(stood && !changed);
            targets.insert(item(&prior.before, "target")?.py_str());
        }
    }
    let bar = if tier == "unanimous" {
        &policy.sampled
    } else {
        &policy.in_full
    };
    if !bar.met(passed, targets.len() as u64, stands) {
        reasons.push(format!(
            "{tier} entry bar not met: {stands}/{passed} standing across {} targets",
            targets.len()
        ));
    }
    let opening = load(repo, &pair.opening)?;
    for (held, round) in breaker::inherited(repo, &opening)? {
        if pyvalue::is(kind, &held) {
            reasons.push(format!(
                "two vetoes in {round} paused this decision type pending owner reopening"
            ));
        }
    }
    let current = setup(&pair.before)?;
    Ok(last.is_none_or(|prior| !same_setup(&prior, &current)))
}

pub(super) fn route(
    repo: &Repo,
    before: &Value,
    policy: &v4::Policy,
    pairs: Option<&[Pair]>,
    before_path: Option<&PyPath>,
) -> Py<Routed> {
    let mut result = Routed {
        version: 4,
        level: 0,
        reasons: vec![],
        withheld: vec![],
        selection: None,
    };
    let owned;
    let pairs = if let Some(p) = pairs {
        p
    } else {
        owned = summary::records(repo)?;
        &owned
    };
    let Some(pos) = position(repo, before, pairs, before_path)? else {
        result.reasons.push("v4 needs a recorded round".into());
        result.withheld.clone_from(&result.reasons);
        return Ok(result);
    };
    if !pairs[pos].before.py_eq(before) || !pairs[pos].opening.py_eq(item(before, "round_opening")?)
    {
        return Err(Raised::Value(
            "v4 ruling differs from its round record".into(),
        ));
    }
    let opening = load(repo, item(before, "round_opening")?)?;
    match blind(&opening, before) {
        Ok(false) => {}
        other => {
            let reason = match other {
                Err(e) => e.describe(),
                _ => "blind audit call reserved for the owner".into(),
            };
            result.withheld.push(reason.clone());
            result.reasons.push(reason);
            return Ok(result);
        }
    }
    let kind = item(before, "decision_type")?;
    let Some(gates) = policy
        .gates
        .iter()
        .find(|(k, _)| pyvalue::is(kind, k))
        .and_then(|(_, g)| g.as_ref())
    else {
        result
            .reasons
            .push(format!("{} stays with the owner", kind.py_str()));
        return Ok(result);
    };
    if !independent(before)? {
        result
            .reasons
            .push("blind answers require independent model families".into());
        return Ok(result);
    }
    if let Some(reason) = filing_fault(repo, before, kind)? {
        result.reasons.push(reason);
    } else if pyvalue::is(kind, BAND) {
        result.reasons.extend(band_reasons(repo, pairs, pos)?);
    } else if pyvalue::is(kind, RECONCILIATION) && filed_audit(repo, before)?.is_none() {
        result.reasons.push(UNREADABLE_AUDIT.into());
    }
    match v4::choose(repo, policy, before, gates, vec![])? {
        v4::Counted::Passed { tier, settled, .. } => {
            let name = tier_name(tier, &settled)?;
            if name == "new-problem" && !proof(repo, before)? {
                result
                    .reasons
                    .push("new problem needs a pinned reproduction or code trace".into());
            }
            if pyvalue::is(item(&settled, "outcome")?, NOT_NEEDED) {
                result
                    .reasons
                    .push("owner decides whether a label is needed".into());
            }
            let first = history(repo, policy, pairs, pos, gates, name, &mut result.reasons)?;
            let full = full_read(before, name, first)?;
            result.selection = Some(Selection {
                answer: settled,
                tier: name,
                full,
            });
        }
        v4::Counted::Owner { reasons, .. } => result.reasons.extend(reasons),
        _ => result.reasons.push("no eligible decision".into()),
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture(Repo);

    impl Fixture {
        fn new() -> Self {
            let dir = crate::test_scratch("delegation").join(crate::evidence::random_name("v4-"));
            fs::create_dir_all(&dir).unwrap();
            Self(Repo::new(dir.as_os_str().as_encoded_bytes()))
        }

        fn save(&self, name: &str, content: &str) -> String {
            let path = self.0.join(name).to_path_buf();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
            format!(
                r#"{{"path":"{name}","sha256":"{}"}}"#,
                hex_digest(content.as_bytes())
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.root.to_path_buf());
        }
    }

    fn json(raw: &str) -> Value {
        pyvalue::loads(raw).unwrap()
    }

    #[test]
    fn audit_is_blind_even_when_the_roster_is_short_or_invalid() {
        let before = json(r#"{"ruling":"one"}"#);
        let opening = |rulings: &str| json(&format!(r#"{{"seed":"round","rulings":{rulings}}}"#));
        for invalid in [
            r#"["other"]"#,
            r#"["one","one"]"#,
            r#"["one",".."]"#,
            r#""one""#,
            r#"{"one":1}"#,
            "[]",
        ] {
            assert!(blind(&opening(invalid), &before).is_err());
        }
        assert!(blind(&opening(r#"["one","two"]"#), &before).unwrap());
        let names = (1..=6).map(|i| format!("case-{i}")).collect();
        let calls = audit_calls("round", &names);
        assert_eq!(calls.len(), 5);
        assert!(!calls.contains("case-1"));
    }

    #[test]
    fn neither_a_relabelled_model_nor_a_family_alias_is_independent() {
        let answers = |model: &str, family: &str| {
            json(&format!(
                r#"{{"answers":[
            {{"by":"recommender","model":"a-1","family":"A","blind":false}},
            {{"by":"assessor","model":"{model}","family":"{family}","blind":true}}
        ]}}"#
            ))
        };
        assert!(independent(&answers("b-1", "B")).unwrap());
        assert!(!independent(&answers("b-1", " a ")).unwrap());
        assert!(!independent(&answers(" A-1 ", "B")).unwrap());
        assert!(!independent(&answers("b-1", " ")).unwrap());
    }

    #[test]
    fn a_reproduction_binds_the_ruling_and_the_reviewed_head() {
        let f = Fixture::new();
        let head = "a".repeat(40);
        let source = f.save("round/cases/one/proof.md", &format!("fails at {head}"));
        let check = |ruling: &str, revision: &str, kind: &str| {
            let before = json(&format!(
                r#"{{"ruling":"{ruling}","round_opening":{{"path":"round/opening.json"}},
                "filing":{{"revision":{{"head":"{revision}"}}}},"proof":{{"kind":"{kind}","source":{source}}}}}"#
            ));
            proof(&f.0, &before).unwrap()
        };
        assert!(check("one", &head, "reproduction"));
        assert!(!check("one", &"b".repeat(40), "reproduction"));
        assert!(check("one", &head, "code-trace"));
        assert!(!check("two", &head, "code-trace"));
        assert!(!check("one", &head, "note"));
    }

    fn case(n: usize) -> Pair {
        let before = json(&format!(
            r#"{{"ruling":"c{n}","group":"group","decision_type":"candidate",
            "target":"t{}","reviews":null,"rulings":"index.json","clauses":null,
            "contract":2,"reconstructed":false,"answers":[
            {{"by":"recommender","blind":false,"model":"a","family":"A","written":"before-question","outcome":"refuted","reason":"rule"}},
            {{"by":"first","blind":true,"model":"b","family":"B","written":"before-question","outcome":"refuted"}},
            {{"by":"second","blind":true,"model":"b","family":"B","written":"before-question","outcome":"refuted"}}]}}"#,
            n % 4
        ));
        Pair {
            before,
            after: json(r#"{"settled_by":"owner","outcome":"refuted"}"#),
            path: format!("old/rulings/c{n}.before.json"),
            hash: String::new(),
            round: pyvalue::text("old"),
            opened: Value::Null,
            closed: Value::Bool(true),
            opening: Value::Null,
            declared: None,
        }
    }

    fn field(row: &mut Value, key: &str, value: Value) {
        let Value::Object(obj) = row else {
            panic!("expected an object")
        };
        obj.insert(key.into(), value);
    }

    #[test]
    fn a_veto_must_reverse_the_same_settlement_to_a_supported_owner_outcome() {
        let round = pyvalue::text("old");
        let row = json(
            r#"{"name":"one","target":"task","type":"candidate","outcome":"refuted","before":"b","after":"a"}"#,
        );
        let veto = json(
            r#"{"round":"old","ruling":"one","target":"task","before":"b","settlement":"a","settled_by":"owner","outcome":"suggestion","reason":"Not a fault."}"#,
        );
        assert!(valid_veto(&veto, &round, &row).unwrap());
        for (key, value) in [
            ("outcome", "serious"),
            ("outcome", "refuted"),
            ("target", "other"),
            ("before", "other"),
            ("settlement", "other"),
            ("ruling", "two"),
            ("settled_by", "agents"),
            ("reason", " "),
        ] {
            let mut changed = veto.clone();
            field(&mut changed, key, pyvalue::text(value));
            assert!(
                !valid_veto(&changed, &round, &row).unwrap(),
                "{key}={value}"
            );
        }
    }

    #[test]
    fn only_the_hash_sample_counts_until_the_type_is_paused() {
        let check = |vetoes, saved| {
            let mut rows = BTreeMap::new();
            let mut sample = Vec::new();
            for (hash, name) in ["f", "b", "a", "c", "d", "e"].into_iter().enumerate() {
                rows.insert(name.to_owned(), Reading::Read);
                sample.push((hash.to_string(), name, "candidate"));
            }
            sample.reverse();
            check_reads(
                &mut rows,
                sample,
                &BTreeMap::from([("candidate", vetoes)]),
                &json(saved),
            )?;
            Ok::<_, Raised>(rows)
        };
        let sampled = r#"["e","f"]"#;
        let full = r#"["a","b","c","d","e","f"]"#;
        let readings = check(1, sampled).unwrap();
        assert_eq!(readings["e"], Reading::Read);
        assert_eq!(readings["b"], Reading::Unread);
        assert!(check(1, full).is_err());
        assert!(check(1, r#"["a","f"]"#).is_err());
        assert!(check(2, sampled).is_err());
        assert!(check(2, full).is_ok());
    }

    #[test]
    fn empty_digest_requires_ratification_only_for_prior_agent_settlements() {
        let f = Fixture::new();
        let prior = f.save(
            "old/opening.json",
            &format!(r#"{{"round":"old","policy":{{"path":"{POLICY}"}}}}"#),
        );
        let sheet = f.save(
            "old/rulings/round.json",
            &format!(r#"{{"round":"old","closed":true,"opening":{prior}}}"#),
        );
        let opening = f.save(
            "next/opening.json",
            &format!(r#"{{"round":"next","closed_rounds":[{sheet}]}}"#),
        );
        let empty = json(&format!(
            r#"{{"render_version":2,"opening":{opening},"activity":{{"batches":0,"spentUpperUsd":0}},"entries":[],"vetoes":[]}}"#
        ));
        f.save("old/rulings/one.after.json", r#"{"settled_by":"owner"}"#);
        let (report, _) = render_digest(&f.0, "next", "next", &empty).unwrap();
        assert!(report.contains("No types paused."));
        f.save("old/rulings/two.after.json", r#"{"settled_by":"agents"}"#);
        assert_eq!(
            render_digest(&f.0, "next", "next", &empty).unwrap_err(),
            "value error: missing v4 ratification"
        );
    }

    #[test]
    fn reopening_does_not_restore_vetoed_standing() {
        let f = Fixture::new();
        let repo = &f.0;
        let policy_pin = f.save(
            POLICY,
            include_str!("../../../../bench/grading/delegation.v4.json"),
        );
        let policy = v4::policy(repo, &repo.join(POLICY)).unwrap();
        let gates = policy
            .gates
            .iter()
            .find(|(name, _)| *name == "candidate")
            .unwrap()
            .1
            .as_ref()
            .unwrap();
        f.save(
            "index.json",
            r#"{"rulings":{"c3":{"aliases":[]},"c24":{"aliases":[]}}}"#,
        );
        let mut cases: Vec<_> = (0..20).map(case).collect();
        let names = (0..cases.len())
            .map(|n| format!("c{n}"))
            .collect::<BTreeSet<_>>();
        let blind = audit_calls("0", &names);
        let roster = names
            .into_iter()
            .map(|n| format!(r#""{n}""#))
            .collect::<Vec<_>>()
            .join(",");
        let opening = f.save(
            "old/opening.json",
            &format!(r#"{{"round":"old","policy":{policy_pin},"source_commit":"{}","closed_rounds":[],"seed":"0","rulings":[{roster}]}}"#, "c".repeat(40)),
        );
        let mut answers = Vec::new();
        let (mut entries, mut vetoes, mut settled) = (Vec::new(), Vec::new(), Vec::new());
        for (n, pair) in cases.iter_mut().enumerate() {
            field(
                &mut pair.before,
                "case",
                json(&f.save(&format!("old/cases/c{n}.md"), "Neutral case")),
            );
            pair.opening = json(&opening);
            field(&mut pair.before, "round_opening", json(&opening));
            let before = f.save(
                &pair.path,
                &crate::pyjson::dumps(&pair.before, &Default::default()),
            );
            if n >= 4 {
                let tier = if blind.contains(&format!("c{n}")) {
                    "blind"
                } else {
                    "owner"
                };
                let after = format!(
                    r#"{{"contract":2,"ruling":"c{n}","before":{before},"settled_by":"owner","outcome":"refuted"}}"#
                );
                pair.after = json(&after);
                answers.push(f.save(&format!("old/rulings/c{n}.after.json"), &after));
                entries.push(format!(r#"{{"before":{before},"name":"c{n}","target":"t{}","type":"candidate","tier":"{tier}","reason":"pending"}}"#, n%4));
                continue;
            }
            let after = format!(
                r#"{{"before":{before},"policy":{policy_pin},"ruling":"c{n}","tier":"unanimous","outcome":"refuted","settled_by":"agents","state":"provisional"}}"#
            );
            pair.after = json(&after);
            let pin = f.save(&format!("old/rulings/c{n}.after.json"), &after);
            entries.push(format!(
                r#"{{"before":{before},"after":{pin},"name":"c{n}","target":"t{n}",
                "type":"candidate","tier":"unanimous","full":true,"outcome":"refuted","reason":"rule"}}"#
            ));
            if n < 2 {
                let review = format!(
                    r#"{{"round":"old","ruling":"c{n}","settlement":{pin},"before":{before},
                    "target":"t{n}","settled_by":"owner","outcome":"suggestion","reason":"misread"}}"#
                );
                vetoes.push(f.save(&format!("old/vetoes/c{n}.json"), &review));
            } else {
                settled.push(pin);
            }
        }
        let mut manifest = json(&format!(
            r#"{{"activity":{{"batches":0,"spentUpperUsd":0}},"entries":[{}],"vetoes":[{}],"read":["c0","c1","c2","c3"]}}"#,
            entries.join(","),
            vetoes.join(",")
        ));
        let (report, _) = render_digest(repo, "old", "old", &manifest).unwrap();
        let digest = f.save("old/digest.md", &report);
        field(&mut manifest, "digest", json(&digest));
        let manifest = f.save(
            "old/digest.json",
            &crate::pyjson::dumps(&manifest, &Default::default()),
        );
        let receipt=f.save("old/ratification.json",&format!(
            r#"{{"round":"old","policy":{policy_pin},"digest":{manifest},"answer":"yes","settled":[{}],"owner_answers":[{}]}}"#,
            settled.join(","),answers.join(",")
        ));
        let sheet = f.save(
            "old/rulings/round.json",
            &format!(r#"{{"round":"old","closed":true,"ratification":{receipt}}}"#),
        );
        let review = f.save(
            "review/rulings/round.json",
            r#"{"round":"review","closed":true}"#,
        );
        let open = |cases: &mut Vec<Pair>, reopen: &str| {
            let snapshot = format!(
                r#"{{"round":"next","source_commit":"{}","closed_rounds":[{sheet},{review}],"reopen":{reopen}}}"#,
                "c".repeat(40)
            );
            let opening = f.save(&format!("next/opening-{}.json", cases.len()), &snapshot);
            let mut current = case(23);
            current.round = pyvalue::text("next");
            current.opening = json(&opening);
            field(
                &mut current.before,
                "round_opening",
                current.opening.clone(),
            );
            cases.push(current);
        };
        let check = |cases: &[Pair]| {
            let mut reasons = Vec::new();
            let full = history(
                repo,
                &policy,
                cases,
                cases.len() - 1,
                gates,
                "unanimous",
                &mut reasons,
            )
            .unwrap();
            (full, reasons)
        };
        open(&mut cases, "{}");
        let (full, reasons) = check(&cases);
        assert!(!full);
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].contains("two vetoes"));
        let mut queued = json(&format!(
            r#"{{"activity":{{"batches":0,"spentUpperUsd":0}},"entries":[{}],"vetoes":[],"read":[]}}"#,
            entries.last().unwrap()
        ));
        let Value::Object(obj) = &mut queued else {
            unreachable!()
        };
        let Value::Array(rows) = obj.get_mut("entries").unwrap() else {
            unreachable!()
        };
        field(&mut rows[0], "tier", pyvalue::text("owner"));
        field(&mut rows[0], "reason", pyvalue::text(&reasons[0]));
        let (legacy, _) = render_digest(repo, "old", "old", &queued).unwrap();
        assert!(legacy.contains("No types paused."), "{legacy}");
        field(
            &mut queued,
            "digest",
            json(&f.save("old/digest.md", &legacy)),
        );
        verify_markdown(repo, "old", "old", &queued).unwrap();
        f.save("old/digest.md", &report);

        let next = load(repo, &cases.last().unwrap().opening).unwrap();
        let next_pin = f.save(
            "next/opening.json",
            &crate::pyjson::dumps(&next, &Default::default()),
        );
        let empty = json(&format!(
            r#"{{"render_version":2,"opening":{next_pin},"activity":{{"batches":0,"spentUpperUsd":0}},"entries":[],"vetoes":[]}}"#
        ));
        let (report, _) = render_digest(repo, "next", "next", &empty).unwrap();
        assert!(
            report.contains("- candidate still paused after two vetoes in old."),
            "{report}"
        );
        assert!(!report.contains("No types paused."), "{report}");
        let declined=f.save(
            "declined.json",
            r#"{"settled_by":"owner","decision_type":"candidate","round":"old","outcome":"keep-paused","answer":"no"}"#,
        );
        open(&mut cases, &format!(r#"{{"candidate":{declined}}}"#));
        assert_eq!(check(&cases).1, reasons);
        let answer = f.save(
            "reopen.json",
            r#"{"settled_by":"owner","decision_type":"candidate","round":"old","outcome":"reopen","answer":"reopen"}"#,
        );
        let reopen = format!(r#"{{"candidate":{answer}}}"#);
        let mut later = case(24);
        field(&mut later.before, "reviews", json(r#"{"ruling":"c3"}"#));
        field(&mut later.after, "outcome", pyvalue::text("suggestion"));
        later.round = pyvalue::text("outside");
        let outside = cases.len();
        cases.push(later);
        open(&mut cases, &reopen);
        assert_eq!(check(&cases), (false, vec![]));
        let mut replacement = case(25);
        field(
            &mut replacement.before,
            "reviews",
            json(r#"{"ruling":"c24"}"#),
        );
        for pair in [&mut cases[outside], &mut replacement] {
            pair.round = pyvalue::text("review");
            pair.path = pair.path.replace("old/", "review/");
        }
        cases.push(replacement);
        open(&mut cases, &reopen);
        let (full, reasons) = check(&cases);
        assert!(!full);
        assert!(reasons[0].contains("17/20"), "{reasons:?}");
        let Some(current) = cases.last_mut() else {
            unreachable!()
        };
        let Value::Object(obj) = &mut current.before else {
            unreachable!()
        };
        let Value::Array(answers) = obj.get_mut("answers").unwrap() else {
            unreachable!()
        };
        field(&mut answers[0], "model", pyvalue::text("a-2"));
        assert!(check(&cases).0);
        let last = cases.len() - 1;
        let unratified = f.save(
            "next/opening-unratified.json",
            &format!(
                r#"{{"round":"next","source_commit":"{}","closed_rounds":[{}]}}"#,
                "c".repeat(40),
                f.save(
                    "old/rulings/round.json",
                    &format!(r#"{{"round":"old","closed":true,"opening":{opening}}}"#)
                )
            ),
        );
        cases[last].opening = json(&unratified);
        field(&mut cases[last].before, "round_opening", json(&unratified));
        field(
            &mut cases[last].before,
            "decision_type",
            pyvalue::text("band"),
        );
        let refused = history(
            &Repo::new(repo.root.as_bytes()),
            &policy,
            &cases,
            last,
            gates,
            "unanimous",
            &mut Vec::new(),
        );
        assert_eq!(
            refused.unwrap_err().describe(),
            "value error: missing v4 ratification"
        );
    }
}
