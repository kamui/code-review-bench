//! Policy v4, settlement with a veto digest (ADR-0009): the policy file, its two tiers and how a decided pair counts
//! under them. Live routing also requires the exact adopted policy and receipt.

use super::v3::{self, Bar, Gate, refused, whole};
use crate::pyjson::Value;
use crate::pytext::PyPath;
use crate::pyvalue::{self, Py, get, item};
use crate::ruling::summary::{self, Pair};
use crate::ruling::{Repo, record};

const OWNER: &str = "owner";
const REQUIRED_ASKS: [&str; 3] = ["cannot-tell", "relied-on", "reviews-saved-ruling"];
const OPTIONAL_ASKS: [&str; 1] = ["problem"];
const READ_IN_FULL: [&str; 4] = [
    "panel",
    "new-problem",
    "first-round-of-tier",
    "gap-or-conflict",
];
/// What the digest must list in full for the replay's read-in-full bar to be the one that applies.
const BARRED_IN_FULL: [&str; 2] = ["panel", "new-problem"];
const TERMS: [&str; 16] = [
    "version",
    "status",
    "receipt",
    "adoption_scope",
    "written",
    "always_ask",
    "entry",
    "settlement",
    "digest",
    "audit_calls_to_owner",
    "evidence",
    "circuit_breaker",
    "on_veto",
    "on_model_replacement",
    "supersedes",
    "decision_types",
];

const UNCOUNTED: &str =
    "first answers that do not count: contract 1, reconstructed, same-family or written late";
const REVIEW: &str = "a review of a saved ruling";
const RESERVED: &str = "an outcome reserved to the owner";
const CREDIT_FACT: &str = "could not tell a credit fact";
const NO_MAJORITY: &str = "no answer the gate accepts";
const PANEL_EXCLUDED: &str = "an outcome a panel cannot settle";

/// The tier that settles a decision: every party agrees, or a panel majority settles it and the digest lists it.
#[derive(Clone, Copy, PartialEq)]
pub enum Tier {
    Unanimous,
    Panel,
}

/// A decision type's gates: the unanimous tier, and a panel majority of the recommender and two blind answers when
/// the type has one. A panel never settles an outcome it excludes.
#[derive(Clone)]
pub struct Gates {
    pub unanimous: Gate,
    pub panel: Option<Vec<String>>,
}

impl Gates {
    pub fn describe(&self) -> String {
        let unanimous = self.unanimous.describe();
        match &self.panel {
            None => unanimous,
            Some(excludes) if excludes.is_empty() => {
                format!("{unanimous}; else a panel majority of 3")
            }
            Some(excludes) => format!(
                "{unanimous}; else a panel majority of 3, never {}",
                excludes.join(" or ")
            ),
        }
    }
}

