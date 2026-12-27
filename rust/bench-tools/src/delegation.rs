//! `delegation.py`: earned-confidence routing and the common filing boundary for policy v2. A decision goes to
//! agents only through an adopted policy with its saved receipt, so a missing or changed policy keeps every
//! decision with the owner.

use crate::pyjson::Value;
use crate::pytext::PyPath;
use crate::pyvalue::{self, Py, Raised, get, item};
use crate::ruling::summary::{self, Pair};
use crate::ruling::{Repo, record};

pub mod live;
pub mod v3;
pub mod v4;

pub const POLICY: &str = "bench/grading/delegation.v2.json";
const GATE: &str = r#"{"blind_answers": 2, "blind_confidence": "high", "recommender": "same-outcome",
    "recommender_confidence": "medium-or-high", "written": "before-question"}"#;
const ALWAYS_ASK: &str =
    r#"["cannot-tell", "gap", "conflict", "relied-on", "problem", "reviews-saved-ruling"]"#;
const TYPES: [(&str, &str); 6] = [
    ("recovery", "open"),
    ("candidate", "open"),
    (
        "reconciliation",
        "reconciler, 5 per audit round to the owner",
    ),
    ("band", "owner"),
    ("grouping", "owner"),
    ("control", "owner"),
];
const LEVELS: &str = r#"[{"level": 1, "decisions": 15, "pull_requests": 4, "owner_reads": "digest"},
    {"level": 2, "decisions": 30, "pull_requests": 5, "owner_reads": "1-in-5"}]"#;

fn literal(text: &str) -> Value {
    pyvalue::loads(text).unwrap_or(Value::Null)
}

/// The `always_ask` list that [`answer_reasons`] and the saved-ruling check apply.
pub fn always_ask() -> Value {
    literal(ALWAYS_ASK)
}

fn types() -> Value {
    Value::Object(
        TYPES
            .iter()
            .map(|(name, route)| ((*name).to_string(), pyvalue::text(route)))
            .collect(),
    )
}

/// The adopted policy at `source`, `None` when there is none or it is still proposed without a receipt. A
/// changed rule, or an adoption without its saved receipt and verbatim scope, is refused.
pub fn policy(repo: &Repo, source: &PyPath) -> Py<Option<Value>> {
    if !pyvalue::is_file(source) {
        return Ok(None);
    }
    let value = repo.load(source)?;
    let supported = get(&value, "version")?.py_eq(&Value::Int("2".into()))
        && get(&value, "gate")?.py_eq(&literal(GATE))
        && get(&value, "always_ask")?.py_eq(&literal(ALWAYS_ASK))
        && get(&value, "levels")?.py_eq(&literal(LEVELS))
        && get(&value, "decision_types")?.py_eq(&types());
    if !supported {
        return Err(Raised::Value(
            "unsupported delegation policy; a changed rule needs a new version".into(),
        ));
    }
    if pyvalue::is(get(&value, "status")?, "proposed")
        && matches!(get(&value, "receipt")?, Value::Null)
    {
        return Ok(None);
    }
    let receipt = get(&value, "receipt")?;
    let adopted = pyvalue::is(get(&value, "status")?, "adopted")
        && record::pinned(repo, receipt)?
        && get(&value, "adoption_scope")?.truthy()
        && {
            let text = pyvalue::read_text(&repo.path(item(receipt, "path")?)?)?;
            pyvalue::contains(&Value::Str(text), item(&value, "adoption_scope")?)?
        };
    if !adopted {
        return Err(Raised::Value(
            "policy v2 needs the saved adoption receipt and its verbatim scope".into(),
        ));
    }
    Ok(Some(value.clone()))
}

/// The recommender's model and the blind assessors' models, sorted.
pub fn setup(before: &Value) -> Py<(Value, Vec<Value>)> {
    let (_, first) = record::recommender(before)?;
    let model = item(&first, "model")?.clone();
    let mut blind = Vec::new();
    for answer in pyvalue::iterate(item(before, "answers")?)? {
        if item(&answer, "blind")?.truthy() {
            blind.push(item(&answer, "model")?.clone());
        }
    }
    Ok((model, pyvalue::sorted(blind)?))
}

pub fn same_setup(left: &(Value, Vec<Value>), right: &(Value, Vec<Value>)) -> bool {
    left.0.py_eq(&right.0)
        && left.1.len() == right.1.len()
        && left.1.iter().zip(&right.1).all(|(a, b)| a.py_eq(b))
}

/// The rounds the opening snapshot of the pair's round pins as closed. Each failure is a `ValueError` that
/// `route` gives as its reason.
pub fn opening_rounds(repo: &Repo, current: usize, pairs: &[Pair]) -> Py<Vec<Value>> {
    let pair = &pairs[current];
    let pin = &pair.opening;
    if !record::pinned(repo, pin)? || !get(&pair.before, "round_opening")?.py_eq(pin) {
        return Err(Raised::Value(
            "the before-record must pin its round's immutable opening snapshot".into(),
        ));
    }
    let opening = repo.load(&repo.path(item(pin, "path")?)?)?;
    let names_round = get(&opening, "round")?.py_eq(&pair.round);
    let commit_named = names_round && {
        match pyvalue::get_or(&opening, "source_commit", &pyvalue::text(""))? {
            Value::Str(commit) => {
                commit.len() == 40
                    && commit
                        .bytes()
                        .all(|byte| matches!(byte, b'a'..=b'f' | b'0'..=b'9'))
            }
            other => {
                return Err(Raised::Type(format!(
                    "expected string or bytes-like object, got '{}'",
                    other.type_name()
                )));
            }
        }
    };
    if !commit_named {
        return Err(Raised::Value(
            "round opening must name its round and the source commit".into(),
        ));
    }
    let mut closed: Vec<Value> = Vec::new();
    for prior in pyvalue::iterate(item(&opening, "closed_rounds")?)? {
        if !record::pinned(repo, &prior)? {
            return Err(Raised::Value(
                "a closed round pinned at opening changed".into(),
            ));
        }
        let sheet = repo.load(&repo.path(item(&prior, "path")?)?)?;
        let distinct = matches!(get(&sheet, "closed")?, Value::Bool(true))
            && !item(&sheet, "round")?.py_eq(&pair.round)
            && {
                let round = item(&sheet, "round")?;
                pyvalue::hashable(round)?;
                !closed.iter().any(|known| known.py_eq(round))
            };
        if !distinct {
            return Err(Raised::Value(
                "opening snapshot needs distinct earlier closed rounds".into(),
            ));
        }
        let round = item(&sheet, "round")?;
        for other in pairs {
            if other.round.py_eq(round) {
                let directory = summary::parent(&other.path);
                let sheet_path = if directory == "." {
                    "round.json".to_string()
                } else {
                    format!("{directory}/round.json")
                };
                if !pyvalue::text(&sheet_path).py_eq(item(&prior, "path")?) {
                    return Err(Raised::Value(
                        "opening snapshot names a different round directory".into(),
                    ));
                }
            }
        }
        closed.push(round.clone());
    }
    Ok(closed)
}

pub struct Selection {
    pub answer: Value,
    pub tier: &'static str,
    pub full: bool,
}

/// The level a decision earned and every reason it goes to the owner; an empty list means agents settle it.
pub struct Routed {
    pub selection: Option<Selection>,
    pub level: u64,
    /// The policy version that routed it, 0 when its round's policy is refused; version 3 settles on agreement,
    /// with no level.
    pub version: u64,
    pub reasons: Vec<String>,
    /// Why the reconciler's call is withheld from the owner: empty unless the decision is a reconciliation in a round
    /// under an adopted policy v3 that is not shown to be outside its audit round's five calls and their questions.
    pub withheld: Vec<String>,
}

/// The `policy` pin of the opening the before-record pins, `None` for a round that runs under policy v2 as it
/// always has. An opening that cannot be read is left to policy v2, which refuses it.
fn round_pin(repo: &Repo, before: &Value) -> Option<Value> {
    let opening = get(before, "round_opening").ok()?;
    if !record::pinned(repo, opening).ok()? {
        return None;
    }
    let snapshot = repo
        .load(&repo.path(item(opening, "path").ok()?).ok()?)
        .ok()?;
    snapshot.as_object()?.get("policy").cloned()
}

/// The policy a round opening pins, read for routing.
enum Governing {
    V2(PyPath),
    V3(Box<v3::Policy>),
    V4(Box<v4::Policy>),
    /// Why the pin grants nothing: every decision of the round goes to the owner.
    Refused(String),
}

