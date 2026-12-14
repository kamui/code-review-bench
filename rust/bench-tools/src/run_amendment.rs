//! Run amendments: owner-approved deviations that move a frozen run to a newer `bench-tools` build or raise its
//! spend cap. `runtimes.frozen.json` and `manifest.json` stay as frozen; every check that asks which build may
//! operate a run, which builds produced its attempts, or what its spend cap is reads them through [`read`].
//!
//! An amendment is the run's `deviations/run-amendment.v<N>.json`, numbered from 1 without a gap:
//!
//! ```json
//! {
//!   "version": 1,
//!   "kind": "run amendment: runtime and caps",
//!   "at": "2026-12-12T15:00:00Z",
//!   "run": "<the manifest's run_id, else the run directory's name>",
//!   "runtime": {"bench-tools": {
//!     "from": {"sha256": "...", "receipt_sha256": "..."},
//!     "to": {"sha256": "...", "receipt_sha256": "..."},
//!     "commit": "<the 40-hex commit the new build was built from>"
//!   }},
//!   "caps": {"spend_usd": {"from": 800, "to": 1200}},
//!   "authorization": {"by": "owner", "decided_on": "2026-12-12", "quote": "<the owner's words>"},
//!   "reason": "<optional>"
//! }
//! ```
//!
//! `runtime` and `caps` are each optional; an amendment holds at least one. Each `from` is the value in force before
//! it: the frozen pin or manifest cap for v1, else the last earlier amendment that changed it. Only `spend_usd` may
//! change, and only upward. The queue compares the checkout's `rust` and the new build's crate tree with `commit`
//! instead of the freeze commit; every other runner file stays at the freeze commit.

use crate::grade::runtime::NAME;
use crate::pyjson::{self, Duplicates, Object, Value};
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub const KIND: &str = "run amendment: runtime and caps";
pub const FROZEN: &str = "runtimes.frozen.json";
const PREFIX: &str = "run-amendment.v";
const KEYS: [&str; 8] = [
    "version",
    "kind",
    "at",
    "run",
    "runtime",
    "caps",
    "authorization",
    "reason",
];

/// A run's pins and caps after its amendments.
#[derive(Debug)]
pub struct Amended {
    /// `runtimes.frozen.json` with the last amended `bench-tools` pin in place of the frozen one; `Null` without the
    /// file.
    pub runtimes: Value,
    /// The run-relative file the `bench-tools` pin in force comes from.
    pub pinned_by: String,
    /// The SHA-256 of every `bench-tools` build approved for the run: the frozen pin's, then each amendment's.
    pub builds: Vec<String>,
    /// The commit the `bench-tools` build in force was built from, once an amendment moved it.
    pub commit: Option<String>,
    /// The spend cap in force, once an amendment raised it.
    pub spend_usd: Option<f64>,
}

impl Amended {
    pub fn pin(&self) -> Option<&Value> {
        bench_tools(&self.runtimes)
    }

    pub fn sha256(&self) -> Option<&str> {
        sha256_of(self.pin())
    }
}

fn bench_tools(runtimes: &Value) -> Option<&Value> {
    runtimes.as_object()?.get(NAME)
}

fn sha256_of(pin: Option<&Value>) -> Option<&str> {
    pin?.as_object()?.get("sha256")?.as_str()
}

fn load(path: &Path, duplicates: Duplicates) -> Result<Value, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    pyjson::loads(&text, duplicates).map_err(|error| format!("{}: {error}", path.display()))
}

