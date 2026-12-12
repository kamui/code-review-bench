//! `bench-tools ruling replay` counts what a version 3 policy's gates would have passed among decided records. These
//! cases use the closed round of the `ruling-route-settles-level-1` corpus case: fifteen credit decisions on four
//! pull requests, each with the recommender and two blind assessors agreeing and the owner deciding the same.

#[path = "behavior_contracts/packed.rs"]
mod packed;
use bench_tools::pyjson::{self, Dumps, Duplicates, Value};
use bench_tools::pytext::PyPath;
use bench_tools::ruling::{Repo, replay, summary};
use bench_tools::sha256::hex_digest;
use std::path::{Path, PathBuf};

const AFTER: &str = "docs/research/earned-2026-01-01/rulings/case-3.after.json";
const POLICY: &str = "bench/grading/delegation.v3.json";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn json(text: &str) -> Value {
    pyjson::loads(text, Duplicates::KeepLast).unwrap()
}

fn decode(text: &str) -> Vec<u8> {
    let digit = |byte: u8| match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let bytes: Vec<u8> = text.bytes().filter(|byte| *byte != b'=').collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut bits = 0u32;
        for (at, byte) in chunk.iter().enumerate() {
            bits |= u32::from(digit(*byte)) << (18 - 6 * at);
        }
        out.extend_from_slice(&bits.to_be_bytes()[1..chunk.len()]);
    }
    out
}

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn root(name: &str) -> Root {
    let corpus = packed::read_to_string(
        &repository().join("tools/behavior_contracts/ruling-record.v1.json"),
    )
    .unwrap();
    let corpus = json(&corpus);
    let case = corpus
        .as_object()
        .unwrap()
        .get("cases")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|case| {
            case.as_object().unwrap().get("id").unwrap().as_str()
                == Some("ruling-route-settles-level-1")
        })
        .unwrap();
    let path = std::env::temp_dir().join(format!("ruling-replay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    for entry in case
        .as_object()
        .unwrap()
        .get("initial")
        .unwrap()
        .as_array()
        .unwrap()
    {
        let entry = entry.as_object().unwrap();
        let name =
            String::from_utf8(decode(entry.get("path_b64").unwrap().as_str().unwrap())).unwrap();
        let file = path.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            file,
            decode(entry.get("bytes_b64").unwrap().as_str().unwrap()),
        )
        .unwrap();
    }
    Root(path)
}

/// A version 3 policy that keeps every decision type with the owner except credit, which takes `recovery`.
fn policy(recovery: &str, always_ask: &str, percent: u64) -> String {
    format!(
        r#"{{"version": 3, "status": "proposed", "receipt": null, "written": "before-question",
            "always_ask": {always_ask},
            "entry": {{"decisions": 15, "pull_requests": 4, "agreement_percent": {percent}}},
            "decision_types": {{"pre-existing-admission": "owner", "pre-existing-raise": "owner",
                "pre-existing-grouping": "owner", "candidate": "owner", "recovery": {recovery},
                "grouping": "owner", "band": "owner", "control": "owner", "reconciliation": "owner"}}}}"#
    )
}

const ALWAYS_ASK: &str =
    r#"["cannot-tell", "gap", "conflict", "relied-on", "problem", "reviews-saved-ruling"]"#;
const AGREED: &str = r#"{"blind_answers": 2, "recommender_confidence": "any"}"#;

/// The replay of `text` as a policy over the root's records, or the refusal.
fn replay_of(root: &Path, text: &str) -> Result<replay::Replay, String> {
    std::fs::write(root.join(POLICY), text).unwrap();
    let repo = Repo::new(root.as_os_str().as_encoded_bytes());
    let source = PyPath::new(root.join(POLICY).as_os_str().as_encoded_bytes());
    let policy = replay::policy(&repo, &source).map_err(|raised| raised.traceback())?;
    let pairs = summary::records(&repo).unwrap();
    Ok(replay::replay(&repo, &pairs, policy, POLICY).unwrap())
}

/// The replay of `text` as a policy over the root's records, as `--json` prints it, or the refusal.
fn replayed(root: &Path, text: &str) -> Result<Value, String> {
    replay_of(root, text).map(|replay| replay.to_value())
}