fn governing(repo: &Repo, pin: &Value) -> Py<(Option<PyPath>, Governing)> {
    if !record::pinned(repo, pin).unwrap_or(false) {
        return Ok((
            None,
            Governing::Refused(
                "the round opening's `policy` must pin a policy file by path and sha256".into(),
            ),
        ));
    }
    let named = item(pin, "path")?;
    let path = repo.path(named)?;
    let read = if pyvalue::is(named, POLICY) {
        policy(repo, &path).map(|_| Governing::V2(path.clone()))
    } else if pyvalue::is(named, live::POLICY) {
        live::adopted(repo)
            .and_then(|_| v4::policy(repo, &path))
            .map(|p| Governing::V4(Box::new(p)))
    } else if pyvalue::is(named, v3::POLICY) {
        v3::policy(repo, &path).and_then(|policy| {
            Ok(if v3::enforced_terms(repo, &path)? {
                Governing::V3(Box::new(policy))
            } else {
                Governing::Refused(
                    "the round opening's policy v3 states terms other than those this tool enforces; a changed rule needs a new version".into(),
                )
            })
        })
    } else {
        Ok(Governing::Refused(format!(
            "the round opening's `policy` must pin {POLICY}, {} or {}",
            v3::POLICY,
            live::POLICY
        )))
    };
    let governing = read.unwrap_or_else(|raised| {
        Governing::Refused(format!(
            "the round opening's policy is refused: {}",
            raised
                .caught()
                .map_or_else(|| raised.describe(), str::to_string)
        ))
    });
    Ok((Some(path), governing))
}

/// Whether the before-record's round runs under an adopted policy v3: the same reading of the opening's pin that
/// routing uses. A round whose pin is refused runs under no policy.
pub fn under_adopted_v3(repo: &Repo, before: &Value) -> Py<bool> {
    let Some(pin) = round_pin(repo, before) else {
        return Ok(false);
    };
    match governing(repo, &pin)?.1 {
        Governing::V3(policy) => v3::adopted(repo, &policy),
        Governing::V2(_) | Governing::V4(_) | Governing::Refused(_) => Ok(false),
    }
}

/// `route(before, root, policy_path, pairs, before_path)`, with `policy_path` named by the caller.
pub fn route(
    repo: &Repo,
    before: &Value,
    policy_path: &PyPath,
    pairs: Option<&[Pair]>,
    before_path: Option<&PyPath>,
) -> Py<Routed> {
    route_under(repo, before, Some(policy_path), pairs, before_path)
}

/// Route a before-record under the policy its round opening pins, or policy v2 at `named` (by default
/// [`POLICY`]) for a round whose opening pins none. A `named` policy that is not the pinned one is a reason to ask,
/// never an override.
pub fn route_under(
    repo: &Repo,
    before: &Value,
    named: Option<&PyPath>,
    pairs: Option<&[Pair]>,
    before_path: Option<&PyPath>,
) -> Py<Routed> {
    let Some(pin) = round_pin(repo, before) else {
        let default = repo.join(POLICY);
        return route_v2(repo, before, named.unwrap_or(&default), pairs, before_path);
    };
    let (path, governing) = governing(repo, &pin)?;
    let mut reasons = Vec::new();
    if let Some(named) = named
        && path.as_ref().is_none_or(|path| {
            crate::pyfs::resolve(named.as_bytes()) != crate::pyfs::resolve(path.as_bytes())
        })
    {
        reasons.push(format!(
            "the policy named for routing, {}, is not the one the round opening pins",
            crate::pytext::stderr_text(named.as_bytes())
        ));
    }
    let mut routed = match governing {
        Governing::V2(path) => route_v2(repo, before, &path, pairs, before_path)?,
        Governing::V4(policy) => live::route(repo, before, &policy, pairs, before_path)?,
        Governing::V3(policy) => route_v3(repo, before, &policy, pairs, before_path)?,
        Governing::Refused(reason) => {
            let mut refused = vec![reason];
            refused.extend(record::reasons(repo, before)?);
            Routed {
                selection: None,
                level: 0,
                version: 0,
                reasons: refused,
                withheld: Vec::new(),
            }
        }
    };
    reasons.append(&mut routed.reasons);
    routed.reasons = reasons;
    Ok(routed)
}

/// The position of the before-record among `pairs`, by `before_path` when given.
fn position(
    repo: &Repo,
    before: &Value,
    pairs: &[Pair],
    before_path: Option<&PyPath>,
) -> Py<Option<usize>> {
    Ok(match before_path {
        Some(path) => {
            let resolved = crate::pyfs::resolve(path.as_bytes());
            let name =
                crate::pyfs::relative_to(&resolved, repo.root.as_bytes()).map_err(Raised::Value)?;
            pairs
                .iter()
                .position(|pair| pair.path.as_bytes() == name.as_slice())
        }
        None => pairs.iter().position(|pair| pair.before.py_eq(before)),
    })
}

fn route_v2(
    repo: &Repo,
    before: &Value,
    policy_path: &PyPath,
    pairs: Option<&[Pair]>,
    before_path: Option<&PyPath>,
) -> Py<Routed> {
    if policy(repo, policy_path)?.is_none() {
        let mut reasons =
            vec!["no policy is adopted, so agents settle nothing beyond ADR-0006".to_string()];
        reasons.extend(record::reasons(repo, before)?);
        return Ok(Routed {
            selection: None,
            level: 0,
            version: 2,
            reasons,
            withheld: Vec::new(),
        });
    }
    let mut reasons = Vec::new();
    let kind = item(before, "decision_type")?;
    pyvalue::hashable(kind)?;
    let open = TYPES
        .iter()
        .find(|(name, _)| pyvalue::is(kind, name))
        .is_some_and(|(_, route)| *route == "open");
    if !open {
        reasons.push(format!(
            "{} stays on its existing owner or reconciler route",
            kind.py_str()
        ));
    }
    if record::same_family(before)? {
        reasons.push(record::SAME_FAMILY_REASON.into());
    } else if !summary::eligible(before)? {
        reasons.push("only contract 2 first answers written before the question qualify".into());
    }
    if item(before, "reviews")?.truthy() {
        reasons.push("a review of a saved ruling always goes to the owner".into());
    }
    reasons.extend(answer_reasons(before)?);
    if !summary::consensus(repo, before)? {
        reasons.push(
            "two blind high-confidence answers and the medium-or-high recommender must agree"
                .into(),
        );
    }
    let owned;
    let pairs = match pairs {
        Some(pairs) => pairs,
        None => {
            owned = summary::records(repo)?;
            &owned
        }
    };
    let Some(position) = position(repo, before, pairs, before_path)? else {
        reasons.push("the before-record must belong to a recorded round".into());
        return Ok(Routed {
            selection: None,
            level: 0,
            version: 2,
            reasons,
            withheld: Vec::new(),
        });
    };
    let history = &pairs[..position];
    for pair in history {
        if item(&pair.before, "decision_type")?.py_eq(kind) && matches!(pair.after, Value::Null) {
            reasons.push("an earlier decision of this type is still pending".into());
            break;
        }
    }
    let closed = match opening_rounds(repo, position, pairs) {
        Ok(closed) => closed,
        Err(Raised::Value(message)) => {
            reasons.push(message);
            return Ok(Routed {
                selection: None,
                level: 0,
                version: 2,
                reasons,
                withheld: Vec::new(),
            });
        }
        Err(other) => return Err(other),
    };
    let round = &pairs[position].round;
    let opening = summary::earned(repo, &pairs[..=position], kind, Some(round), Some(&closed))?;
    let running = summary::earned(repo, history, kind, None, None)?;
    let mut level = opening.level;
    let in_round: Vec<&str> = history
        .iter()
        .filter(|pair| pair.round.py_eq(round))
        .map(|pair| pair.path.as_str())
        .collect();
    if running
        .resets
        .iter()
        .any(|(path, _)| in_round.contains(&path.as_str()))
    {
        level = 0;
        reasons.push("a miss or model change reset this decision type during the round".into());
    }
    let mut prior = None;
    for pair in history.iter().rev() {
        if item(&pair.before, "decision_type")?.py_eq(kind) && summary::eligible(&pair.before)? {
            prior = Some(pair);
            break;
        }
    }
    if let Some(prior) = prior
        && !same_setup(&setup(&prior.before)?, &setup(before)?)
    {
        level = 0;
        reasons.push("a model changed; this decision type starts again".into());
    }
    if level == 0 {
        reasons.push("this decision type has not earned level 1 from earlier closed rounds".into());
    }
    Ok(Routed {
        selection: None,
        level,
        version: 2,
        reasons,
        withheld: Vec::new(),
    })
}

