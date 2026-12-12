//! `ruling replay` of a version 4 policy: which saved decisions its unanimous and panel tiers would have settled,
//! how many of those stand, and what each round's veto digest would have held. It reads records, settles nothing
//! and grants no authority.

use super::{int, object};
use crate::delegation::v3::Bar;
use crate::delegation::v4::{self, Counted, Gates, Policy, Tier};
use crate::pyjson::{Object, Value};
use crate::pyvalue::{self, Py, item};
use crate::ruling::summary::Pair;
use crate::ruling::{Repo, record};

const OWNER: &str = "owner";
const NEW_PROBLEM: &str = "problem";

struct Difference {
    path: String,
    round: Value,
    tier: Tier,
    agreed: String,
    decided: Vec<String>,
}

#[derive(Default)]
struct Settled {
    passed: u64,
    stands: u64,
    pull_requests: Vec<Value>,
    outcomes: Vec<(Value, u64, u64)>,
}

impl Settled {
    fn add(&mut self, target: &Value, outcome: &Value, stands: bool) -> Py<()> {
        self.passed += 1;
        self.stands += u64::from(stands);
        pyvalue::hashable(target)?;
        if !self.pull_requests.iter().any(|known| known.py_eq(target)) {
            self.pull_requests.push(target.clone());
        }
        pyvalue::hashable(outcome)?;
        let at = match self
            .outcomes
            .iter()
            .position(|(known, _, _)| known.py_eq(outcome))
        {
            Some(at) => at,
            None => {
                self.outcomes.push((outcome.clone(), 0, 0));
                self.outcomes.len() - 1
            }
        };
        self.outcomes[at].1 += 1;
        self.outcomes[at].2 += u64::from(stands);
        Ok(())
    }

    fn sort(&mut self) -> Py<()> {
        self.pull_requests = pyvalue::sorted(std::mem::take(&mut self.pull_requests))?;
        let order = pyvalue::sorted(
            self.outcomes
                .iter()
                .map(|(outcome, _, _)| outcome.clone())
                .collect(),
        )?;
        let outcomes = std::mem::take(&mut self.outcomes);
        self.outcomes = order
            .iter()
            .filter_map(|outcome| {
                outcomes
                    .iter()
                    .find(|(known, _, _)| known.py_eq(outcome))
                    .cloned()
            })
            .collect();
        Ok(())
    }