/// The run's pins and caps in force: its frozen files, then each amendment in order. With no amendment this is
/// `runtimes.frozen.json` as frozen.
pub fn read(run: &Path) -> Result<Amended, String> {
    let frozen = run.join(FROZEN);
    let runtimes = if frozen.is_file() {
        load(&frozen, Duplicates::KeepLast)?
    } else {
        Value::Null
    };
    let mut amended = Amended {
        builds: sha256_of(bench_tools(&runtimes))
            .map(str::to_string)
            .into_iter()
            .collect(),
        runtimes,
        pinned_by: FROZEN.to_string(),
        commit: None,
        spend_usd: None,
    };
    let names = amendments(run)?;
    if names.is_empty() {
        return Ok(amended);
    }
    let manifest = load(&run.join("manifest.json"), Duplicates::KeepLast)?;
    let id = match field(&manifest, "run_id").and_then(Value::as_str) {
        Some(id) => id.to_string(),
        None => run
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let mut cap = field(&manifest, "caps")
        .and_then(|caps| field(caps, "spend_usd"))
        .and_then(number);
    for (index, name) in names.iter().enumerate() {
        let path = run.join("deviations").join(name);
        let record = load(&path, Duplicates::Refuse)?;
        apply(&mut amended, &record, index + 1, &id, &mut cap)
            .map_err(|problem| format!("{}: {problem}", path.display()))?;
        if record
            .as_object()
            .is_some_and(|record| record.get("runtime").is_some())
        {
            amended.pinned_by = format!("deviations/{name}");
        }
    }
    Ok(amended)
}

/// The amendment file names in version order, refusing a misnamed one or a gap.
fn amendments(run: &Path) -> Result<Vec<String>, String> {
    let directory = run.join("deviations");
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    amendment_names(
        &directory,
        entries.map(|entry| entry.map(|e| e.file_name())),
    )
}

fn amendment_names(
    directory: &Path,
    entries: impl Iterator<Item = std::io::Result<OsString>>,
) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for entry in entries {
        let raw = entry.map_err(|error| format!("{}: {error}", directory.display()))?;
        if !raw.as_bytes().starts_with(b"run-amendment") || !raw.as_bytes().ends_with(b".json") {
            continue;
        }
        let name = raw.into_string().map_err(|raw| {
            format!(
                "{}: a run amendment is named {PREFIX}<N>.json, N from 1",
                directory.join(raw).display()
            )
        })?;
        let version = name
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_suffix(".json"))
            .filter(|digits| !digits.starts_with('0'))
            .and_then(|digits| digits.parse::<usize>().ok())
            .filter(|version| name == format!("{PREFIX}{version}.json"));
        let Some(version) = version else {
            return Err(format!(
                "{}: a run amendment is named {PREFIX}<N>.json, N from 1",
                directory.join(&name).display()
            ));
        };
        found.push((version, name));
    }
    found.sort();
    for (index, (version, _)) in found.iter().enumerate() {
        if *version != index + 1 {
            return Err(format!(
                "{}: {PREFIX}{version}.json has no {PREFIX}{}.json before it",
                directory.display(),
                index + 1
            ));
        }
    }
    Ok(found.into_iter().map(|(_, name)| name).collect())
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Int(digits) => digits.parse().ok(),
        Value::Float(number) => Some(*number),
        _ => None,
    }
    .filter(|number: &f64| number.is_finite())
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn exactly<'a>(value: &'a Value, keys: &[&str], what: &str) -> Result<&'a Object, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{what} is not an object"))?;
    let held: Vec<&str> = object.iter().map(|(key, _)| key.as_str()).collect();
    if held.len() != keys.len() || keys.iter().any(|key| !held.contains(key)) {
        return Err(format!(
            "{what} holds {}, not exactly {}",
            listed(&held),
            listed(keys)
        ));
    }
    Ok(object)
}

static NULL: Value = Value::Null;

fn member<'a>(object: &'a Object, key: &str) -> &'a Value {
    object.get(key).unwrap_or(&NULL)
}

fn listed(keys: &[&str]) -> String {
    if keys.is_empty() {
        "nothing".to_string()
    } else {
        keys.join(", ")
    }
}

fn apply(
    amended: &mut Amended,
    record: &Value,
    version: usize,
    run: &str,
    cap: &mut Option<f64>,
) -> Result<(), String> {
    let object = record.as_object().ok_or("is not a JSON object")?;
    if let Some((key, _)) = object.iter().find(|(key, _)| !KEYS.contains(&key.as_str())) {
        return Err(format!("{key} is not something a run amendment changes"));
    }
    let text = |key: &str| object.get(key).and_then(Value::as_str);
    if !matches!(object.get("version"), Some(Value::Int(digits)) if *digits == version.to_string())
    {
        return Err(format!("version is not {version}"));
    }
    if text("kind") != Some(KIND) {
        return Err(format!("kind is not {KIND:?}"));
    }
    if text("at").is_none_or(|at| at.trim().is_empty()) {
        return Err("at gives no time".to_string());
    }
    if text("run") != Some(run) {
        return Err(format!("run is not {run}"));
    }
    authorized(object.get("authorization"))?;
    let (runtime, caps) = (object.get("runtime"), object.get("caps"));
    if runtime.is_none() && caps.is_none() {
        return Err("changes neither runtime nor caps".to_string());
    }
    if let Some(runtime) = runtime {
        move_build(amended, runtime)?;
    }
    if let Some(caps) = caps {
        let raised = raise(caps, *cap)?;
        *cap = Some(raised);
        amended.spend_usd = Some(raised);
    }
    Ok(())
}