/// ADR-0008: agents settle an open type when the parties give the agreement its gate names, the type met the entry
/// bar in the rounds closed at opening, and no owner change suspended it earlier in the round.
fn route_v3(
    repo: &Repo,
    before: &Value,
    policy: &v3::Policy,
    pairs: Option<&[Pair]>,
    before_path: Option<&PyPath>,
) -> Py<Routed> {
    let routed = |reasons, withheld| Routed {
        selection: None,
        level: 0,
        version: 3,
        reasons,
        withheld,
    };
    if !v3::adopted(repo, policy)? {
        let mut reasons =
            vec!["policy v3 is not adopted, so agents settle nothing beyond ADR-0006".to_string()];
        reasons.extend(record::reasons(repo, before)?);
        return Ok(routed(reasons, Vec::new()));
    }
    let mut reasons = Vec::new();
    let kind = item(before, "decision_type")?;
    pyvalue::hashable(kind)?;
    let gate = policy.gate(kind);
    let enforced = v3::ENFORCED.iter().any(|name| pyvalue::is(kind, name));
    match gate {
        None => reasons.push(format!(
            "{} stays with the owner under policy v3",
            kind.py_str()
        )),
        Some(_) if !enforced => {
            reasons.push(format!(
                "policy v3 filing for {} is not enforced yet",
                kind.py_str()
            ));
        }
        Some(_) => {
            if let Some(reason) = filing_fault(repo, before, kind)? {
                reasons.push(reason);
            }
        }
    }
    let reconciled = gate.is_some() && pyvalue::is(kind, RECONCILIATION);
    let mut withheld = Vec::new();
    let mut audit = None;
    if reconciled {
        if let Some(shape) = filing_fault(repo, before, kind)? {
            withheld.push(shape);
        } else {
            audit = filed_audit(repo, before)?;
            match &audit {
                None => {
                    reasons.push(UNREADABLE_AUDIT.into());
                    withheld.push(UNREADABLE_AUDIT.into());
                }
                Some(audit)
                    if audit.calls().iter().any(|call| {
                        pyvalue::is(item(before, "group").unwrap_or(&Value::Null), call)
                    }) =>
                {
                    reasons.push(AUDIT_CALL.into());
                    withheld.push(AUDIT_CALL.into());
                }
                Some(_) => {}
            }
        }
    }
    if record::same_family(before)? {
        reasons.push(record::SAME_FAMILY_REASON.into());
    } else if !summary::eligible(before)? {
        reasons.push("only contract 2 first answers written before the question qualify".into());
    }
    if item(before, "reviews")?.truthy() {
        reasons.push("a review of a saved ruling always goes to the owner".into());
    }
    reasons.extend(v3::answer_reasons(before, policy.gaps_ask)?);
    let labelled = gate.is_some() && pyvalue::is(kind, BAND);
    if labelled {
        for answer in pyvalue::iterate(item(before, "answers")?)? {
            if pyvalue::is(item(&answer, "outcome")?, NOT_NEEDED) {
                reasons.push(format!(
                    "{}: {NOT_NEEDED}: a label is not needed, which the owner decides",
                    item(&answer, "by")?.py_str()
                ));
            }
        }
    }
    if let Some(gate) = gate
        && !v3::agreement(repo, before, gate)?
    {
        reasons.push(format!(
            "the parties did not give the agreement policy v3 needs: {}",
            gate.describe()
        ));
    }
    let owned;
    let pairs = match pairs {
        Some(pairs) => pairs,
        None => {
            owned = summary::records(repo)?;
            &owned
        }
    };
    let Some(position) = position(repo, before, pairs, before_path)? else {
        reasons.push("the before-record must belong to a recorded round".into());
        if reconciled {
            withheld.push("the before-record must belong to a recorded round".into());
        }
        return Ok(routed(reasons, withheld));
    };
    if labelled && filing_fault(repo, before, kind)?.is_none() {
        reasons.extend(band_reasons(repo, pairs, position)?);
    }
    if let Some(audit) = &audit {
        let call = withheld.iter().any(|reason| reason == AUDIT_CALL);
        for reason in round_audit_reasons(repo, pairs, position, audit, call)? {
            reasons.push(reason.clone());
            withheld.push(reason);
        }
    }
    let closed = match opening_rounds(repo, position, pairs) {
        Ok(closed) => closed,
        Err(Raised::Value(message)) => {
            reasons.push(message);
            return Ok(routed(reasons, withheld));
        }
        Err(other) => return Err(other),
    };
    if let Some(gate) = gate {
        let entry = v3::entry(repo, pairs, kind, gate, policy.gaps_ask, &closed)?;
        if !policy
            .bar
            .met(entry.passed, entry.pull_requests, entry.stands)
        {
            let percent = (entry.stands * 100).checked_div(entry.passed).unwrap_or(0);
            reasons.push(format!(
                "{} has not met policy v3's entry bar in the rounds closed at opening: {} decisions passed the gate (needs {}), on {} pull requests (needs {}), and {percent}% of them stand (needs {}%)",
                kind.py_str(),
                entry.passed,
                policy.bar.decisions,
                entry.pull_requests,
                policy.bar.pull_requests,
                policy.bar.agreement_percent
            ));
        }
    }
    let round = &pairs[position].round;
    let seen = if pairs[position].after.truthy() {
        &pairs[..position]
    } else {
        pairs
    };
    for (at, pair) in seen.iter().enumerate() {
        let settled = pair.after.truthy()
            && item(&pair.before, "decision_type")?.py_eq(kind)
            && pyvalue::is(get(&pair.after, "settled_by")?, "agents");
        if settled && v3::changed(repo, at, seen, Some(round))? {
            reasons.push(
                "a review in this round changed an agent settlement of this decision type, so policy v3 suspends it for the rest of the round"
                    .into(),
            );
            break;
        }
    }
    Ok(routed(reasons, withheld))
}

const RECONCILIATION: &str = "reconciliation";
const BAND: &str = "band";
const CARDS: &str = "bench/grading/current/impact-cards";
const ADJUDICATIONS: &str = "bench/grading/current/adjudications.json";
const CLAIMS: &str = "bench/grading/current/claims.json";
const NOT_NEEDED: &str = "not-applicable";
pub const AUDIT_CALL: &str = "this unit is one of its audit round's five calls, which the owner decides without the reconciler's call";
const SHARES_AUDIT_CALL: &str = "this unit shares its question with one of the audit round's five calls, so the owner decides the question whole";
const UNCOVERED: &str = "the round's reconciliation before-records must file each disputed unit of the pinned comparison exactly once, and no other";
const UNREADABLE_AUDIT: &str = "the comparison the filing pins cannot be read as an evaluator audit's: its units and the seed of the sample it pins";

/// Why the before-record's `filing` does not bind the one subject its decision type files, or `None`.
fn filing_fault(repo: &Repo, before: &Value, kind: &Value) -> Py<Option<String>> {
    let filing = get(before, "filing")?;
    let Value::Object(members) = filing else {
        return Ok(Some(filing_shape(kind)));
    };
    let bound = if pyvalue::is(kind, RECONCILIATION) {
        members.len() == 2
            && record::pinned(repo, get(filing, "comparison")?)?
            && matches!(get(filing, "unit")?, Value::Str(unit) if !unit.is_empty())
            && get(filing, "unit")?.py_eq(item(before, "group")?)
    } else {
        let labelled = pyvalue::is(kind, BAND);
        members.len() == if labelled { 6 } else { 2 }
            && matches!(get(filing, "revision")?, Value::Object(revision) if !revision.is_empty())
            && matches!(get(filing, "subject")?, Value::Str(subject) if !crate::pytext::strip(subject).is_empty())
            && (!labelled
                || {
                    let card = format!("{CARDS}/{}.json", get(filing, "subject")?.py_str());
                    let names_card = match get(filing, "card")? {
                        Value::Object(pin) => {
                            pin.len() == 2
                                && pin.get("path").is_some_and(|path| pyvalue::is(path, &card))
                                && matches!(pin.get("sha256"), Some(Value::Str(_)))
                        }
                        _ => false,
                    };
                    matches!(get(filing, "candidate")?, Value::Str(candidate) if !crate::pytext::strip(candidate).is_empty())
                        && record::pinned(repo, get(filing, "admission")?)?
                        && names_card
                        && record::pinned(repo, get(filing, "boundary")?)?
                })
    };
    Ok((!bound).then(|| filing_shape(kind)))
}