    fn to_value(&self, bar: &Bar) -> Value {
        object(vec![
            ("passed", int(self.passed)),
            ("stands", int(self.stands)),
            ("pull_requests", Value::Array(self.pull_requests.clone())),
            ("entry_bar_met", Value::Bool(self.met(bar))),
            (
                "outcomes",
                Value::Array(
                    self.outcomes
                        .iter()
                        .map(|(outcome, passed, stands)| {
                            object(vec![
                                ("outcome", outcome.clone()),
                                ("passed", int(passed)),
                                ("stands", int(stands)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    fn met(&self, bar: &Bar) -> bool {
        bar.met(self.passed, self.pull_requests.len() as u64, self.stands)
    }
}

struct Row {
    kind: &'static str,
    gates: Option<Gates>,
    decisions: u64,
    never_needed: u64,
    unread: u64,
    unanimous: Settled,
    panel: Settled,
    /// New problems settled; they meet their own entry bar, apart from the type's other outcomes.
    problems: Settled,
    /// Decisions that went to the owner although the parties gave an answer a tier accepts.
    held: u64,
    /// Each reason a decision went to the owner, with its decisions; one decision can have several.
    reasons: Vec<(String, u64)>,
}

impl Row {
    fn needed(&self) -> u64 {
        self.decisions - self.never_needed - self.unread
    }

    fn settled(&self) -> u64 {
        self.unanimous.passed + self.panel.passed + self.problems.passed
    }

    fn stands(&self) -> u64 {
        self.unanimous.stands + self.panel.stands + self.problems.stands
    }

    /// Each tier with the entry bar it must meet.
    fn tiers<'a>(&'a self, policy: &'a Policy) -> [(&'a Settled, &'a Bar); 3] {
        [
            (&self.unanimous, &policy.sampled),
            (&self.panel, &policy.in_full),
            (&self.problems, &policy.in_full),
        ]
    }
}

/// What one round's veto digest would have held.
struct Round {
    name: Value,
    unanimous: u64,
    panel: u64,
    new_problems: u64,
    owner: u64,
    vetoes: Vec<(&'static str, u64)>,
}

impl Round {
    fn sample(&self, policy: &Policy) -> u64 {
        self.unanimous.div_ceil(policy.sample)
    }

    fn tripped(&self, policy: &Policy) -> Vec<&'static str> {
        self.vetoes
            .iter()
            .filter(|(_, vetoes)| *vetoes >= policy.vetoes_per_digest)
            .map(|(kind, _)| *kind)
            .collect()
    }
}

pub struct Replay {
    source: String,
    policy: Policy,
    rows: Vec<Row>,
    rounds: Vec<Round>,
    differences: Vec<Difference>,
}

fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Unanimous => "unanimous",
        Tier::Panel => "panel",
    }
}

fn bar_value(bar: &Bar) -> Value {
    object(vec![
        ("decisions", int(bar.decisions)),
        ("pull_requests", int(bar.pull_requests)),
        ("agreement_percent", int(bar.agreement_percent)),
    ])
}

fn describe(bar: &Bar) -> String {
    format!(
        "{} decisions that pass on {} pull requests, {}% of them the decision that stands",
        bar.decisions, bar.pull_requests, bar.agreement_percent
    )
}

fn percent(part: u64, whole: u64) -> String {
    (part * 100)
        .checked_div(whole)
        .map_or_else(|| "-".into(), |share| format!("{share}%"))
}

/// `replay(pairs, policy)`: every decided pair counted under its decision type's version 4 gates.
pub fn replay(repo: &Repo, pairs: &[Pair], policy: Policy, source: &str) -> Py<Replay> {
    let mut rows: Vec<Row> = policy
        .gates
        .iter()
        .map(|(kind, gates)| Row {
            kind,
            gates: gates.clone(),
            decisions: 0,
            never_needed: 0,
            unread: 0,
            unanimous: Settled::default(),
            panel: Settled::default(),
            problems: Settled::default(),
            held: 0,
            reasons: Vec::new(),
        })
        .collect();
    let mut rounds: Vec<Round> = Vec::new();
    let mut differences = Vec::new();
    for (position, pair) in pairs.iter().enumerate() {
        if !pair.after.truthy() {
            continue;
        }
        let before = &pair.before;
        let kind = item(before, "decision_type")?;
        let Some(row) = rows.iter_mut().find(|row| pyvalue::is(kind, row.kind)) else {
            continue;
        };
        row.decisions += 1;
        pyvalue::hashable(&pair.round)?;
        let at = match rounds
            .iter()
            .position(|round| round.name.py_eq(&pair.round))
        {
            Some(at) => at,
            None => {
                rounds.push(Round {
                    name: pair.round.clone(),
                    unanimous: 0,
                    panel: 0,
                    new_problems: 0,
                    owner: 0,
                    vetoes: Vec::new(),
                });
                rounds.len() - 1
            }
        };
        let round = &mut rounds[at];
        let Some(gates) = &row.gates else {
            round.owner += 1;
            continue;
        };
        match v4::count(repo, &policy, position, pairs, gates)? {
            Counted::NeverNeeded => row.never_needed += 1,
            Counted::Unread => row.unread += 1,
            Counted::Owner { agreed, reasons } => {
                round.owner += 1;
                row.held += u64::from(agreed);
                for reason in reasons {
                    match row.reasons.iter_mut().find(|(known, _)| *known == reason) {
                        Some(slot) => slot.1 += 1,
                        None => row.reasons.push((reason, 1)),
                    }
                }
            }
            Counted::Passed {
                tier,
                settled,
                decisions,
                stands,
            } => {
                let outcome = item(&settled, "outcome")?;
                let target = item(before, "target")?;
                if pyvalue::is(outcome, NEW_PROBLEM) {
                    row.problems.add(target, outcome, stands)?;
                    round.new_problems += 1;
                } else {
                    match tier {
                        Tier::Unanimous => {
                            row.unanimous.add(target, outcome, stands)?;
                            round.unanimous += 1;
                        }
                        Tier::Panel => {
                            row.panel.add(target, outcome, stands)?;
                            round.panel += 1;
                        }
                    }
                }
                if !stands {
                    match round
                        .vetoes
                        .iter_mut()
                        .find(|(known, _)| *known == row.kind)
                    {
                        Some(slot) => slot.1 += 1,
                        None => round.vetoes.push((row.kind, 1)),
                    }
                    let mut decided = Vec::new();
                    for decision in &decisions {
                        decided.push(record::pick(decision)?);
                    }
                    differences.push(Difference {
                        path: pair.path.clone(),
                        round: pair.round.clone(),
                        tier,
                        agreed: record::pick(&settled)?,
                        decided,
                    });
                }
            }
        }
    }
    for row in &mut rows {
        row.unanimous.sort()?;
        row.panel.sort()?;
        row.problems.sort()?;
    }
    Ok(Replay {
        source: source.to_string(),
        policy,
        rows,
        rounds,
        differences,
    })
}

impl Replay {
    /// The replay as `--json` prints it.
    pub fn to_value(&self) -> Value {
        let mut types = Object::default();
        for row in &self.rows {
            let mut members = vec![
                (
                    "gate",
                    row.gates.as_ref().map_or_else(
                        || pyvalue::text(OWNER),
                        |gates| pyvalue::text(&gates.describe()),
                    ),
                ),
                ("decisions", int(row.decisions)),
            ];
            if row.gates.is_some() {
                members.extend([
                    ("never_needed", int(row.never_needed)),
                    ("settled_by_agents_unread", int(row.unread)),
                    ("unanimous", row.unanimous.to_value(&self.policy.sampled)),
                    ("panel", row.panel.to_value(&self.policy.in_full)),
                    ("new_problems", row.problems.to_value(&self.policy.in_full)),
                    ("agreed_and_held", int(row.held)),
                    (
                        "owner",
                        Value::Array(
                            row.reasons
                                .iter()
                                .map(|(reason, decisions)| {
                                    object(vec![
                                        ("reason", pyvalue::text(reason)),
                                        ("decisions", int(decisions)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ]);
            }
            types.insert(row.kind.to_string(), object(members));
        }
        let rounds = self
            .rounds
            .iter()
            .map(|round| {
                object(vec![
                    ("round", round.name.clone()),
                    ("unanimous", int(round.unanimous)),
                    ("unanimous_sampled", int(round.sample(&self.policy))),
                    ("panel", int(round.panel)),
                    ("new_problems", int(round.new_problems)),
                    ("owner", int(round.owner)),
                    (
                        "vetoes",
                        Value::Object(
                            round
                                .vetoes
                                .iter()
                                .map(|(kind, vetoes)| ((*kind).to_string(), int(vetoes)))
                                .collect(),
                        ),
                    ),
                    (
                        "circuit_breaker",
                        Value::Array(
                            round
                                .tripped(&self.policy)
                                .into_iter()
                                .map(pyvalue::text)
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect();
        let differences = self
            .differences
            .iter()
            .map(|difference| {
                object(vec![
                    ("path", pyvalue::text(&difference.path)),
                    ("round", difference.round.clone()),
                    ("tier", pyvalue::text(tier_name(difference.tier))),
                    ("agreed", pyvalue::text(&difference.agreed)),
                    (
                        "decided",
                        Value::Array(
                            difference
                                .decided
                                .iter()
                                .map(|pick| pyvalue::text(pick))
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect();
        object(vec![
            ("policy", pyvalue::text(&self.source)),
            ("status", self.policy.status.clone()),
            (
                "entry",
                object(vec![
                    ("sampled", bar_value(&self.policy.sampled)),
                    ("in_full", bar_value(&self.policy.in_full)),
                ]),
            ),
            ("decision_types", Value::Object(types)),
            ("rounds", Value::Array(rounds)),
            ("differences", Value::Array(differences)),
        ])
    }

    pub fn render(&self) -> String {
        let policy = &self.policy;
        let mut lines = vec![
            format!("Policy: {}, {}", self.source, policy.status.py_str()),
            format!(
                "Entry bar of a sampled tier, unanimous settlements: {}.",
                describe(&policy.sampled)
            ),
            format!(
                "Entry bar of a tier read in full, panel settlements and new problems: {}.",
                describe(&policy.in_full)
            ),
            String::new(),
            "| Decision type | Gate | Decisions | Never needed | Unanimous: stands / passed | Panel: stands / passed | New problems: stands / passed | Owner | Settled by agents | Stands | Entry bar: unanimous, panel, new problems |".into(),
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |".into(),
        ];
        let met = |(settled, bar): (&Settled, &Bar)| {
            if settled.passed == 0 {
                "-"
            } else if settled.met(bar) {
                "met"
            } else {
                "not met"
            }
        };
        let (mut needed, mut settled, mut stands, mut open, mut open_stands) = (0, 0, 0, 0, 0);
        for row in &self.rows {
            lines.push(match &row.gates {
                None => format!(
                    "| {} | {OWNER} | {} | | | | | {} | 0 | | |",
                    row.kind, row.decisions, row.decisions
                ),
                Some(gates) => {
                    let [unanimous, panel, problems] = row.tiers(policy);
                    format!(
                        "| {} | {} | {} | {} | {} / {} | {} / {} | {} / {} | {} | {} / {} ({}) | {} | {}, {}, {} |",
                        row.kind,
                        gates.describe(),
                        row.decisions,
                        row.never_needed,
                        row.unanimous.stands,
                        row.unanimous.passed,
                        row.panel.stands,
                        row.panel.passed,
                        row.problems.stands,
                        row.problems.passed,
                        row.needed() - row.settled(),
                        row.settled(),
                        row.needed(),
                        percent(row.settled(), row.needed()),
                        percent(row.stands(), row.settled()),
                        met(unanimous),
                        met(panel),
                        met(problems),
                    )
                }
            });
            needed += if row.gates.is_some() {
                row.needed()
            } else {
                row.decisions
            };
            settled += row.settled();
            stands += row.stands();
            for (tier, bar) in row.tiers(policy) {
                if tier.met(bar) {
                    open += tier.passed;
                    open_stands += tier.stands;
                }
            }
        }
        lines.extend([
            String::new(),
            format!(
                "Agents settle {settled} of the {needed} decisions that needed one ({}); {stands} of them stand ({}).",
                percent(settled, needed),
                percent(stands, settled)
            ),
            format!(
                "Tiers that meet their entry bar settle {open} ({}); {open_stands} of them stand ({}).",
                percent(open, needed),
                percent(open_stands, open)
            ),
        ]);
        let mut section = |title: &str, items: Vec<String>| {
            if !items.is_empty() {
                lines.extend([String::new(), title.to_string()]);
                lines.extend(items);
            }
        };
        section(
            "Decisions that still go to the owner, by reason; one decision can have several:",
            self.rows
                .iter()
                .flat_map(|row| {
                    row.reasons
                        .iter()
                        .map(|(reason, decisions)| format!("- {} {reason}: {decisions}", row.kind))
                })
                .collect(),
        );
        section(
            "Settled answers by tier and outcome, as stands / passed:",
            self.rows
                .iter()
                .flat_map(|row| {
                    [("unanimous", &row.unanimous), ("panel", &row.panel)]
                        .into_iter()
                        .flat_map(move |(tier, settled)| {
                            settled
                                .outcomes
                                .iter()
                                .map(move |(outcome, passed, stands)| {
                                    format!(
                                        "- {} {tier} {}: {stands} / {passed}",
                                        row.kind,
                                        outcome.py_str()
                                    )
                                })
                        })
                        .chain((row.problems.passed > 0).then(|| {
                            format!(
                                "- {} new problems: {} / {}",
                                row.kind, row.problems.stands, row.problems.passed
                            )
                        }))
                })
                .collect(),
        );
        section(
            "Decided differently from the settled answer, each a veto in its round's digest:",
            self.differences
                .iter()
                .map(|difference| {
                    format!(
                        "- {} ({}): settled {}; decided {}",
                        difference.path,
                        tier_name(difference.tier),
                        difference.agreed,
                        difference.decided.join(" and ")
                    )
                })
                .collect(),
        );
        section(
            "Settled by agents and not read by the owner, counted on neither side:",
            self.rows
                .iter()
                .filter(|row| row.unread > 0)
                .map(|row| format!("- {}: {}", row.kind, row.unread))
                .collect(),
        );
        lines.extend([
            String::new(),
            format!(
                "Each round's veto digest: every panel settlement and new problem in full, 1 in {} unanimous settlements sampled, and the vetoes the owner's decisions imply. The circuit breaker trips at {} vetoes of one type in one digest.",
                policy.sample, policy.vetoes_per_digest
            ),
            String::new(),
            "| Round | Unanimous | Sampled | Panel | New problems | Owner | Vetoes | Circuit breaker |".into(),
            "| --- | --- | --- | --- | --- | --- | --- | --- |".into(),
        ]);
        for round in &self.rounds {
            let vetoes = round
                .vetoes
                .iter()
                .map(|(kind, vetoes)| format!("{kind} {vetoes}"))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} |",
                round.name.py_str(),
                round.unanimous,
                round.sample(policy),
                round.panel,
                round.new_problems,
                round.owner,
                vetoes,
                round.tripped(policy).join(", ")
            ));
        }
        lines.extend([
            String::new(),
            "Not replayed: the saved reproduction or code trace a new problem needs, the five audit calls, the reading in full of a tier's first round and of a stated gap or conflict, pausing a type after its circuit breaker trips, and ratification. The owner made these decisions with the parties' picks visible, so agreement here is an upper bound. The replay settles nothing and grants no authority.".into(),
        ]);
        lines.join("\n")
    }
}