fn authorized(authorization: Option<&Value>) -> Result<(), String> {
    let authorization = authorization
        .and_then(Value::as_object)
        .ok_or("has no authorization")?;
    let text = |key: &str| {
        authorization
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
    };
    if text("by") != Some("owner") {
        return Err("authorization.by is not \"owner\"".to_string());
    }
    if text("decided_on").is_none() {
        return Err("authorization has no decided_on".to_string());
    }
    if text("quote").is_none() {
        return Err("authorization has no quote".to_string());
    }
    Ok(())
}

fn move_build(amended: &mut Amended, runtime: &Value) -> Result<(), String> {
    let runtime = exactly(runtime, &[NAME], "runtime")?;
    let entry = exactly(
        member(runtime, NAME),
        &["from", "to", "commit"],
        "runtime.bench-tools",
    )?;
    let current = amended
        .pin()
        .ok_or_else(|| format!("{} pins no {NAME} to move from", amended.pinned_by))?;
    if !member(entry, "from").py_eq(current) {
        return Err(format!(
            "runtime.bench-tools.from is not the pin in {}",
            amended.pinned_by
        ));
    }
    let to = exactly(
        member(entry, "to"),
        &["sha256", "receipt_sha256"],
        "runtime.bench-tools.to",
    )?;
    let digests = ["sha256", "receipt_sha256"].map(|key| member(to, key).as_str().unwrap_or(""));
    if !digests.iter().all(|digest| is_hex(digest, 64)) {
        return Err(
            "runtime.bench-tools.to holds a digest that is not 64 lowercase hex".to_string(),
        );
    }
    if member(entry, "to").py_eq(current) {
        return Err("runtime.bench-tools.to is the pin it moves from".to_string());
    }
    let commit = member(entry, "commit").as_str().unwrap_or("");
    if !is_hex(commit, 40) {
        return Err("runtime.bench-tools.commit is not a 40-hex commit".to_string());
    }
    if let Value::Object(runtimes) = &mut amended.runtimes {
        runtimes.insert(NAME.to_string(), member(entry, "to").clone());
    }
    amended.builds.push(digests[0].to_string());
    amended.commit = Some(commit.to_string());
    Ok(())
}