pub struct Policy {
    pub status: Value,
    /// The entry bar of a tier whose settlements the owner reads one in N of.
    pub sampled: Bar,
    /// The entry bar of a tier whose every settlement the digest lists in full: panels and new problems.
    pub in_full: Bar,
    pub vetoes_per_digest: u64,
    pub sample: u64,
    /// The outcomes no tier settles.
    reserved: Vec<&'static str>,
    pub gates: Vec<(&'static str, Option<Gates>)>,
}

/// Refuses `value` unless it is an object with exactly `keys`.
fn exactly(value: &Value, name: &str, keys: &[&str]) -> Py<()> {
    let Value::Object(members) = value else {
        return refused(format!("`{name}` must be an object"));
    };
    if members.len() != keys.len() || keys.iter().any(|key| members.get(key).is_none()) {
        return refused(format!("`{name}` must hold exactly {}", keys.join(", ")));
    }
    Ok(())
}

fn gates(name: &str, outcomes: &[&str], blind: usize, rule: &Value) -> Py<Option<Gates>> {
    if pyvalue::is(rule, OWNER) {
        return Ok(None);
    }
    let Value::Object(members) = rule else {
        return refused(format!("`{name}` must be \"{OWNER}\" or a gate"));
    };
    let unanimous: crate::pyjson::Object = members
        .iter()
        .filter(|(key, _)| *key != "panel")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let panel = match members.get("panel") {
        None | Some(Value::Bool(false)) => None,
        Some(Value::Object(panel)) => {
            if panel.iter().any(|(key, _)| key != "excludes") {
                return refused(format!(
                    "`{name}` has a panel field the replay does not apply"
                ));
            }
            let mut excludes = Vec::new();
            if let Some(named) = panel.get("excludes") {
                for outcome in pyvalue::iterate(named)? {
                    let Value::Str(outcome) = outcome else {
                        return refused(format!("`{name}` panel excludes outcomes by name"));
                    };
                    if !outcomes.contains(&outcome.as_str()) {
                        return refused(format!(
                            "`{name}` panel excludes `{outcome}`, which is not one of its outcomes"
                        ));
                    }
                    excludes.push(outcome);
                }
            }
            if blind != 2 {
                return refused(format!(
                    "`{name}` has a panel, and its records hold {blind} blind answers, not 2"
                ));
            }
            Some(excludes)
        }
        Some(_) => return refused(format!("`{name}` panel must be false or name its excludes")),
    };
    let Some(unanimous) = v3::gate(name, blind, &Value::Object(unanimous))? else {
        return refused(format!("`{name}` must be \"{OWNER}\" or a gate"));
    };
    Ok(Some(Gates { unanimous, panel }))
}

fn bar(entry: &Value, name: &str) -> Py<Bar> {
    exactly(
        entry,
        name,
        &["decisions", "pull_requests", "agreement_percent"],
    )?;
    let bar = Bar {
        decisions: whole(get(entry, "decisions")?, "decisions")?,
        pull_requests: whole(get(entry, "pull_requests")?, "pull_requests")?,
        agreement_percent: whole(get(entry, "agreement_percent")?, "agreement_percent")?,
    };
    if bar.agreement_percent > 100 {
        return refused("`agreement_percent` is at most 100");
    }
    Ok(bar)
}

/// The version 4 policy at `source`. A gate, bar, sample or breaker term the replay would not apply as written is
/// refused, so a replayed gate is never looser than the policy's text. The replay applies no other term; `settlement`,
/// `evidence`, `audit_calls_to_owner`, `on_veto`, `on_model_replacement` and the reading of a tier's first round and
/// of a stated gap are named in its output as not replayed.
pub fn policy(repo: &Repo, source: &PyPath) -> Py<Policy> {
    let value = repo.load(source)?;
    let Value::Object(terms) = &value else {
        return refused("the policy must be an object");
    };
    if let Some((term, _)) = terms.iter().find(|(key, _)| !TERMS.contains(&key.as_str())) {
        return refused(format!("`{term}` is a term the replay does not know"));
    }
    if !get(&value, "version")?.py_eq(&Value::Int("4".into())) {
        return refused("the version 4 replay reads version 4");
    }
    if !pyvalue::one_of(get(&value, "status")?, &["draft", "proposed", "adopted"]) {
        return refused("`status` must be \"draft\", \"proposed\" or \"adopted\"");
    }
    if !pyvalue::is(get(&value, "written")?, "before-question") {
        return refused("`written` must keep policy v2's value");
    }
    let mut reserved = record::COULD_NOT_TELL.to_vec();
    reserved.push("relied-on");
    let mut asked = Vec::new();
    for ask in pyvalue::iterate(get(&value, "always_ask")?)? {
        match ask {
            Value::Str(name) if REQUIRED_ASKS.contains(&name.as_str()) => asked.push(name),
            Value::Str(name) if OPTIONAL_ASKS.contains(&name.as_str()) => {
                reserved.push("problem");
                asked.push(name);
            }
            _ => return refused("`always_ask` names a term the replay does not apply"),
        }
    }
    if REQUIRED_ASKS
        .iter()
        .any(|required| !asked.iter().any(|name| name == required))
    {
        return refused("`always_ask` must keep cannot-tell, relied-on and reviews-saved-ruling");
    }
    let entry = get(&value, "entry")?;
    exactly(entry, "entry", &["sampled", "in_full"])?;
    let (sampled, in_full) = (
        bar(get(entry, "sampled")?, "entry.sampled")?,
        bar(get(entry, "in_full")?, "entry.in_full")?,
    );
    let breaker = get(&value, "circuit_breaker")?;
    exactly(breaker, "circuit_breaker", &["vetoes_per_digest"])?;
    let vetoes_per_digest = whole(get(breaker, "vetoes_per_digest")?, "vetoes_per_digest")?;
    let digest = get(&value, "digest")?;
    exactly(digest, "digest", &["in_full", "unanimous_sample"])?;
    let mut read = Vec::new();
    for listed in pyvalue::iterate(get(digest, "in_full")?)? {
        match listed {
            Value::Str(listed) if READ_IN_FULL.contains(&listed.as_str()) => read.push(listed),
            _ => {
                return refused(format!(
                    "`digest.in_full` names only {}",
                    READ_IN_FULL.join(", ")
                ));
            }
        }
    }
    if BARRED_IN_FULL
        .iter()
        .any(|needed| !read.iter().any(|listed| listed == needed))
    {
        return refused("`digest.in_full` must list panel and new-problem");
    }
    let sample = match get(digest, "unanimous_sample")? {
        Value::Str(text) => text
            .strip_prefix("1-in-")
            .and_then(|count| count.parse().ok())
            .filter(|count| *count > 0),
        _ => None,
    };
    let Some(sample) = sample else {
        return refused("`digest.unanimous_sample` must read 1-in-N");
    };
    let types = get(&value, "decision_types")?;
    let Value::Object(named) = types else {
        return refused("`decision_types` must name every decision type");
    };
    let mut gated = Vec::new();
    for (name, outcomes, blind) in record::DECISION_TYPES {
        if named.get(name).is_none() {
            return refused(format!("`decision_types` does not name `{name}`"));
        }
        gated.push((name, gates(name, outcomes, blind, get(types, name)?)?));
    }
    if named.len() != gated.len() {
        return refused("`decision_types` names a decision type the records do not have");
    }
    Ok(Policy {
        status: get(&value, "status")?.clone(),
        sampled,
        in_full,
        vetoes_per_digest,
        sample,
        reserved,
        gates: gated,
    })
}

/// How a decided pair counts under its decision type's gates.
pub enum Counted {
    /// A label asked after admission whose every decision that stands is `not-applicable`.
    NeverNeeded,
    /// Settled by agents with no later owner record, so it counts on neither side.
    Unread,
    /// Still the owner's, with why; `agreed` when the parties gave an answer a tier accepts.
    Owner { agreed: bool, reasons: Vec<String> },
    /// Settled by `tier` on `settled`; `stands` when it is every decision that stands.
    Passed {
        tier: Tier,
        settled: Value,
        decisions: Vec<Value>,
        stands: bool,
    },
}

fn could_not_tell_a_fact(answer: &Value) -> Py<bool> {
    Ok(match get(answer, "facts")? {
        Value::Object(facts) => facts
            .iter()
            .any(|(_, value)| pyvalue::is(value, "cannot-tell")),
        _ => false,
    })
}

/// `count(pair)`: the pair at `position` counted under `gates`, with later reviews in `pairs` deciding what stands.
pub fn count(
    repo: &Repo,
    policy: &Policy,
    position: usize,
    pairs: &[Pair],
    gates: &Gates,
) -> Py<Counted> {
    let pair = &pairs[position];
    let before = &pair.before;
    let decisions = summary::final_decisions(repo, position, pairs)?;
    let mut unneeded = gates.unanimous.after_admission && !decisions.is_empty();
    for decision in &decisions {
        unneeded = unneeded && pyvalue::is(item(decision, "outcome")?, v3::NEVER_NEEDED);
    }
    if unneeded {
        return Ok(Counted::NeverNeeded);
    }
    if v3::settled_by_agents(pair)? && summary::successors(repo, position, pairs)?.is_empty() {
        return Ok(Counted::Unread);
    }
    choose(repo, policy, before, gates, decisions)
}

pub(super) fn choose(
    repo: &Repo,
    policy: &Policy,
    before: &Value,
    gates: &Gates,
    decisions: Vec<Value>,
) -> Py<Counted> {
    let mut reasons = Vec::new();
    if !summary::eligible(before)? {
        reasons.push(UNCOUNTED.to_string());
    }
    if item(before, "reviews")?.truthy() {
        reasons.push(REVIEW.to_string());
    }
    let (tier, settled, parties) = if v3::agreement(repo, before, gates.unanimous)? {
        let (_, first) = record::recommender(before)?;
        (
            Tier::Unanimous,
            first,
            pyvalue::iterate(item(before, "answers")?)?,
        )
    } else {
        match (&gates.panel, summary::majority(repo, before)?) {
            (Some(excludes), Some((settled, agreeing))) => {
                let outcome = item(&settled, "outcome")?;
                if excludes
                    .iter()
                    .any(|excluded| pyvalue::is(outcome, excluded))
                {
                    reasons.push(PANEL_EXCLUDED.to_string());
                }
                (Tier::Panel, settled, agreeing)
            }
            _ => {
                reasons.insert(0, NO_MAJORITY.to_string());
                return Ok(Counted::Owner {
                    agreed: false,
                    reasons,
                });
            }
        }
    };
    for answer in &parties {
        if pyvalue::one_of(item(answer, "outcome")?, &policy.reserved)
            && !reasons.iter().any(|known| known == RESERVED)
        {
            reasons.push(RESERVED.to_string());
        }
        if could_not_tell_a_fact(answer)? && !reasons.iter().any(|known| known == CREDIT_FACT) {
            reasons.push(CREDIT_FACT.to_string());
        }
    }
    if !reasons.is_empty() {
        return Ok(Counted::Owner {
            agreed: true,
            reasons,
        });
    }
    let stands = summary::agrees(&settled, &decisions)?;
    Ok(Counted::Passed {
        tier,
        settled,
        decisions,
        stands,
    })
}