fn row(replayed: &Value, kind: &str) -> String {
    let types = replayed.as_object().unwrap().get("decision_types").unwrap();
    pyjson::dumps(
        types.as_object().unwrap().get(kind).unwrap(),
        &Dumps::default(),
    )
}

fn credit(replayed: &Value) -> String {
    row(replayed, "recovery")
}

fn rulings(root: &Path, n: u32) -> (PathBuf, PathBuf) {
    let directory = root.join("docs/research/earned-2026-01-01/rulings");
    (
        directory.join(format!("case-{n}.before.json")),
        directory.join(format!("case-{n}.after.json")),
    )
}

/// Rewrite one pair, with the after-record pinning the before-record as edited.
fn rewrite(root: &Path, n: u32, before: impl Fn(&str) -> String, after: impl Fn(&str) -> String) {
    let (before_path, after_path) = rulings(root, n);
    let old = std::fs::read(&before_path).unwrap();
    let edited = before(std::str::from_utf8(&old).unwrap());
    let pinned = std::fs::read_to_string(&after_path)
        .unwrap()
        .replace(&hex_digest(&old), &hex_digest(edited.as_bytes()));
    std::fs::write(&before_path, edited).unwrap();
    std::fs::write(&after_path, after(&pinned)).unwrap();
}

fn keep(text: &str) -> String {
    text.to_string()
}

const GAP_FREE: &str = r#"["cannot-tell", "relied-on", "problem", "reviews-saved-ruling"]"#;
const FACTS: &str = r#", "facts": {"says_what": "yes", "identifies_cause": "yes"}"#;
const SETTLED: &str = r#""confidence": "high", "short_of_high": [], "would_settle": true"#;
const MISS: &str =
    r#""miss": {"cause": "slip", "note": "The agreed answer was not the decision."}"#;