fn filing_shape(kind: &Value) -> String {
    if pyvalue::is(kind, BAND) {
        format!(
            "the before-record's `filing` must bind the label it files: exactly `revision` and `subject`, copied from the current record, `candidate`, the candidate the admission decided, and pins of `admission`, the admitting after-record, `card`, the subject's card under {CARDS}, and `boundary`, the impact boundary in force"
        )
    } else if pyvalue::is(kind, RECONCILIATION) {
        "the before-record's `filing` must bind the audit unit it files: exactly `comparison`, the pinned comparison.json of the audit, and `unit`, the record's `group`".into()
    } else {
        format!(
            "the before-record's `filing` must bind the {} it files: exactly `revision` and `subject`, copied from the current record",
            kind.py_str()
        )
    }
}

/// The audit whose comparison the before-record's `filing` pins, `None` when it pins none that can be read.
fn filed_audit(repo: &Repo, before: &Value) -> Py<Option<v3::Audit>> {
    let filing = get(before, "filing")?;
    if !matches!(filing, Value::Object(_)) {
        return Ok(None);
    }
    v3::audit(repo, get(filing, "comparison")?)
}

/// Why the round of the reconciliation at `position` keeps it with the owner: its records do not file the audit's
/// disputed units each once, or the unit shares its question with an audit call. It reads every before-record in
/// the round's directory, because a settlement is checked against `pairs` cut at its own place in the round. A review
/// of a saved ruling files no unit, so coverage leaves it out; questions compare by their names in the ruling index.
fn round_audit_reasons(
    repo: &Repo,
    pairs: &[Pair],
    position: usize,
    audit: &v3::Audit,
    audit_call: bool,
) -> Py<Vec<String>> {
    let calls = audit.calls();
    let before = &pairs[position].before;
    let question = summary::ruling(repo, before)?;
    let comparison = item(item(before, "filing")?, "comparison")?;
    let directory = repo.join(summary::parent(&pairs[position].path));
    let mut names: Vec<std::ffi::OsString> = match std::fs::read_dir(directory.to_path_buf()) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name.as_encoded_bytes().ends_with(b".before.json"))
            .collect(),
        Err(_) => return Ok(vec![UNCOVERED.to_string()]),
    };
    names.sort();
    let mut filed = Vec::new();
    let mut covered = true;
    let mut shares = false;
    for name in names {
        let path = directory.join(name.as_encoded_bytes());
        let record = record::read_before(repo, &path)?;
        if !pyvalue::is(get(&record, "decision_type")?, RECONCILIATION) {
            continue;
        }
        let filing = get(&record, "filing")?;
        let same =
            matches!(filing, Value::Object(_)) && get(filing, "comparison")?.py_eq(comparison);
        let group = get(&record, "group")?;
        if !get(&record, "reviews")?.truthy() {
            match group {
                Value::Str(unit) if same => filed.push(unit.clone()),
                _ => covered = false,
            }
        }
        if summary::ruling(repo, &record)?.py_eq(&question)
            && calls.iter().any(|call| pyvalue::is(group, call))
        {
            shares = true;
        }
    }
    filed.sort();
    let mut disputed = audit.disputed.clone();
    disputed.sort();
    let mut reasons = Vec::new();
    if !covered || filed != disputed || disputed.windows(2).any(|pair| pair[0] == pair[1]) {
        reasons.push(UNCOVERED.to_string());
    }
    if shares && !audit_call {
        reasons.push(SHARES_AUDIT_CALL.to_string());
    }
    Ok(reasons)
}

/// The fields of an impact card the parties must have read: each must appear word for word in the case file.
pub(crate) fn card_text(card: &Value) -> Py<Vec<String>> {
    let mut found = Vec::new();
    let mut add = |value: &Value| {
        if let Value::Str(text) = value {
            found.push(text.clone());
        }
    };
    add(get(card, "domain")?);
    for part in ["attribution", "grouping"] {
        let section = get(card, part)?;
        if matches!(section, Value::Object(_)) {
            add(get(section, "reason")?);
        }
    }
    for field in [
        "consequence",
        "exposure",
        "controls",
        "reversibility",
        "workload",
        "change_activity",
    ] {
        add(get(card, field)?);
    }
    for limit in pyvalue::iterate(get(card, "limits")?)? {
        add(&limit);
    }
    Ok(found)
}

/// Whether `card` passes what `calibration check` requires of the card an impact decision pins: the card schema,
/// its pins, its family and target, an attribution of `pre-existing` exactly for a pre-existing problem, and the
/// workload or change activity its domain needs.
fn valid_card(
    repo: &Repo,
    card: &Value,
    subject: &Value,
    target: &Value,
    pre_existing: bool,
) -> bool {
    let Ok(root) = crate::current_grading::Root::new(repo.root.as_bytes()) else {
        return false;
    };
    let read = |field: &str| get(card, field).cloned().unwrap_or(Value::Null);
    root.validate_schema("impact-card", card).is_ok()
        && crate::current_grading::verify_pins(&root, card).is_ok()
        && read("family").py_eq(subject)
        && read("target").py_eq(target)
        && get(&read("attribution"), "relation")
            .is_ok_and(|relation| pyvalue::is(relation, "pre-existing") == pre_existing)
        && !(pyvalue::is(&read("domain"), "performance") && matches!(read("workload"), Value::Null))
        && !(pyvalue::is(&read("domain"), "architecture-maintenance")
            && matches!(read("change_activity"), Value::Null))
}

/// The boundary in force: the one pin every approved impact decision the owner settled shares, `None` when there is
/// none or they differ. Nothing else in the records names it.
fn boundary_in_force(decisions: &[Value]) -> Py<Option<Value>> {
    let mut found: Option<Value> = None;
    for decision in decisions {
        if !pyvalue::is(get(decision, "dimension")?, "impact")
            || !pyvalue::is(get(decision, "status")?, "approved")
            || pyvalue::is(get(decision, "settled_by")?, "agents")
        {
            continue;
        }
        let boundary = get(decision, "boundary")?;
        match &found {
            Some(known) if !known.py_eq(boundary) => return Ok(None),
            Some(_) => {}
            None => found = Some(boundary.clone()),
        }
    }
    Ok(found.filter(Value::truthy))
}

