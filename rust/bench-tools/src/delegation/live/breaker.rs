use super::*;

fn check_owner_only(repo: &Repo, sheet_pin: &Value) -> Py<()> {
    let directory = repo.join(summary::parent(&item(sheet_pin, "path")?.py_str()));
    let os_error = |error: std::io::Error| Raised::Os(error.to_string());
    for entry in std::fs::read_dir(directory.to_path_buf()).map_err(os_error)? {
        let name = entry.map_err(os_error)?.file_name();
        if name.as_encoded_bytes().ends_with(b".after.json") {
            let after = repo.load(&directory.join(name.as_encoded_bytes()))?;
            if pyvalue::is(get(&after, "settled_by")?, "agents") {
                return Err(Raised::Value("missing v4 ratification".into()));
            }
        }
    }
    Ok(())
}

/// A reopening names the round whose vetoes paused the type. Match it to that pinned round
/// even when the reopening round itself had no rulings or the closed-round pins are unordered.
pub(super) fn inherited(repo: &Repo, opening: &Value) -> Py<BTreeSet<(String, String)>> {
    let mut closed = BTreeSet::new();
    let mut earlier_openings = Vec::new();
    let mut pauses = Vec::new();
    for pin in array(opening, "closed_rounds")? {
        let sheet = load(repo, pin)?;
        let round = item(&sheet, "round")?;
        if !matches!(get(&sheet, "closed")?, Value::Bool(true))
            || round.py_eq(item(opening, "round")?)
            || !closed.insert(round.py_str())
        {
            return Err(Raised::Value(
                "opening snapshot needs distinct earlier closed rounds".into(),
            ));
        }
        if get(&sheet, "replaced_by")?.truthy() {
            continue;
        }
        let ratification = get(&sheet, "ratification")?;
        let prior_opening = get(&sheet, "opening")?;
        if prior_opening.truthy() {
            let prior = load(repo, prior_opening)?;
            if !ratification.truthy()
                && let Some(policy) = get(&prior, "policy")?.as_object()
                && policy.get("path").and_then(Value::as_str) == Some(POLICY)
            {
                check_owner_only(repo, pin)?;
            }
            if get(&prior, "reopen")?.truthy() {
                earlier_openings.push(prior);
            }
        }
        if !ratification.truthy() {
            continue;
        }
        let receipt = load(repo, ratification)?;
        let policy = item(&receipt, "policy")?;
        if !item(&receipt, "round")?.py_eq(round)
            || !pyvalue::is(item(policy, "path")?, POLICY)
            || !pyvalue::is(item(policy, "sha256")?, POLICY_HASH)
            || !pinned(repo, policy)?
        {
            return Err(Raised::Value("invalid v4 ratification".into()));
        }
        let digest = load(repo, item(&receipt, "digest")?)?;
        let mut vetoes = receipts_by_path(repo, &digest, "vetoes")?;
        let sheet_path = item(pin, "path")?.py_str();
        let folder = summary::parent(summary::parent(&sheet_path));
        let mut counts = BTreeMap::new();
        for row in array(&digest, "entries")? {
            let name = item(row, "name")?.py_str();
            let Some(veto) = vetoes.remove(&format!("{folder}/vetoes/{name}.json")) else {
                continue;
            };
            if !valid_veto(&load(repo, veto)?, round, row)? {
                return Err(Raised::Value("invalid digest veto".into()));
            }
            let kind = item(row, "type")?;
            let count = counts.entry(kind.py_str()).or_insert(0);
            *count += 1;
            if *count == VETO_LIMIT {
                pauses.push((kind.clone(), round.clone(), pin));
            }
        }
        if !vetoes.is_empty() {
            return Err(Raised::Value("veto names no digest entry".into()));
        }
    }
    let mut active = BTreeSet::new();
    for (kind, round, pin) in pauses {
        if reopened(repo, opening, &kind, &round)? {
            continue;
        }
        let mut held = true;
        for prior in &earlier_openings {
            if array(prior, "closed_rounds")?.iter().any(|p| p.py_eq(pin))
                && reopened(repo, prior, &kind, &round)?
            {
                held = false;
                break;
            }
        }
        if held {
            active.insert((kind.py_str(), round.py_str()));
        }
    }
    Ok(active)
}