/// The recommender's answer only, with the decision type and outcome of a band or reconciliation record.
fn without_blind(text: &str, kind: &str, outcome: &str, keep_assessors: usize) -> String {
    let cut = match keep_assessors {
        0 => text.find(r#", {"by": "assessor-1""#),
        _ => text.find(r#", {"by": "assessor-2""#),
    }
    .unwrap();
    format!("{}]}}", &text[..cut])
        .replace(
            r#""decision_type": "recovery""#,
            &format!(r#""decision_type": "{kind}""#),
        )
        .replace(
            r#""outcome": "recovers""#,
            &format!(r#""outcome": "{outcome}""#),
        )
        .replace(FACTS, "")
}

fn without_facts(text: &str, outcome: &str, miss: bool) -> String {
    let text = text.replace(FACTS, "").replace(
        r#""outcome": "recovers""#,
        &format!(r#""outcome": "{outcome}""#),
    );
    match miss {
        true => text.replace(r#""miss": null"#, MISS),
        false => text,
    }
}

fn medium(text: &str) -> String {
    text.replace(
        SETTLED,
        r#""confidence": "medium", "short_of_high": ["no-precedent"], "would_settle": false"#,
    )
}

fn low(text: &str) -> String {
    text.replace(
        SETTLED,
        r#""confidence": "low", "short_of_high": ["no-precedent", "flip-fact-open"], "would_settle": false"#,
    )
}

/// Apply `change` to the recommender's answer only.
fn recommender(text: &str, change: impl Fn(&str) -> String) -> String {
    let cut = text.find(r#"{"by": "assessor-1""#).unwrap();
    format!("{}{}", change(&text[..cut]), &text[cut..])
}

#[test]
fn agreed_answers_the_owner_kept_pass_the_gate_and_meet_the_entry_bar() {
    let root = root("kept");
    let replayed = replayed(&root.0, &policy(AGREED, ALWAYS_ASK, 90)).unwrap();
    assert_eq!(
        credit(&replayed),
        concat!(
            r#"{"gate": "the recommender and 2 blind answers agree", "decisions": 15, "never_needed": 0, "#,
            r#""settled_by_agents_unread": 0, "parties_agreed": 15, "held": [], "passed": 15, "stands": 15, "#,
            r#""pull_requests": ["t-1", "t-2", "t-3", "t-4"], "entry_bar_met": true, "#,
            r#""outcomes": [{"outcome": "recovers", "passed": 15, "stands": 15}], "differences": []}"#
        )
    );
}

#[test]
fn a_decision_the_owner_changed_is_listed_and_can_miss_the_entry_bar() {
    let root = root("changed");
    let after = std::fs::read_to_string(root.0.join(AFTER)).unwrap();
    let changed = after
        .replace(
            r#""outcome": "recovers""#,
            r#""outcome": "does-not-recover""#,
        )
        .replace(
            r#""miss": null"#,
            r#""miss": {"cause": "slip", "note": "The agreed answer was not the decision."}"#,
        )
        .replace(
            r#""facts": {"says_what": "yes", "identifies_cause": "yes"}"#,
            r#""facts": {"says_what": "no", "identifies_cause": "no"}"#,
        );
    assert_ne!(after, changed);
    std::fs::write(root.0.join(AFTER), changed).unwrap();

    let credit = credit(&replayed(&root.0, &policy(AGREED, ALWAYS_ASK, 95)).unwrap());
    assert!(
        credit.contains(r#""passed": 15, "stands": 14, "#)
            && credit.contains(r#""entry_bar_met": false"#),
        "{credit}"
    );
    assert!(
        credit.contains(concat!(
            r#""differences": [{"path": "docs/research/earned-2026-01-01/rulings/case-3.before.json", "#,
            r#""agreed": "recovers (says what goes wrong: yes, identifies the cause as a fault: yes)", "#,
            r#""decided": ["does-not-recover (says what goes wrong: no, identifies the cause as a fault: no)"]}]"#
        )),
        "{credit}"
    );
}

#[test]
fn an_owner_decision_type_passes_nothing() {
    let root = root("owner");
    let replayed = replayed(&root.0, &policy(r#""owner""#, ALWAYS_ASK, 90)).unwrap();
    assert_eq!(credit(&replayed), r#"{"gate": "owner", "decisions": 15}"#);
}

#[test]
fn a_policy_the_replay_would_not_apply_as_written_is_refused() {
    let root = root("refused");
    let refusal = |text: &str| replayed(&root.0, text).unwrap_err();
    assert_eq!(
        refusal(&policy(AGREED, ALWAYS_ASK, 90).replace(r#""version": 3"#, r#""version": 2"#)),
        "ValueError: unsupported replay policy: the replay reads version 3"
    );
    assert_eq!(
        refusal(&policy(
            r#"{"blind_answers": 1, "recommender_confidence": "any"}"#,
            ALWAYS_ASK,
            90
        )),
        "ValueError: unsupported replay policy: `recovery` must name the 2 blind answers its records hold"
    );
    assert_eq!(
        refusal(&policy(
            r#"{"blind_answers": 2, "recommender_confidence": "any", "outcomes": ["recovers"]}"#,
            ALWAYS_ASK,
            90
        )),
        "ValueError: unsupported replay policy: `recovery` has a gate field the replay does not apply"
    );
    assert_eq!(
        refusal(&policy(AGREED, r#"["cannot-tell"]"#, 90)),
        "ValueError: unsupported replay policy: `always_ask` must be policy v2's list in its order, with or without `gap` and `conflict`"
    );
    assert_eq!(
        refusal(&policy(AGREED, ALWAYS_ASK, 90).replace(r#""proposed""#, r#""draft""#)),
        "ValueError: unsupported replay policy: `status` must be \"proposed\" or \"adopted\""
    );
    assert!(
        replayed(
            &root.0,
            &policy(
                AGREED,
                r#"["cannot-tell", "relied-on", "problem", "reviews-saved-ruling"]"#,
                90
            )
        )
        .is_ok()
    );
}

/// A stated rule gap in any party's answer holds an otherwise agreed decision only while `always_ask` keeps `gap`
/// and `conflict`.
#[test]
fn a_stated_gap_holds_an_agreed_answer_only_when_the_policy_keeps_gap_and_conflict() {
    let root = root("gap");
    rewrite(
        &root.0,
        1,
        |text| {
            let cut = text.find(r#"{"by": "assessor-2""#).unwrap();
            format!(
                "{}{}",
                &text[..cut],
                text[cut..].replace(
                    &format!(r#""rule_gap": null, {SETTLED}"#),
                    r#""rule_gap": "The rule does not say.", "confidence": "medium", "short_of_high": ["gap"], "would_settle": false"#
                )
            )
        },
        keep,
    );

    let kept = credit(&replayed(&root.0, &policy(AGREED, ALWAYS_ASK, 90)).unwrap());
    assert!(
        kept.contains(r#""parties_agreed": 15, "held": [{"reason": "gap or conflict in the rule", "decisions": 1}], "passed": 14,"#),
        "{kept}"
    );

    let through = credit(&replayed(&root.0, &policy(AGREED, GAP_FREE, 90)).unwrap());
    assert!(
        through.contains(r#""parties_agreed": 15, "held": [], "passed": 15,"#),
        "{through}"
    );
}

/// A recommender below medium confidence does not make an agreed answer under `medium-or-high`.
#[test]
fn a_low_confidence_recommender_does_not_count_as_agreed_under_medium_or_high() {
    let root = root("confidence");
    rewrite(&root.0, 1, |text| recommender(text, low), keep);
    let gate = r#"{"blind_answers": 2, "recommender_confidence": "medium-or-high"}"#;

    let strict = credit(&replayed(&root.0, &policy(gate, ALWAYS_ASK, 90)).unwrap());
    assert!(strict.contains(r#""parties_agreed": 14,"#), "{strict}");

    let any = credit(&replayed(&root.0, &policy(AGREED, ALWAYS_ASK, 90)).unwrap());
    assert!(any.contains(r#""parties_agreed": 15,"#), "{any}");
}

/// After admission, a label the owner found not applicable was never needed and is counted on neither side.
#[test]
fn a_band_gate_asked_after_admission_counts_a_not_applicable_label_as_never_needed() {
    let root = root("band");
    rewrite(
        &root.0,
        1,
        |text| without_blind(text, "band", "serious", 1),
        |text| without_facts(text, "not-applicable", true),
    );
    rewrite(
        &root.0,
        2,
        |text| without_blind(text, "band", "serious", 1),
        |text| without_facts(text, "serious", false),
    );
    let policy = policy(AGREED, ALWAYS_ASK, 90).replace(
        r#""band": "owner""#,
        r#""band": {"blind_answers": 1, "recommender_confidence": "any", "asked": "after-admission"}"#,
    );

    let band = row(&replayed(&root.0, &policy).unwrap(), "band");
    assert_eq!(
        band,
        concat!(
            r#"{"gate": "the recommender and 1 blind answer agree, asked after admission", "decisions": 2, "#,
            r#""never_needed": 1, "settled_by_agents_unread": 0, "parties_agreed": 1, "held": [], "passed": 1, "#,
            r#""stands": 1, "pull_requests": ["t-2"], "entry_bar_met": false, "#,
            r#""outcomes": [{"outcome": "serious", "passed": 1, "stands": 1}], "differences": []}"#
        )
    );
}

/// A reconciliation record holds the recommender's answer alone, so its gate names no blind answer.
#[test]
fn a_reconciliation_gate_with_no_blind_answers_passes_a_medium_or_high_call_only() {
    let root = root("reconciliation");
    for (n, confidence) in [(1, medium as fn(&str) -> String), (2, keep), (3, low)] {
        rewrite(
            &root.0,
            n,
            |text| confidence(&without_blind(text, "reconciliation", "first-error", 0)),
            |text| without_facts(text, "first-error", false),
        );
    }
    let policy = policy(AGREED, ALWAYS_ASK, 90).replace(
        r#""reconciliation": "owner""#,
        r#""reconciliation": {"blind_answers": 0, "recommender_confidence": "medium-or-high"}"#,
    );

    let reconciliation = row(&replayed(&root.0, &policy).unwrap(), "reconciliation");
    assert!(
        reconciliation.contains(r#""gate": "the recommender's answer, recommender at medium or high confidence", "decisions": 3,"#)
            && reconciliation.contains(r#""parties_agreed": 2, "held": [], "passed": 2, "stands": 2,"#),
        "{reconciliation}"
    );
}

#[test]
fn the_shipped_policy_parses() {
    let root = repository();
    let repo = Repo::new(root.as_os_str().as_encoded_bytes());
    let source = PyPath::new(root.join(POLICY).as_os_str().as_encoded_bytes());
    assert!(replay::policy(&repo, &source).is_ok());
}

#[test]
fn the_rendered_replay_has_each_type_row_and_the_closing_sentence() {
    let root = root("render");
    let text = replay_of(&root.0, &policy(AGREED, ALWAYS_ASK, 90))
        .unwrap()
        .render();
    assert!(
        text.contains("| recovery | the recommender and 2 blind answers agree | 15 | 0 | 15 | 15 | 15 | 4 | met |"),
        "{text}"
    );
    assert!(
        text.ends_with("The replay settles nothing and grants no authority."),
        "{text}"
    );
}

const POLICY_V4: &str = "bench/grading/delegation.v4.json";
const ASK_V4: &str = r#"["cannot-tell", "relied-on", "reviews-saved-ruling"]"#;
const PANEL: &str =
    r#"{"blind_answers": 2, "recommender_confidence": "any", "panel": {"excludes": []}}"#;

/// A version 4 policy that keeps every decision type with the owner except credit and candidates, which take
/// `recovery` and `candidate`.
fn policy_v4(recovery: &str, candidate: &str, always_ask: &str) -> String {
    format!(
        r#"{{"version": 4, "status": "draft", "receipt": null, "adoption_scope": null, "written": "before-question",
            "always_ask": {always_ask},
            "entry": {{"sampled": {{"decisions": 15, "pull_requests": 4, "agreement_percent": 90}},
                "in_full": {{"decisions": 10, "pull_requests": 3, "agreement_percent": 80}}}},
            "digest": {{"in_full": ["panel", "new-problem"], "unanimous_sample": "1-in-5"}},
            "circuit_breaker": {{"vetoes_per_digest": 2}},
            "decision_types": {{"pre-existing-admission": "owner", "pre-existing-raise": "owner",
                "pre-existing-grouping": "owner", "candidate": {candidate}, "recovery": {recovery},
                "grouping": "owner", "band": "owner", "control": "owner", "reconciliation": "owner"}}}}"#
    )
}

fn replay_v4(root: &Path, text: &str) -> Result<replay::v4::Replay, String> {
    std::fs::write(root.join(POLICY_V4), text).unwrap();
    let repo = Repo::new(root.as_os_str().as_encoded_bytes());
    let source = PyPath::new(root.join(POLICY_V4).as_os_str().as_encoded_bytes());
    let policy =
        bench_tools::delegation::v4::policy(&repo, &source).map_err(|raised| raised.traceback())?;
    let pairs = summary::records(&repo).unwrap();
    Ok(replay::v4::replay(&repo, &pairs, policy, POLICY_V4).unwrap())
}

fn replayed_v4(root: &Path, text: &str) -> Result<Value, String> {
    replay_v4(root, text).map(|replay| replay.to_value())
}

fn member(value: &Value, key: &str) -> String {
    pyjson::dumps(
        value.as_object().unwrap().get(key).unwrap(),
        &Dumps::default(),
    )
}

/// Apply `change` to the second blind assessor's answer only.
fn second_assessor(text: &str, change: impl Fn(&str) -> String) -> String {
    let cut = text.find(r#"{"by": "assessor-2""#).unwrap();
    format!("{}{}", &text[..cut], change(&text[cut..]))
}

fn does_not_recover(text: &str) -> String {
    text.replace(
        r#""outcome": "recovers""#,
        r#""outcome": "does-not-recover""#,
    )
    .replace(
        r#""facts": {"says_what": "yes", "identifies_cause": "yes"}"#,
        r#""facts": {"says_what": "no", "identifies_cause": "no"}"#,
    )
}

fn new_problem(text: &str) -> String {
    text.replace(
        r#""decision_type": "recovery""#,
        r#""decision_type": "candidate""#,
    )
    .replace(r#""outcome": "recovers""#, r#""outcome": "problem""#)
    .replace(FACTS, "")
    .replace(
        r#""dossier": null"#,
        r#""dossier": "docs/research/earned-2026-01-01""#,
    )
}

#[test]
fn v4_unanimous_answers_settle_in_the_sampled_tier_and_meet_its_bar() {
    let root = root("v4-unanimous");
    let replayed = replayed_v4(&root.0, &policy_v4(PANEL, r#""owner""#, ASK_V4)).unwrap();
    let credit = row(&replayed, "recovery");
    assert!(
        credit.contains(concat!(
            r#""unanimous": {"passed": 15, "stands": 15, "pull_requests": ["t-1", "t-2", "t-3", "t-4"], "#,
            r#""entry_bar_met": true"#
        )) && credit.contains(r#""panel": {"passed": 0,"#),
        "{credit}"
    );
    assert_eq!(
        member(&replayed, "rounds"),
        concat!(
            r#"[{"round": "earned", "unanimous": 15, "unanimous_sampled": 3, "panel": 0, "#,
            r#""new_problems": 0, "owner": 0, "vetoes": {}, "circuit_breaker": []}]"#
        )
    );
}

/// When one blind answer dissents, the panel majority settles the decision unless the type has no panel or the
/// panel cannot settle that outcome.
#[test]
fn v4_a_panel_majority_settles_a_dissent_only_where_the_policy_gives_one() {
    let root = root("v4-panel");
    rewrite(
        &root.0,
        1,
        |text| second_assessor(text, does_not_recover),
        keep,
    );

    let panel = row(
        &replayed_v4(&root.0, &policy_v4(PANEL, r#""owner""#, ASK_V4)).unwrap(),
        "recovery",
    );
    assert!(
        panel.contains(r#""unanimous": {"passed": 14,"#)
            && panel.contains(r#""panel": {"passed": 1, "stands": 1, "pull_requests": ["t-1"], "entry_bar_met": false"#),
        "{panel}"
    );

    let excluded = PANEL.replace(r#""excludes": []"#, r#""excludes": ["recovers"]"#);
    let held = row(
        &replayed_v4(&root.0, &policy_v4(&excluded, r#""owner""#, ASK_V4)).unwrap(),
        "recovery",
    );
    assert!(
        held.contains(r#""panel": {"passed": 0,"#)
            && held.contains(r#""agreed_and_held": 1, "owner": [{"reason": "an outcome a panel cannot settle", "decisions": 1}]"#),
        "{held}"
    );

    let none = row(
        &replayed_v4(&root.0, &policy_v4(AGREED, r#""owner""#, ASK_V4)).unwrap(),
        "recovery",
    );
    assert!(
        none.contains(r#""agreed_and_held": 0, "owner": [{"reason": "no answer the gate accepts", "decisions": 1}]"#),
        "{none}"
    );
}

/// A new problem meets the bar of a tier read in full, apart from the type's other outcomes, and goes to the owner
/// while `always_ask` keeps `problem`.
#[test]
fn v4_new_problems_are_counted_apart_and_held_while_always_ask_keeps_problem() {
    let root = root("v4-problem");
    let groups: Vec<String> = (1..=15)
        .map(|n| {
            let before = json(&std::fs::read_to_string(rulings(&root.0, n).0).unwrap());
            let group = member(&before, "group");
            format!(
                r#"{{"kind": "candidate", "group": {group}, "recommendation": "outside-scope"}}"#
            )
        })
        .collect();
    std::fs::write(
        root.0.join("docs/research/earned-2026-01-01/summary.json"),
        format!("[{}]", groups.join(", ")),
    )
    .unwrap();
    for n in 1..=15 {
        rewrite(&root.0, n, new_problem, new_problem);
    }

    let opened = row(
        &replayed_v4(&root.0, &policy_v4(r#""owner""#, PANEL, ASK_V4)).unwrap(),
        "candidate",
    );
    assert!(
        opened.contains(r#""unanimous": {"passed": 0,"#)
            && opened.contains(r#""new_problems": {"passed": 15, "stands": 15, "pull_requests": ["t-1", "t-2", "t-3", "t-4"], "entry_bar_met": true"#),
        "{opened}"
    );

    let kept = row(
        &replayed_v4(
            &root.0,
            &policy_v4(
                r#""owner""#,
                PANEL,
                r#"["cannot-tell", "relied-on", "problem", "reviews-saved-ruling"]"#,
            ),
        )
        .unwrap(),
        "candidate",
    );
    assert!(
        kept.contains(r#""new_problems": {"passed": 0,"#)
            && kept.contains(
                r#""owner": [{"reason": "an outcome reserved to the owner", "decisions": 15}]"#
            ),
        "{kept}"
    );
}

/// Each settlement the owner decided otherwise is a veto in its round's digest, and the breaker trips at the
/// policy's count.
#[test]
fn v4_two_vetoes_of_one_type_in_a_round_trip_the_circuit_breaker() {
    let root = root("v4-breaker");
    for n in [2, 3] {
        rewrite(&root.0, n, keep, |text| {
            does_not_recover(text).replace(r#""miss": null"#, MISS)
        });
    }
    let replay = replay_v4(&root.0, &policy_v4(PANEL, r#""owner""#, ASK_V4)).unwrap();
    let replayed = replay.to_value();
    assert!(
        member(&replayed, "rounds")
            .contains(r#""vetoes": {"recovery": 2}, "circuit_breaker": ["recovery"]"#),
        "{}",
        member(&replayed, "rounds")
    );
    assert!(
        row(&replayed, "recovery").contains(r#""unanimous": {"passed": 15, "stands": 13,"#),
        "{}",
        row(&replayed, "recovery")
    );
    let text = replay.render();
    assert!(
        text.contains("| earned | 15 | 3 | 0 | 0 | 0 | recovery 2 | recovery |"),
        "{text}"
    );
}

#[test]
fn v4_a_policy_the_replay_would_not_apply_as_written_is_refused() {
    let root = root("v4-refused");
    let refusal = |text: &str| replayed_v4(&root.0, text).unwrap_err();
    let policy = policy_v4(PANEL, r#""owner""#, ASK_V4);
    assert_eq!(
        refusal(&policy.replace(r#""version": 4"#, r#""version": 3"#)),
        "ValueError: unsupported replay policy: the version 4 replay reads version 4"
    );
    assert_eq!(
        refusal(&policy.replace(r#""status": "draft""#, r#""status": "draft", "levels": []"#)),
        "ValueError: unsupported replay policy: `levels` is a term the replay does not know"
    );
    assert_eq!(
        refusal(&policy_v4(
            PANEL,
            r#""owner""#,
            r#"["cannot-tell", "relied-on"]"#
        )),
        "ValueError: unsupported replay policy: `always_ask` must keep cannot-tell, relied-on and reviews-saved-ruling"
    );
    assert_eq!(
        refusal(&policy.replace(
            r#""band": "owner""#,
            r#""band": {"blind_answers": 1, "recommender_confidence": "any", "panel": {"excludes": []}}"#
        )),
        "ValueError: unsupported replay policy: `band` has a panel, and its records hold 1 blind answers, not 2"
    );
    assert_eq!(
        refusal(&policy.replace(r#""1-in-5""#, r#""every""#)),
        "ValueError: unsupported replay policy: `digest.unanimous_sample` must read 1-in-N"
    );
    assert_eq!(
        refusal(&policy_v4(
            &PANEL.replace(r#""excludes": []"#, r#""excludes": ["recover"]"#),
            r#""owner""#,
            ASK_V4
        )),
        "ValueError: unsupported replay policy: `recovery` panel excludes `recover`, which is not one of its outcomes"
    );
    assert_eq!(
        refusal(&policy.replace(
            r#""in_full": ["panel", "new-problem"]"#,
            r#""in_full": ["panel"]"#
        )),
        "ValueError: unsupported replay policy: `digest.in_full` must list panel and new-problem"
    );
    assert_eq!(
        refusal(&policy.replace(
            r#""agreement_percent": 90}"#,
            r#""agreement_percent": 90, "recommender_confidence": "high"}"#
        )),
        "ValueError: unsupported replay policy: `entry.sampled` must hold exactly decisions, pull_requests, agreement_percent"
    );
    assert_eq!(
        refusal(&policy.replace(
            r#""vetoes_per_digest": 2}"#,
            r#""vetoes_per_digest": 2, "standing_percent": 85}"#
        )),
        "ValueError: unsupported replay policy: `circuit_breaker` must hold exactly vetoes_per_digest"
    );
}

#[test]
fn adopted_v4_requires_unanimity_for_pre_existing_admission() {
    let root = repository();
    let repo = Repo::new(root.as_os_str().as_encoded_bytes());
    let source = PyPath::new(root.join(POLICY_V4).as_os_str().as_encoded_bytes());
    let policy = bench_tools::delegation::v4::policy(&repo, &source).unwrap();
    let gate = policy
        .gates
        .iter()
        .find(|(name, _)| *name == "pre-existing-admission")
        .unwrap()
        .1
        .as_ref()
        .unwrap();
    assert!(gate.panel.is_none());
}

fn could_not_tell(text: &str) -> String {
    text.replace(r#""outcome": "recovers""#, r#""outcome": "cannot-tell""#)
        .replace(
            FACTS,
            r#", "facts": {"says_what": "cannot-tell", "identifies_cause": "cannot-tell"}"#,
        )
}

/// Two blind answers that agree against the recommender are a majority, and the digest names the miss by tier.
#[test]
fn v4_two_blind_answers_outvote_the_recommender_and_a_panel_miss_is_a_veto() {
    let root = root("v4-outvoted");
    rewrite(
        &root.0,
        1,
        |text| recommender(text, does_not_recover),
        |text| text.replace(r#""miss": null"#, MISS),
    );
    rewrite(
        &root.0,
        2,
        |text| second_assessor(text, does_not_recover),
        |text| does_not_recover(text).replace(r#""miss": null"#, MISS),
    );
    let replayed = replayed_v4(&root.0, &policy_v4(PANEL, r#""owner""#, ASK_V4)).unwrap();
    assert!(
        row(&replayed, "recovery").contains(r#""panel": {"passed": 2, "stands": 1,"#),
        "{}",
        row(&replayed, "recovery")
    );
    let differences = member(&replayed, "differences");
    assert!(
        differences.contains(r#""path": "docs/research/earned-2026-01-01/rulings/case-2.before.json", "round": "earned", "tier": "panel", "agreed": "recovers"#),
        "{differences}"
    );
}

/// A dissenting party's cannot-tell does not hold a majority; a cannot-tell that two parties give does.
#[test]
fn v4_only_a_settling_partys_cannot_tell_holds_a_majority() {
    let root = root("v4-cannot-tell");
    rewrite(
        &root.0,
        1,
        |text| second_assessor(text, could_not_tell),
        keep,
    );
    rewrite(
        &root.0,
        2,
        |text| {
            let cut = text.find(r#"{"by": "assessor-1""#).unwrap();
            format!("{}{}", &text[..cut], could_not_tell(&text[cut..]))
        },
        keep,
    );
    let credit = row(
        &replayed_v4(&root.0, &policy_v4(PANEL, r#""owner""#, ASK_V4)).unwrap(),
        "recovery",
    );
    assert!(
        credit.contains(r#""panel": {"passed": 1, "stands": 1,"#)
            && credit.contains(concat!(
                r#""agreed_and_held": 1, "owner": [{"reason": "an outcome reserved to the owner", "decisions": 1}, "#,
                r#"{"reason": "could not tell a credit fact", "decisions": 1}]"#
            )),
        "{credit}"
    );
}

#[test]
fn v4_the_command_reads_a_version_4_policy() {
    let root = root("v4-command");
    std::fs::write(
        root.0.join(POLICY_V4),
        policy_v4(PANEL, r#""owner""#, ASK_V4),
    )
    .unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_bench-tools"))
        .args(["ruling", "replay", "--policy", POLICY_V4, "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        text.starts_with(&format!(
            "Policy: {POLICY_V4}, draft\nEntry bar of a sampled tier"
        )) && text.contains("| earned | 15 | 3 | 0 | 0 | 0 |  |  |"),
        "{text}"
    );
}