/// A v4 agent admission keeps its candidate ID. An owner's claim and family can have different IDs,
/// so both eligibility decisions must cite the same admission receipt.
fn admitted_as(repo: &Repo, before: &Value, decisions: &[Value]) -> Py<bool> {
    let filing = item(before, "filing")?;
    let candidate = item(filing, "candidate")?;
    let subject = item(filing, "subject")?;
    let target = item(before, "target")?;
    if candidate.py_eq(subject) && under_v4(repo, before)? {
        let pin = item(filing, "admission")?;
        let admission = repo.load(&repo.path(item(pin, "path")?)?)?;
        let (dimension, outcome) = if pyvalue::is(item(&admission, "outcome")?, "admitted") {
            ("pre-existing-admission", "admitted")
        } else {
            ("eligibility", "eligible")
        };
        for decision in decisions {
            if pyvalue::is(get(decision, "dimension")?, dimension)
                && pyvalue::is(get(decision, "outcome")?, outcome)
                && pyvalue::is(get(decision, "status")?, "approved")
                && pyvalue::is(get(decision, "authority")?, "human")
                && get(decision, "subject")?.py_eq(subject)
                && get(decision, "target")?.py_eq(target)
                && get(decision, "revision")?.py_eq(item(filing, "revision")?)
            {
                if pyvalue::is(get(decision, "settled_by")?, "owner")
                    && pyvalue::is(get(&admission, "settled_by")?, "owner")
                    && pyvalue::is(get(&admission, "outcome")?, "problem")
                    && get(decision, "receipt")?.py_eq(pin)
                {
                    return Ok(true);
                }
                if !pyvalue::is(get(decision, "settled_by")?, "agents")
                    || !get(decision, "settlement")?.py_eq(pin)
                    || !pyvalue::is(get(decision, "state")?, "ratified")
                {
                    continue;
                }
                let source = repo.load(&repo.path(item(item(&admission, "before")?, "path")?)?)?;
                return ratified(repo, decision, &source, &admission);
            }
        }
        return Ok(false);
    }
    let claims = repo.join(CLAIMS);
    if !pyvalue::is_file(&claims) {
        return Ok(false);
    }
    let receipt = |id: &Value, named: &Value| -> Py<Option<Value>> {
        for decision in decisions {
            if get(decision, "id")?.py_eq(id) {
                let approved = pyvalue::is(get(decision, "dimension")?, "eligibility")
                    && get(decision, "subject")?.py_eq(named)
                    && get(decision, "target")?.py_eq(target)
                    && pyvalue::is(get(decision, "status")?, "approved")
                    && pyvalue::is(get(decision, "outcome")?, "eligible")
                    && !pyvalue::is(get(decision, "settled_by")?, "agents")
                    && get(decision, "receipt")?.truthy();
                return Ok(
                    approved.then(|| get(decision, "receipt").cloned().unwrap_or(Value::Null))
                );
            }
        }
        Ok(None)
    };
    let mut family = Vec::new();
    for decision in decisions {
        if pyvalue::is(get(decision, "dimension")?, "eligibility")
            && get(decision, "subject")?.py_eq(subject)
            && let Some(cited) = receipt(get(decision, "id")?, subject)?
        {
            family.push(cited);
        }
    }
    for claim in pyvalue::iterate(item(&repo.load(&claims)?, "claims")?)? {
        if get(&claim, "id")?.py_eq(candidate)
            && get(&claim, "target")?.py_eq(target)
            && get(&claim, "family_id")?.py_eq(subject)
        {
            let Some(cited) = receipt(get(&claim, "adjudication")?, candidate)? else {
                return Ok(false);
            };
            return Ok(family.iter().any(|known| known.py_eq(&cited)));
        }
    }
    Ok(false)
}

pub(crate) fn under_v4(repo: &Repo, before: &Value) -> Py<bool> {
    let Some(pin) = round_pin(repo, before) else {
        return Ok(false);
    };
    Ok(matches!(governing(repo, &pin)?.1, Governing::V4(_)))
}

/// The current adjudications as saved, or none.
fn saved_decisions(repo: &Repo) -> Py<Vec<Value>> {
    let path = repo.join(ADJUDICATIONS);
    if !pyvalue::is_file(&path) {
        return Ok(Vec::new());
    }
    pyvalue::iterate(item(&repo.load(&path)?, "decisions")?)
}

const NOT_ADMITTED: &str = "a label is asked only after the problem is admitted: `filing.admission` must pin the owner's after-record, earlier in the records and in a round under an adopted policy v3, on the same target, of a `problem` candidate whose own `filing` names `filing.candidate`, and that decision must still stand";
const PRE_EXISTING_LINK: &str = "a pre-existing problem's label stays with the owner: no record that `current-grading check` validates links an admitted candidate to the pre-existing problem it became";

/// Pending labels read the current records. Once decided, the admission and card pins preserve the
/// evidence the parties saw even if the current records later change.
fn band_reasons(repo: &Repo, pairs: &[Pair], position: usize) -> Py<Vec<String>> {
    let before = &pairs[position].before;
    let filing = item(before, "filing")?;
    let subject = item(filing, "subject")?;
    let candidate = item(filing, "candidate")?;
    let target = item(before, "target")?;
    let admission = item(filing, "admission")?;
    let v4 = under_v4(repo, before)?;
    let not_admitted = if v4 {
        "policy v4 needs a standing earlier admission of this candidate on this target"
    } else {
        NOT_ADMITTED
    };
    let mut reasons = Vec::new();
    let admitting = pairs[..position].iter().position(|pair| {
        pair.after.truthy()
            && summary::after_path(&pair.path).is_some_and(|path| {
                pyvalue::is(item(admission, "path").unwrap_or(&Value::Null), &path)
            })
    });
    let Some(at) = admitting else {
        reasons.push(not_admitted.to_string());
        return Ok(reasons);
    };
    let pair = &pairs[at];
    let kind = item(&pair.before, "decision_type")?;
    let outcome = item(&pair.after, "outcome")?;
    let pre_existing =
        pyvalue::is(kind, "pre-existing-admission") && pyvalue::is(outcome, "admitted");
    if pre_existing && !v4 {
        reasons.push(PRE_EXISTING_LINK.to_string());
        return Ok(reasons);
    }
    let mut stands = true;
    for decision in summary::final_decisions(repo, at, pairs)? {
        stands &= get(&decision, "outcome")?.py_eq(outcome);
    }
    let own = get(&pair.before, "filing")?;
    let names_candidate = own
        .as_object()
        .and_then(|own| own.get("subject"))
        .is_some_and(|named| named.py_eq(candidate));
    let ordinary = pyvalue::is(kind, "candidate") && pyvalue::is(outcome, "problem");
    let agent = pyvalue::is(get(&pair.after, "settled_by")?, "agents");
    let owner = ordinary && pyvalue::is(get(&pair.after, "settled_by")?, "owner");
    let authorized = if v4 && names_candidate && under_v4(repo, &pair.before)? {
        get(own, "revision")?.py_eq(item(filing, "revision")?)
            && (owner || (agent && candidate.py_eq(subject)))
    } else {
        owner && under_adopted_v3(repo, &pair.before)?
    };
    let admitted = (ordinary || pre_existing)
        && stands
        && names_candidate
        && authorized
        && !item(&pair.before, "reviews")?.truthy()
        && item(&pair.before, "target")?.py_eq(target);
    if !admitted {
        reasons.push(not_admitted.to_string());
        return Ok(reasons);
    }
    let question = summary::ruling(repo, &pair.before)?;
    let confirmations = confirmations(repo, pairs, position)?;
    let mut labelled_before = false;
    for (other, earlier) in pairs.iter().enumerate() {
        if other == position
            || confirmations.contains(&other)
            || !earlier.after.truthy()
            || !pyvalue::is(item(&earlier.before, "decision_type")?, BAND)
        {
            continue;
        }
        let same_subject = match get(&earlier.before, "filing")? {
            Value::Object(named) => named
                .get("subject")
                .is_some_and(|named| named.py_eq(subject)),
            _ => false,
        };
        if same_subject
            || (item(&earlier.before, "target")?.py_eq(target)
                && earlier.round.py_eq(&pair.round)
                && summary::ruling(repo, &earlier.before)?.py_eq(&question))
        {
            labelled_before = true;
        }
    }
    if !pairs[position].after.truthy() {
        let decisions = saved_decisions(repo)?;
        for decision in &decisions {
            labelled_before |= pyvalue::is(get(decision, "dimension")?, "impact")
                && get(decision, "subject")?.py_eq(subject)
                && pyvalue::is(get(decision, "status")?, "approved");
        }
        let staged = agent && pairs[position].round.py_eq(&pair.round);
        if !staged && !admitted_as(repo, before, &decisions)? {
            reasons.push(if v4 {
                "the current records must show the same approved admission as the label".into()
            } else {
                format!(
                    "the current records must show {} admitted as {}: the claim names the family, and its eligibility and the family's are approved by the owner",
                    candidate.py_str(),
                    subject.py_str()
                )
            });
        }
        let pinned = item(filing, "boundary")?;
        if !boundary_in_force(&decisions)?.is_some_and(|boundary| boundary.py_eq(pinned)) {
            reasons.push("`filing.boundary` must be the boundary in force: the one every approved impact decision the owner settled pins".to_string());
        }
    }
    match read_card(repo, before, pre_existing)? {
        CardRead::Read(Some(reason)) => reasons.push(reason),
        CardRead::Changed if !pairs[position].after.truthy() => reasons.push(card_changed(subject)),
        CardRead::Read(None) | CardRead::Changed => {}
    }
    if labelled_before {
        reasons.push(format!(
            "{} has a label already, or one asked with its admission; agents settle a first label only, and a relabel is the owner's",
            subject.py_str()
        ));
    }
    Ok(reasons)
}

