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

fn independent(before: &Value) -> Py<bool> {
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

fn reading(repo: &Repo, pair: &Pair) -> Py<Reading> {
    let sheet = repo.load(&repo.join(&format!("{}/round.json", summary::parent(&pair.path))))?;
    ratification(
        repo,
        &pair.before,
        &pair.after,
        item(&sheet, "ratification")?,
    )
}

pub(super) fn ratification(
    repo: &Repo,
    before: &Value,
    after: &Value,
    receipt_pin: &Value,
) -> Py<Reading> {
    let before_pin = item(after, "before")?;
    let path = item(before_pin, "path")?.py_str();
    let invalid = || Raised::Value(format!("invalid ratification for {path}"));
    let opening = load(repo, item(before, "round_opening")?)?;
    let round = item(&opening, "round")?;
    let receipt = load(repo, receipt_pin)?;
    let policy = item(&receipt, "policy")?;
    if !item(&receipt, "round")?.py_eq(round)
        || !policy.py_eq(item(after, "policy")?)
        || !policy.py_eq(item(&opening, "policy")?)
        || !pyvalue::is(item(policy, "path")?, POLICY)
        || !pinned(repo, policy)?
        || !load(repo, before_pin)?.py_eq(before)
        || item(&receipt, "answer")?
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(invalid());
    }
    let digest = load(repo, item(&receipt, "digest")?)?;
    if !pinned(repo, item(&digest, "digest")?)? {
        return Err(invalid());
    }
    let name = item(before, "ruling")?;
    let mut matches = array(&digest, "entries")?
        .iter()
        .filter(|row| get(row, "name").is_ok_and(|n| n.py_eq(name)));
    let entry = matches.next().ok_or_else(invalid)?;
    let settlement = item(entry, "after")?;
    let stem = path.strip_suffix(".before.json").ok_or_else(invalid)?;
    if matches.next().is_some()
        || !item(entry, "before")?.py_eq(item(after, "before")?)
        || !item(entry, "type")?.py_eq(item(before, "decision_type")?)
        || !item(entry, "target")?.py_eq(item(before, "target")?)
        || !item(entry, "tier")?.py_eq(item(after, "tier")?)
        || !item(entry, "outcome")?.py_eq(item(after, "outcome")?)
        || !pyvalue::is(item(settlement, "path")?, &format!("{stem}.after.json"))
        || !load(repo, settlement)?.py_eq(after)
    {
        return Err(invalid());
    }
    let read = array(&digest, "read")?.iter().any(|n| n.py_eq(name));
    let key = item(settlement, "path")?;
    let mut accepted = BTreeSet::new();
    for pin in array(&receipt, "settled")? {
        if !pinned(repo, pin)? || !accepted.insert(item(pin, "path")?.py_str()) {
            return Err(invalid());
        }
    }
    let mut vetoed = BTreeSet::new();
    for pin in array(&digest, "vetoes")? {
        let veto = load(repo, pin)?;
        let original = item(&veto, "settlement")?;
        let path = item(original, "path")?;
        if accepted.contains(&path.py_str())
            || !vetoed.insert(path.py_str())
            || !pinned(repo, original)?
            || !item(&veto, "round")?.py_eq(round)
            || !pyvalue::is(item(&veto, "settled_by")?, "owner")
            || item(&veto, "reason")?
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
        {
            return Err(invalid());
        }
        if path.py_eq(key)
            && (!original.py_eq(settlement)
                || !read
                || !item(&veto, "target")?.py_eq(item(before, "target")?)
                || !item(&veto, "ruling")?.py_eq(name)
                || !item(&veto, "before")?.py_eq(before_pin)
                || item(&veto, "outcome")?.py_eq(item(entry, "outcome")?))
        {
            return Err(invalid());
        }
    }
    if vetoed.contains(&key.py_str()) {
        return Ok(Reading::Vetoed);
    }
    if !accepted.contains(&key.py_str())
        || !read
            && (item(entry, "full")?.truthy() || !pyvalue::is(item(entry, "tier")?, "unanimous"))
    {
        return Err(invalid());
    }
    Ok(if read { Reading::Read } else { Reading::Unread })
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
    let mut last = None;
    let mut vetoes = BTreeMap::new();
    let mut paused = None;
    let mut previous_round = None;
    for (i, prior) in history.iter().enumerate() {
        if previous_round != prior.round.as_str() {
            previous_round = prior.round.as_str();
            if let Some(round) = paused
                && prior.opening.truthy()
                && reopened(repo, &load(repo, &prior.opening)?, kind, round)?
            {
                paused = None;
            }
        }
        if !prior.after.truthy() || !item(&prior.before, "decision_type")?.py_eq(kind) {
            continue;
        }
        let agents = v3::settled_by_agents(prior)?;
        let read = if agents && get(&prior.after, "tier")?.truthy() {
            if pyvalue::is(item(&prior.after, "tier")?, tier) {
                last = Some(setup(&prior.before)?);
            }
            reading(repo, prior)?
        } else {
            Reading::Unread
        };
        let vetoed = read == Reading::Vetoed;
        if vetoed {
            let count = vetoes.entry(prior.round.py_str()).or_insert(0);
            *count += 1;
            if *count >= policy.vetoes_per_digest {
                paused = Some(&prior.round)
            }
        }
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
    if let Some(round) = paused
        && !reopened(repo, &load(repo, &pair.opening)?, kind, round)?
    {
        reasons.push(format!(
            "two vetoes in {} paused this decision type pending owner reopening",
            round.py_str()
        ));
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
            let mut full = first || name != "unanimous";
            for a in pyvalue::iterate(item(before, "answers")?)? {
                full |= get(&a, "rule_gap")?.truthy() || get(&a, "conflict")?.truthy();
            }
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
            {{"by":"recommender","blind":false,"model":"a","family":"A","written":"before-question","outcome":"refuted"}},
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
    fn only_read_settlements_count_and_reopening_does_not_restore_vetoed_standing() {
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
        let opening = f.save(
            "old/opening.json",
            &format!(r#"{{"round":"old","policy":{policy_pin}}}"#),
        );
        let mut cases: Vec<_> = (0..21).map(case).collect();
        let (mut entries, mut vetoes, mut settled) = (Vec::new(), Vec::new(), Vec::new());
        for (n, pair) in cases.iter_mut().enumerate().take(4) {
            field(&mut pair.before, "round_opening", json(&opening));
            let before = f.save(
                &pair.path,
                &crate::pyjson::dumps(&pair.before, &Default::default()),
            );
            let after = format!(
                r#"{{"before":{before},"policy":{policy_pin},"ruling":"c{n}","tier":"unanimous","outcome":"refuted","settled_by":"agents","state":"provisional"}}"#
            );
            pair.after = json(&after);
            let pin = f.save(&format!("old/rulings/c{n}.after.json"), &after);
            entries.push(format!(
                r#"{{"before":{before},"after":{pin},"name":"c{n}","target":"t{n}",
                "type":"candidate","tier":"unanimous","full":false,"outcome":"refuted"}}"#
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
        let digest = f.save("old/digest.md", "Digest");
        let manifest = f.save(
            "old/digest.json",
            &format!(
                r#"{{"digest":{digest},"entries":[{}],"vetoes":[{}],"read":["c0","c1","c3"]}}"#,
                entries.join(","),
                vetoes.join(",")
            ),
        );
        let receipt=f.save("old/ratification.json",&format!(
            r#"{{"round":"old","policy":{policy_pin},"digest":{manifest},"answer":"yes","settled":[{}]}}"#,
            settled.join(",")
        ));
        let sheet = f.save(
            "old/rulings/round.json",
            &format!(r#"{{"round":"old","closed":true,"ratification":{receipt}}}"#),
        );
        let open = |cases: &mut Vec<Pair>, reopen: &str| {
            let snapshot = format!(
                r#"{{"round":"next","source_commit":"{}","closed_rounds":[{sheet}],"reopen":{reopen}}}"#,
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
        cases[outside].round = pyvalue::text("old");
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
    }
}