fn raise(caps: &Value, current: Option<f64>) -> Result<f64, String> {
    let caps = caps.as_object().ok_or("caps is not an object")?;
    if let Some((key, _)) = caps.iter().find(|(key, _)| key.as_str() != "spend_usd") {
        return Err(format!("caps.{key} cannot change; only caps.spend_usd can"));
    }
    let spend = caps.get("spend_usd").ok_or("caps changes nothing")?;
    let spend = exactly(spend, &["from", "to"], "caps.spend_usd")?;
    let (Some(from), Some(to)) = (number(member(spend, "from")), number(member(spend, "to")))
    else {
        return Err("caps.spend_usd.from and .to are not both numbers".to_string());
    };
    let current = current.ok_or("manifest.json has no numeric caps.spend_usd to raise")?;
    if from != current {
        return Err(format!(
            "caps.spend_usd.from {from} is not the cap in force, {current}"
        ));
    }
    if to <= from {
        return Err(format!(
            "caps.spend_usd.to {to} does not raise the cap from {from}"
        ));
    }
    Ok(to)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    pub(crate) const RUN: &str = "2026-12-12-run";

    pub(crate) fn digest(fill: char) -> String {
        fill.to_string().repeat(64)
    }

    pub(crate) fn pin(fill: char) -> String {
        format!(
            r#"{{"sha256": "{}", "receipt_sha256": "{}"}}"#,
            digest(fill),
            digest('f')
        )
    }

    /// A run frozen with `bench-tools` pinned at `0…` and a $100 spend cap.
    pub(crate) fn frozen(run: &Path) {
        std::fs::create_dir_all(run.join("deviations")).unwrap();
        std::fs::write(
            run.join("manifest.json"),
            format!(r#"{{"run_id": "{RUN}", "caps": {{"spend_usd": 100, "max_attempts": 4}}}}"#),
        )
        .unwrap();
        std::fs::write(
            run.join(FROZEN),
            format!(r#"{{"bench-tools": {}}}"#, pin('0')),
        )
        .unwrap();
    }

    /// Amendment `version` of `run` with the given `runtime` and `caps` sections, either of which may be empty.
    pub(crate) fn amendment(run: &str, version: usize, runtime: &str, caps: &str) -> String {
        let mut fields = vec![format!(
            r#""version": {version}, "kind": "{KIND}", "at": "2026-12-12T15:00:00Z", "run": "{run}""#
        )];
        fields.extend(
            [("runtime", runtime), ("caps", caps)]
                .into_iter()
                .filter(|(_, section)| !section.is_empty())
                .map(|(key, section)| format!(r#""{key}": {section}"#)),
        );
        fields.push(
            r#""authorization": {"by": "owner", "decided_on": "2026-12-12", "quote": "Deviation moves the build"}"#
                .to_string(),
        );
        format!("{{{}}}", fields.join(", "))
    }

    pub(crate) fn moved(from: char, to: char) -> String {
        moving(&pin(from), &digest(to))
    }

    /// A `runtime` section moving `bench-tools` from the pin `from` to the build whose SHA-256 is `to`.
    pub(crate) fn moving(from: &str, to: &str) -> String {
        format!(
            r#"{{"bench-tools": {{"from": {from}, "to": {{"sha256": "{to}", "receipt_sha256": "{}"}}, "commit": "{}"}}}}"#,
            digest('f'),
            "c".repeat(40)
        )
    }

    pub(crate) fn raised(from: u32, to: u32) -> String {
        format!(r#"{{"spend_usd": {{"from": {from}, "to": {to}}}}}"#)
    }

    pub(crate) fn file(run: &Path, version: usize, content: &str) {
        std::fs::create_dir_all(run.join("deviations")).unwrap();
        std::fs::write(
            run.join(format!("deviations/run-amendment.v{version}.json")),
            content,
        )
        .unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let base = crate::test_scratch("run-amendment").join(name);
        let _ = std::fs::remove_dir_all(&base);
        let run = base.join(RUN);
        frozen(&run);
        run
    }

    fn refusal(run: &Path, version: usize) -> String {
        let error = read(run).expect_err("a refusal");
        let path = run.join(format!("deviations/run-amendment.v{version}.json"));
        error
            .strip_prefix(&format!("{}: ", path.display()))
            .unwrap_or_else(|| panic!("{error} does not name {}", path.display()))
            .to_string()
    }

    #[test]
    fn without_an_amendment_the_frozen_pin_and_manifest_cap_stand() {
        let run = scratch("none");
        let amended = read(&run).unwrap();
        assert_eq!(amended.sha256(), Some(digest('0').as_str()));
        assert_eq!(amended.pinned_by, FROZEN);
        assert_eq!(amended.builds, [digest('0')]);
        assert_eq!(amended.commit, None);
        assert_eq!(amended.spend_usd, None);

        std::fs::remove_file(run.join(FROZEN)).unwrap();
        std::fs::remove_dir(run.join("deviations")).unwrap();
        let amended = read(&run).unwrap();
        assert!(matches!(amended.runtimes, Value::Null));
        assert_eq!(amended.builds, [] as [String; 0]);
    }

    #[test]
    fn an_owner_amendment_moves_the_build_and_raises_the_cap() {
        let run = scratch("v1");
        file(
            &run,
            1,
            &amendment(RUN, 1, &moved('0', '1'), &raised(100, 150)),
        );
        let amended = read(&run).unwrap();
        assert_eq!(amended.sha256(), Some(digest('1').as_str()));
        assert_eq!(amended.pinned_by, "deviations/run-amendment.v1.json");
        assert_eq!(amended.builds, [digest('0'), digest('1')]);
        assert_eq!(amended.commit.as_deref(), Some("c".repeat(40).as_str()));
        assert_eq!(amended.spend_usd, Some(150.0));
        assert!(
            std::fs::read_to_string(run.join(FROZEN))
                .unwrap()
                .contains(&digest('0'))
        );
    }

    #[test]
    fn amendments_chain_each_from_the_last_value_in_force() {
        let run = scratch("chain");
        file(
            &run,
            1,
            &amendment(RUN, 1, &moved('0', '1'), &raised(100, 150)),
        );
        file(&run, 2, &amendment(RUN, 2, &moved('1', '2'), ""));
        file(&run, 3, &amendment(RUN, 3, "", &raised(150, 200)));
        let amended = read(&run).unwrap();
        assert_eq!(amended.sha256(), Some(digest('2').as_str()));
        assert_eq!(amended.pinned_by, "deviations/run-amendment.v2.json");
        assert_eq!(amended.builds, [digest('0'), digest('1'), digest('2')]);
        assert_eq!(amended.spend_usd, Some(200.0));
    }

    #[test]
    fn a_from_that_is_not_the_value_in_force_is_refused() {
        let run = scratch("from");
        file(&run, 1, &amendment(RUN, 1, &moved('1', '2'), ""));
        assert_eq!(
            refusal(&run, 1),
            "runtime.bench-tools.from is not the pin in runtimes.frozen.json"
        );
        file(&run, 1, &amendment(RUN, 1, &moved('0', '1'), ""));
        file(&run, 2, &amendment(RUN, 2, &moved('0', '2'), ""));
        assert_eq!(
            refusal(&run, 2),
            "runtime.bench-tools.from is not the pin in deviations/run-amendment.v1.json"
        );
        file(&run, 2, &amendment(RUN, 2, "", &raised(120, 150)));
        assert_eq!(
            refusal(&run, 2),
            "caps.spend_usd.from 120 is not the cap in force, 100"
        );
    }

    #[test]
    fn a_cap_may_only_rise_and_only_spend_usd_may_change() {
        let run = scratch("caps");
        file(&run, 1, &amendment(RUN, 1, "", &raised(100, 80)));
        assert_eq!(
            refusal(&run, 1),
            "caps.spend_usd.to 80 does not raise the cap from 100"
        );
        file(&run, 1, &amendment(RUN, 1, "", &raised(100, 100)));
        assert_eq!(
            refusal(&run, 1),
            "caps.spend_usd.to 100 does not raise the cap from 100"
        );
        file(
            &run,
            1,
            &amendment(RUN, 1, "", r#"{"max_attempts": {"from": 4, "to": 8}}"#),
        );
        assert_eq!(
            refusal(&run, 1),
            "caps.max_attempts cannot change; only caps.spend_usd can"
        );
        file(&run, 1, &amendment(RUN, 1, "", ""));
        assert_eq!(refusal(&run, 1), "changes neither runtime nor caps");
    }

    #[test]
    fn only_the_owner_authorizes_an_amendment_in_their_own_words() {
        let run = scratch("authorization");
        let valid = amendment(RUN, 1, "", &raised(100, 150));
        let cases = [
            (
                r#""by": "owner""#,
                r#""by": "agent""#,
                "authorization.by is not \"owner\"",
            ),
            (
                r#""quote": "Deviation moves the build""#,
                r#""quote": " ""#,
                "authorization has no quote",
            ),
            (
                r#""decided_on": "2026-12-12", "#,
                "",
                "authorization has no decided_on",
            ),
        ];
        for (from, to, problem) in cases {
            file(&run, 1, &valid.replace(from, to));
            assert_eq!(refusal(&run, 1), problem);
        }
        let start = valid.find(r#", "authorization""#).unwrap();
        file(&run, 1, &format!("{}}}", &valid[..start]));
        assert_eq!(refusal(&run, 1), "has no authorization");
    }

    #[test]
    fn an_amendment_names_its_run_version_and_kind_and_nothing_else() {
        let run = scratch("shape");
        let valid = amendment(RUN, 1, "", &raised(100, 150));
        let cases = [
            (
                format!(r#""run": "{RUN}""#),
                r#""run": "other""#.to_string(),
                format!("run is not {RUN}"),
            ),
            (
                r#""version": 1"#.into(),
                r#""version": 2"#.into(),
                "version is not 1".into(),
            ),
            (
                r#""at": "#.into(),
                r#""freeze_commit": "abc", "at": "#.into(),
                "freeze_commit is not something a run amendment changes".into(),
            ),
        ];
        for (from, to, problem) in cases {
            file(&run, 1, &valid.replace(&from, &to));
            assert_eq!(refusal(&run, 1), problem);
        }
    }

    #[test]
    fn versions_run_from_one_without_a_gap() {
        let run = scratch("gap");
        file(&run, 2, &amendment(RUN, 2, "", &raised(100, 150)));
        let deviations = run.join("deviations");
        assert_eq!(
            read(&run).unwrap_err(),
            format!(
                "{}: run-amendment.v2.json has no run-amendment.v1.json before it",
                deviations.display()
            )
        );
        std::fs::remove_file(deviations.join("run-amendment.v2.json")).unwrap();
        std::fs::write(deviations.join("run-amendment.json"), "{}").unwrap();
        assert_eq!(
            read(&run).unwrap_err(),
            format!(
                "{}: a run amendment is named run-amendment.v<N>.json, N from 1",
                deviations.join("run-amendment.json").display()
            )
        );
    }

    #[test]
    fn a_misnamed_amendment_is_refused_not_skipped() {
        let run = scratch("names");
        let deviations = run.join("deviations");
        for name in ["run-amendment.v01.json", "run-amendment.v+1.json"] {
            let path = deviations.join(name);
            std::fs::write(&path, amendment(RUN, 1, "", &raised(100, 150))).unwrap();
            let refused = read(&run).unwrap_err();
            std::fs::remove_file(&path).unwrap();
            assert_eq!(
                refused,
                format!(
                    "{}: a run amendment is named run-amendment.v<N>.json, N from 1",
                    path.display()
                )
            );
        }
    }

    #[test]
    fn a_non_utf8_amendment_is_refused_not_skipped() {
        use std::os::unix::ffi::OsStringExt;
        let directory = Path::new("deviations");
        let name = OsString::from_vec(b"run-amendment.v1\xff.json".to_vec());
        let path = directory.join(&name);
        assert_eq!(
            amendment_names(directory, std::iter::once(Ok(name))).unwrap_err(),
            format!(
                "{}: a run amendment is named run-amendment.v<N>.json, N from 1",
                path.display()
            )
        );
    }

    #[test]
    fn duplicate_keys_are_refused() {
        let run = scratch("duplicates");
        let valid = amendment(RUN, 1, "", &raised(100, 150));
        file(
            &run,
            1,
            &valid.replacen(r#""version": 1"#, r#""version": 1, "version": 1"#, 1),
        );
        assert_eq!(refusal(&run, 1), "version is written more than once");
    }

    #[test]
    fn a_moved_build_names_a_new_pin_and_a_commit_and_nothing_else() {
        let run = scratch("build");
        let commit = "c".repeat(40);
        let cases = [
            (
                moving(&pin('0'), "ABC"),
                "runtime.bench-tools.to holds a digest that is not 64 lowercase hex",
            ),
            (
                moving(&pin('0'), &"A".repeat(64)),
                "runtime.bench-tools.to holds a digest that is not 64 lowercase hex",
            ),
            (
                moved('0', '1').replace(&commit, &"C".repeat(40)),
                "runtime.bench-tools.commit is not a 40-hex commit",
            ),
            (
                moved('0', '1').replace(&commit, "c"),
                "runtime.bench-tools.commit is not a 40-hex commit",
            ),
            (
                moved('0', '0'),
                "runtime.bench-tools.to is the pin it moves from",
            ),
            (
                format!(
                    r#"{{"bench-tools": {{"from": {}, "to": {{"sha256": "{}", "size": 10, "receipt_sha256": "{}"}},
                    "commit": "{commit}"}}}}"#,
                    pin('0'),
                    digest('1'),
                    digest('f')
                ),
                "runtime.bench-tools.to holds sha256, size, receipt_sha256, not exactly sha256, receipt_sha256",
            ),
            (
                moved('0', '1').replacen(
                    r#"{"bench-tools""#,
                    r#"{"other-tool": {}, "bench-tools""#,
                    1,
                ),
                "runtime holds other-tool, bench-tools, not exactly bench-tools",
            ),
        ];
        for (runtime, problem) in cases {
            file(&run, 1, &amendment(RUN, 1, &runtime, ""));
            assert_eq!(refusal(&run, 1), problem, "{runtime}");
        }
    }

    #[test]
    fn an_amendment_needs_a_frozen_pin_to_move_and_a_numeric_cap_to_raise() {
        let run = scratch("missing");
        std::fs::remove_file(run.join(FROZEN)).unwrap();
        file(&run, 1, &amendment(RUN, 1, &moved('0', '1'), ""));
        assert_eq!(
            refusal(&run, 1),
            "runtimes.frozen.json pins no bench-tools to move from"
        );
        for manifest in [
            format!(r#"{{"run_id": "{RUN}", "caps": {{}}}}"#),
            format!(r#"{{"run_id": "{RUN}", "caps": {{"spend_usd": "100"}}}}"#),
        ] {
            std::fs::write(run.join("manifest.json"), manifest).unwrap();
            file(&run, 1, &amendment(RUN, 1, "", &raised(100, 150)));
            assert_eq!(
                refusal(&run, 1),
                "manifest.json has no numeric caps.spend_usd to raise"
            );
        }
    }
}