/// The reviews of the decided label at `position` that confirm it: the owner confirming a settled label does not
/// label its subject again. A review counts only in a round whose opening pins the label's round as closed, because
/// order within a round comes from file names, which the label's author chose. Empty while the label is pending or
/// once any review in its chain decided otherwise.
fn confirmations(repo: &Repo, pairs: &[Pair], position: usize) -> Py<Vec<usize>> {
    if !pairs[position].after.truthy() || v3::changed(repo, position, pairs, None)? {
        return Ok(Vec::new());
    }
    let round = &pairs[position].round;
    let mut confirming = Vec::new();
    let mut chain = summary::successors(repo, position, pairs)?;
    while let Some(review) = chain.pop() {
        let closed = match opening_rounds(repo, review, pairs) {
            Ok(closed) => closed,
            Err(Raised::Value(_)) => Vec::new(),
            Err(other) => return Err(other),
        };
        if closed.iter().any(|known| known.py_eq(round)) && !confirming.contains(&review) {
            confirming.push(review);
        }
        chain.extend(summary::successors(repo, review, pairs)?);
    }
    Ok(confirming)
}

pub const GAP_REASON: &str = "gap or conflict in the rule";

/// Why the first answers alone keep a decision with the owner under `always_ask`: an outcome reserved to the
/// owner, a gap or conflict in the rule, or a credit fact nobody could tell.
pub fn answer_reasons(before: &Value) -> Py<Vec<String>> {
    let mut reasons = Vec::new();
    for answer in pyvalue::iterate(item(before, "answers")?)? {
        let outcome = item(&answer, "outcome")?;
        let owner_outcomes =
            [record::COULD_NOT_TELL.as_slice(), &["relied-on", "problem"]].concat();
        if pyvalue::one_of(outcome, &owner_outcomes) {
            reasons.push(format!(
                "{}: {} stays with the owner",
                item(&answer, "by")?.py_str(),
                outcome.py_str()
            ));
        }
        if item(&answer, "rule_gap")?.truthy() || item(&answer, "conflict")?.truthy() {
            reasons.push(format!("{}: {GAP_REASON}", item(&answer, "by")?.py_str()));
        }
        let facts = get(&answer, "facts")?;
        let could_not_tell = match facts {
            Value::Object(facts) => facts
                .iter()
                .any(|(_, value)| pyvalue::is(value, "cannot-tell")),
            other if !other.truthy() => false,
            other => {
                return Err(Raised::Attribute(format!(
                    "'{}' object has no attribute 'values'",
                    other.type_name()
                )));
            }
        };
        if could_not_tell {
            reasons.push(format!(
                "{}: could not tell a credit fact",
                item(&answer, "by")?.py_str()
            ));
        }
    }
    Ok(reasons)
}

/// Why an after-record settled by agents could not be: empty when the owner settled it, or when the policy its
/// round runs under routes it to agents and the settlement repeats the agreed answer.
pub fn settlement_faults(
    repo: &Repo,
    before: &Value,
    after: &Value,
    before_path: Option<&PyPath>,
    pairs: Option<&[Pair]>,
) -> Py<Vec<String>> {
    if !pyvalue::is(get(after, "settled_by")?, "agents") {
        return Ok(Vec::new());
    }
    let round = round_pin(repo, before);
    let policy_path = repo.join(POLICY);
    if round.is_none() && policy(repo, &policy_path)?.is_none() {
        return Ok(vec!["`settled_by` is `agents`, and the decision is the user's: no policy is adopted, so agents settle nothing beyond ADR-0006".into()]);
    }
    let two = Value::Int("2".into());
    if !get(before, "contract")?.py_eq(&two) || !get(after, "contract")?.py_eq(&two) {
        return Ok(vec![
            "agent settlement needs contract 2 before and after records".into(),
        ]);
    }
    let pin = get(after, "policy")?;
    match &round {
        None => {
            if !record::pinned(repo, pin)? || !pyvalue::is(item(pin, "path")?, POLICY) {
                return Ok(vec![
                    "agent settlement must pin the policy v2 in force".into(),
                ]);
            }
        }
        Some(round) => {
            let same = record::pinned(repo, pin)?
                && get(pin, "path")?.py_eq(get(round, "path")?)
                && get(pin, "sha256")?.py_eq(get(round, "sha256")?);
            if !same {
                return Ok(vec![
                    "agent settlement must pin the policy its round opening pins".into(),
                ]);
            }
        }
    }
    if let Some(path) = before_path {
        let pinned =
            crate::pyfs::resolve(repo.path(item(item(after, "before")?, "path")?)?.as_bytes());
        if pinned != crate::pyfs::resolve(path.as_bytes()) {
            return Ok(vec![
                "agent settlement pins a different before-record path".into(),
            ]);
        }
    }
    let routed = match round {
        None => route(repo, before, &policy_path, pairs, before_path)?,
        Some(_) => route_under(repo, before, None, pairs, before_path)?,
    };
    let mut found: Vec<String> = routed
        .reasons
        .iter()
        .map(|reason| format!("agents cannot settle: {reason}"))
        .collect();
    let first = if let Some(selection) = routed.selection {
        if !pyvalue::is(get(after, "tier")?, selection.tier)
            || !pyvalue::is(get(after, "state")?, "provisional")
        {
            found.push("v4 settlement must retain its provisional state and routed tier".into());
        }
        selection.answer
    } else {
        record::recommender(before)?.1
    };
    for field in ["outcome", "same_fault_as", "facts"] {
        if !get(after, field)?.py_eq(get(&first, field)?) {
            found.push(format!("agent settlement changes the agreed {field}"));
        }
    }
    if !item(after, "asked")?.py_eq(&Value::Int("0".into()))
        || !matches!(item(after, "ground")?, Value::Null)
        || item(after, "by_default")?.truthy()
    {
        found
            .push("agent settlement has zero asks, no owner's ground and no default answer".into());
    }
    Ok(found)
}

pub(crate) const CANDIDATE_FILINGS: [(&str, &str); 6] = [
    ("suggestion", "advisory"),
    ("minor-defect", "inconsequential"),
    ("refuted", "refuted"),
    ("unproven", "unsupported"),
    ("outside-scope", "scope-excluded"),
    ("duplicate", "eligible"),
];

/// Why a current adjudication cannot stand as filed, among every current adjudication in `decisions`.
pub fn decision_faults(repo: &Repo, decision: &Value, decisions: &[Value]) -> Py<Vec<String>> {
    let dimension = item(decision, "dimension")?;
    if pyvalue::is(dimension, "eligibility") || !pyvalue::is(get(decision, "settled_by")?, "agents")
    {
        return filing_faults(repo, decision, Filed::Candidate);
    }
    if pyvalue::is(dimension, "impact") {
        return filing_faults(repo, decision, Filed::Band(decisions));
    }
    if pyvalue::is(dimension, "pre-existing-admission") {
        return filing_faults(repo, decision, Filed::Admission);
    }
    Ok(vec![format!(
        "agents settle no {} decision; it stays with the owner",
        dimension.py_str()
    )])
}

/// What a current record files from an agent settlement, and so the settlement's decision type and the shape its
/// before-record's `filing` binds.
#[derive(Clone, Copy)]
pub enum Filed<'a> {
    /// A current eligibility decision on a candidate.
    Candidate,
    Admission,
    /// A current credit ruling.
    Credit,
    /// A row of an evaluator audit's reconciliation, with the pin of the comparison its conclusion reads.
    Reconciliation(&'a Value),
    /// A current impact decision, with every current adjudication.
    Band(&'a [Value]),
}

impl Filed<'_> {
    fn decision_type(self) -> &'static str {
        match self {
            Filed::Candidate => "candidate",
            Filed::Admission => "pre-existing-admission",
            Filed::Credit => "recovery",
            Filed::Reconciliation(_) => RECONCILIATION,
            Filed::Band(_) => BAND,
        }
    }
}

/// Why a current decision filed as agent-settled does not bind its saved settlement; a decision filed as the
/// owner's may carry no settlement pin or policy receipt.
pub fn filing_faults(repo: &Repo, decision: &Value, filed: Filed) -> Py<Vec<String>> {
    let settlement = get(decision, "settlement")?;
    let marked = pyvalue::has(decision, "state")? || pyvalue::has(decision, "ratification")?;
    if !pyvalue::is(get(decision, "settled_by")?, "agents") {
        let adopted = policy(repo, &repo.join(POLICY))?;
        let receipt = get(decision, "receipt")?;
        let cites = marked
            || settlement.truthy()
            || match &adopted {
                Some(adopted) => receipt.py_eq(item(adopted, "receipt")?),
                None => false,
            }
            || v3_receipt(repo).is_some_and(|pin| pin.py_eq(receipt))
            || match live::adopted(repo) {
                Ok(adopted) => receipt.py_eq(item(&adopted, "receipt")?),
                Err(_) => false,
            };
        return Ok(if cites {
            vec!["a settlement pin or policy adoption receipt requires settled_by agents".into()]
        } else {
            Vec::new()
        });
    }
    if !record::pinned(repo, settlement)? {
        return Ok(vec![
            "agent-settled current decision needs its pinned after-record".into(),
        ]);
    }
    let after = repo.load(&repo.path(item(settlement, "path")?)?)?;
    if !record::pinned(repo, get(&after, "before")?)? {
        return Ok(vec!["settlement needs its pinned before-record".into()]);
    }
    let before_path = repo.path(item(item(&after, "before")?, "path")?)?;
    let before = record::read_before(repo, &before_path)?;
    let mut found = record::faults(repo, &before, &before_path)?;
    if !found.is_empty() {
        return Ok(found);
    }
    found.extend(record::after_faults(
        repo,
        &before,
        &after,
        &before_path,
        true,
        None,
    )?);
    if !pyvalue::is(get(&after, "settled_by")?, "agents") {
        found.push("the pinned record was not settled by agents".into());
    }
    let other_target = match filed {
        Filed::Reconciliation(_) => false,
        Filed::Candidate | Filed::Admission | Filed::Credit | Filed::Band(_) => {
            !item(&before, "target")?.py_eq(item(decision, "target")?)
        }
    };
    if !pyvalue::is(item(&before, "decision_type")?, filed.decision_type()) || other_target {
        found.push("settlement is for another decision type or target".into());
    }
    let filing = get(&before, "filing")?;
    let expected: Vec<(&str, Value)> = match filed {
        Filed::Candidate | Filed::Admission => vec![
            ("revision", item(decision, "revision")?.clone()),
            ("subject", get(decision, "subject")?.clone()),
        ],
        Filed::Credit => {
            let mut members = Vec::new();
            for key in ["revision", "review", "attempt_id", "item_id", "family_id"] {
                members.push((key, item(decision, key)?.clone()));
            }
            members
        }
        Filed::Reconciliation(comparison) => vec![
            ("comparison", comparison.clone()),
            ("unit", item(decision, "unit")?.clone()),
        ],
        Filed::Band(_) => vec![
            ("revision", item(decision, "revision")?.clone()),
            ("subject", item(decision, "subject")?.clone()),
            ("candidate", get(filing, "candidate")?.clone()),
            ("admission", get(filing, "admission")?.clone()),
            ("card", get(filing, "card")?.clone()),
            ("boundary", item(decision, "boundary")?.clone()),
        ],
    };
    let expected = Value::Object(
        expected
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    );
    if !filing.py_eq(&expected) {
        found.push(
            "before-record filing does not bind this exact subject, revision and source".into(),
        );
    }
    let adoption = filed_under(repo, &before)?;
    let v4 = adoption.name == "policy v4";
    if v4 {
        if !ratified(repo, decision, &before, &after)? {
            found.push("a current policy v4 settlement must be ratified by the owner's pinned answer to its round's digest".into());
        }
        let reason = get(decision, "reason")?.as_str().unwrap_or_default();
        let tier = get(&after, "tier")?.as_str();
        if !reason
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .any(|word| !word.is_empty() && Some(word) == tier)
        {
            found.push("reason must name the tier that settled the decision".into());
        }
    } else if marked {
        found.push("only policy v4 settlements can carry a state and ratification".into());
    }
    match filed {
        Filed::Candidate => {
            let differs = !pyvalue::is(get(decision, "dimension")?, "eligibility")
                || !pyvalue::is(get(decision, "status")?, "approved")
                || !pyvalue::is(get(decision, "authority")?, "human")
                || {
                    let outcome = item(&after, "outcome")?;
                    pyvalue::hashable(outcome)?;
                    let mapped = if v4 && pyvalue::is(outcome, "problem") {
                        pyvalue::text("eligible")
                    } else {
                        CANDIDATE_FILINGS
                            .iter()
                            .find(|(settled, _)| pyvalue::is(outcome, settled))
                            .map_or(Value::Null, |(_, filed)| pyvalue::text(filed))
                    };
                    !mapped.py_eq(item(decision, "outcome")?)
                };
            if differs {
                found.push("candidate filing differs from the settled eligibility outcome".into());
            }
        }
        Filed::Admission => {
            if !v4
                || !pyvalue::is(get(decision, "dimension")?, "pre-existing-admission")
                || !pyvalue::is(get(decision, "status")?, "approved")
                || !pyvalue::is(get(decision, "authority")?, "human")
                || !pyvalue::one_of(get(decision, "outcome")?, &["admitted", "not-admitted"])
                || !get(decision, "outcome")?.py_eq(item(&after, "outcome")?)
            {
                found
                    .push("pre-existing admission must file the approved policy v4 outcome".into());
            }
        }
        Filed::Credit => {
            let empty = Value::Object(crate::pyjson::Object::default());
            let facts = pyvalue::get_or(&after, "facts", &empty)?;
            for field in record::FACTS {
                if !get(decision, field)?.py_eq(get(facts, field)?) {
                    found.push("credit filing differs from the settled facts".into());
                    break;
                }
            }
        }
        Filed::Reconciliation(comparison) => {
            let unit = item(decision, "unit")?;
            if !item(&before, "group")?.py_eq(unit) {
                found.push("the settled before-record's `group` is not the reconciled unit".into());
            }
            let disputed = v3::audit(repo, comparison)?
                .is_some_and(|audit| audit.disputed.iter().any(|known| pyvalue::is(unit, known)));
            if !disputed {
                found.push("the unit is not a disputed unit of the pinned comparison".into());
            } else if v4
                && !reconciliation_target(repo, comparison, unit, item(&before, "target")?)?
            {
                found.push("the settled target differs from the audit sample's unit".into());
            }
            if !get(decision, "finding")?.py_eq(item(&after, "outcome")?) {
                found.push("reconciliation filing differs from the settled finding".into());
            }
        }
        Filed::Band(decisions) => found.extend(band_filing_faults(
            repo, decision, &before, &after, filing, decisions,
        )?),
    }
    let cited = match &adoption.cited {
        Some((receipt, scope)) => {
            item(decision, "receipt")?.py_eq(receipt)
                && item(decision, "receipt_scope")?.py_eq(scope)
        }
        None => false,
    };
    if !cited {
        found.push("agent settlement must cite the owner's saved policy adoption".into());
    }
    match filed {
        Filed::Credit if !adoption.credit => found.push(format!(
            "credit stays with the owner under {}; agents settle no credit decision",
            adoption.name
        )),
        Filed::Reconciliation(_) if adoption.credit => found.push(format!(
            "a reconciliation stays on its reconciler route under {}; agents file one only under policy v3",
            adoption.name
        )),
        _ => {}
    }
    let reason = item(decision, "reason")?;
    if !pyvalue::contains(reason, &pyvalue::text(adoption.name))?
        || !pyvalue::contains(reason, &pyvalue::text("agents"))?
    {
        found.push(format!(
            "reason must say agents settled under {}",
            adoption.name
        ));
    }
    Ok(found)
}

pub(crate) fn reconciliation_target(
    repo: &Repo,
    comparison: &Value,
    unit: &Value,
    target: &Value,
) -> Py<bool> {
    let compared = repo.load(&repo.path(item(comparison, "path")?)?)?;
    let sample = repo.load(&repo.path(item(item(&compared, "sample")?, "path")?)?)?;
    for row in pyvalue::iterate(item(&sample, "units")?)? {
        if item(&row, "id")?.py_eq(unit) {
            return Ok(item(&row, "target")?.py_eq(target));
        }
    }
    Ok(false)
}

fn round_ratification(repo: &Repo, path: &str) -> Py<Value> {
    let sheet = repo.load(&repo.join(&format!("{}/round.json", summary::parent(path))))?;
    Ok(get(&sheet, "ratification")?.clone())
}

fn ratified(repo: &Repo, decision: &Value, before: &Value, after: &Value) -> Py<bool> {
    if !pyvalue::is(get(decision, "state")?, "ratified") {
        return Ok(false);
    }
    let path = item(item(after, "before")?, "path")?.py_str();
    let Some(after_path) = summary::after_path(&path) else {
        return Ok(false);
    };
    let pin = round_ratification(repo, &path)?;
    let settlement = item(decision, "settlement")?;
    Ok(pyvalue::is(item(settlement, "path")?, &after_path)
        && pin.py_eq(get(decision, "ratification")?)
        && matches!(
            live::ratification(repo, before, after, &pin),
            Ok(live::Reading::Read | live::Reading::Unread)
        ))
}

pub(crate) fn vetoed(repo: &Repo, pair: &Pair, review: &Value) -> Py<bool> {
    let pin = round_ratification(repo, &pair.path)?;
    if !matches!(
        live::ratification(repo, &pair.before, &pair.after, &pin),
        Ok(live::Reading::Vetoed)
    ) {
        return Ok(false);
    }
    let receipt = repo.load(&repo.path(item(&pin, "path")?)?)?;
    let digest = repo.load(&repo.path(item(item(&receipt, "digest")?, "path")?)?)?;
    pyvalue::contains(item(&digest, "vetoes")?, review)
}

/// The receipt of the policy v3 file at [`v3::POLICY`] when the owner adopted it; a file that cannot be read as
/// the enforced policy adopts nothing.
fn v3_receipt(repo: &Repo) -> Option<Value> {
    let path = repo.join(v3::POLICY);
    if !pyvalue::is_file(&path) || !v3::enforced_terms(repo, &path).ok()? {
        return None;
    }
    let policy = v3::policy(repo, &path).ok()?;
    v3::adopted(repo, &policy)
        .ok()?
        .then(|| policy.receipt.clone())
}

/// The adoption an agent-settled filing cites: the policy its before-record's round runs under.
struct Adoption {
    name: &'static str,
    /// The receipt and `adoption_scope`, `None` when that policy is not adopted.
    cited: Option<(Value, Value)>,
    /// Whether agents may settle credit under it.
    credit: bool,
}

fn filed_under(repo: &Repo, before: &Value) -> Py<Adoption> {
    let v2 = |adopted: Option<Value>| -> Py<Adoption> {
        Ok(Adoption {
            name: "policy v2",
            cited: match adopted {
                Some(adopted) => Some((
                    item(&adopted, "receipt")?.clone(),
                    item(&adopted, "adoption_scope")?.clone(),
                )),
                None => None,
            },
            credit: true,
        })
    };
    let Some(pin) = round_pin(repo, before) else {
        return v2(policy(repo, &repo.join(POLICY))?);
    };
    match governing(repo, &pin)?.1 {
        Governing::V2(path) => v2(policy(repo, &path)?),
        Governing::V4(_) => {
            let policy = live::adopted(repo)?;
            Ok(Adoption {
                name: "policy v4",
                cited: Some((
                    item(&policy, "receipt")?.clone(),
                    item(&policy, "adoption_scope")?.clone(),
                )),
                credit: false,
            })
        }
        Governing::V3(policy) => Ok(Adoption {
            name: "policy v3",
            cited: v3::adopted(repo, &policy)?
                .then(|| (policy.receipt.clone(), policy.adoption_scope.clone())),
            credit: false,
        }),
        Governing::Refused(_) => Ok(Adoption {
            name: "policy v3",
            cited: None,
            credit: false,
        }),
    }
}

/// Why a current impact decision does not file the label its settlement agreed: another outcome or dimension, a card
/// or boundary other than the ones the settlement read, no confirmed inspection sourced from the settled
/// before-record, or a subject whose approved admission does not hold the admitting after-record.
fn band_filing_faults(
    repo: &Repo,
    decision: &Value,
    before: &Value,
    after: &Value,
    filing: &Value,
    decisions: &[Value],
) -> Py<Vec<String>> {
    let mut found = Vec::new();
    let differs = !pyvalue::is(get(decision, "dimension")?, "impact")
        || !pyvalue::is(get(decision, "status")?, "approved")
        || !pyvalue::is(get(decision, "authority")?, "human")
        || !get(decision, "outcome")?.py_eq(get(after, "outcome")?);
    if differs {
        found.push("impact filing differs from the settled label".into());
    }
    let card = get(filing, "card")?;
    let evidence = pyvalue::iterate(get(decision, "evidence")?)?;
    if !card.truthy() || !evidence.iter().any(|pin| pin.py_eq(card)) {
        found.push("impact filing must pin the card the settlement read".into());
    }
    let (_, first) = record::recommender(before)?;
    let recommender = get(&first, "model")?.py_str();
    let mut inspectors = Vec::new();
    for answer in pyvalue::iterate(item(before, "answers")?)? {
        if item(&answer, "blind")?.truthy() {
            inspectors.push(get(&answer, "model")?.py_str());
        }
    }
    let mut inspected = false;
    for check in pyvalue::iterate(get(decision, "independent_checks")?)? {
        let checker = get(&check, "checker")?.py_str();
        inspected |= pyvalue::is(get(&check, "result")?, "confirmed")
            && get(&check, "source")?.py_eq(get(after, "before")?)
            && inspectors
                .iter()
                .any(|model| !model.is_empty() && checker.contains(model.as_str()))
            && !recommender.is_empty()
            && !checker.contains(recommender.as_str())
            && get(&check, "independent_of")?
                .py_str()
                .contains(recommender.as_str());
    }
    if !inspected {
        found.push(
            "impact filing needs a confirmed independent check whose source is the settled before-record, whose `checker` names a blind inspector's model and whose `independent_of` names the recommender's".into(),
        );
    }
    if !boundary_in_force(decisions)?.is_some_and(|boundary| {
        get(decision, "boundary").is_ok_and(|pinned| boundary.py_eq(pinned))
    }) {
        found.push("impact filing must pin the boundary in force: the one every approved impact decision the owner settled pins".into());
    }
    let subject = get(decision, "subject")?;
    if !admitted_as(repo, before, decisions)? {
        found.push(if under_v4(repo, before)? {
            "the current records must show the same approved admission as the label".into()
        } else {
            "the current records must show the settled candidate admitted as this subject: the claim names the family, and its eligibility and the family's are approved by the owner".into()
        });
    }
    let admission = repo.load(&repo.path(item(item(filing, "admission")?, "path")?)?)?;
    match read_card(
        repo,
        before,
        pyvalue::is(get(&admission, "outcome")?, "admitted"),
    )? {
        CardRead::Changed => found.push(card_changed(subject)),
        CardRead::Read(Some(reason)) => found.push(reason),
        CardRead::Read(None) => {}
    }
    let mut others = false;
    for other in decisions {
        others |= pyvalue::is(get(other, "dimension")?, "impact")
            && get(other, "subject")?.py_eq(subject)
            && !get(other, "id")?.py_eq(get(decision, "id")?);
    }
    if others {
        found.push("an agent-filed label must be its subject's only impact decision; a relabel is the owner's".into());
    }
    Ok(found)
}

/// What the card a label's `filing` names shows about the case the parties read.
enum CardRead {
    /// The card no longer has the hash the filing pins.
    Changed,
    /// The card as pinned, with why it fails: not one `calibration check` accepts, or not stated in the case.
    Read(Option<String>),
}

fn card_changed(subject: &Value) -> String {
    format!(
        "`filing.card` must pin the card of {} as it is, one that `calibration check` accepts",
        subject.py_str()
    )
}

/// Read the card the band before-record's `filing` names against the case file it pins: the card must be one
/// `calibration check` accepts, and the case must state each of its fields word for word.
fn read_card(repo: &Repo, before: &Value, pre_existing: bool) -> Py<CardRead> {
    let filing = item(before, "filing")?;
    let subject = item(filing, "subject")?;
    let target = item(before, "target")?;
    let pin = item(filing, "card")?;
    if !record::pinned(repo, pin)? {
        return Ok(CardRead::Changed);
    }
    let card = repo.load(&repo.path(item(pin, "path")?)?)?;
    if !valid_card(repo, &card, subject, target, pre_existing) {
        return Ok(CardRead::Read(Some(card_changed(subject))));
    }
    let case = pyvalue::read_text(&repo.path(item(item(before, "case")?, "path")?)?)?;
    let mut held = true;
    for text in card_text(&card)? {
        held &= case.contains(&text);
    }
    Ok(CardRead::Read((!held).then(|| {
        format!(
            "the case the parties read must state the filed card of {} word for word: its domain, attribution, consequence, exposure, controls, reversibility, workload, change activity, grouping and limits",
            subject.py_str()
        )
    })))
}
