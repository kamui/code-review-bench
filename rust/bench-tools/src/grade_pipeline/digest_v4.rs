use super::*;
use crate::delegation;
use crate::ruling::{Repo, record};
use crate::sha256::hex_digest;

fn py<T>(result: crate::pyvalue::Py<T>) -> R<T> {
    result.map_err(|e| e.describe())
}

fn saved_digest(path: &Path) -> R<Value> {
    if io(path.try_exists())? {
        Ok(s(digest(path)?))
    } else {
        Ok(Value::Null)
    }
}

impl Pipeline {
    pub(super) fn v4(&self) -> bool {
        optional(&self.auth, "opening").is_some()
    }
    pub(super) fn policy(&self) -> &Path {
        Path::new(if self.v4() { live::POLICY } else { POLICY })
    }
    pub(super) fn validate_round(&self) -> R<()> {
        let Some(reference) = optional(&self.auth, "opening") else {
            return Ok(());
        };
        let path = checked(Path::new("."), reference)?;
        if path != self.round()?.join("opening.json")
            && path != Path::new(".").join(self.round()?.join("opening.json"))
        {
            return Err("authorization must pin this round's opening".into());
        }
        let snapshot = read_json(&path)?;
        let branch = external("git", &["branch", "--show-current"])?;
        if branch.trim() != format!("grading/{}", text(&self.auth, "round")?) {
            return Err("v4 requires the round's grading/<round> staging branch".into());
        }
        if text(&snapshot, "round")? != text(&self.auth, "round")?
            || !field(&snapshot, "policy")?.py_eq(&pin(self.policy())?)
            || text(&snapshot, "seed")?.trim().is_empty()
        {
            return Err("v4 opening must pin the adopted policy, round and audit seed".into());
        }
        if !list(&snapshot, "rulings")?.is_empty() {
            py(live::audit_roster(&snapshot))?;
            field(&self.auth, "parties")?;
        }
        let sheet = read_json(&self.round()?.join("rulings/round.json"))?;
        if !field(&sheet, "opening")?.py_eq(reference)
            || text(&sheet, "round")? != text(&self.auth, "round")?
        {
            return Err("round file does not pin the authorized opening".into());
        }
        py(live::adopted(&Repo::new(b".")))?;
        Ok(())
    }

    pub(super) fn registered(&self, name: &str) -> R<bool> {
        if !self.v4() {
            return Ok(true);
        }
        let snapshot = read_json(&checked(Path::new("."), field(&self.auth, "opening")?)?)?;
        Ok(list(&snapshot, "rulings")?
            .iter()
            .any(|n| n.as_str() == Some(name)))
    }
    pub(super) fn route_v4(&mut self, path: &Path) -> R<Option<PathBuf>> {
        let before = read_json(path)?;
        let name = local(text(&before, "ruling")?)?;
        let repo = Repo::new(b".");
        let source = repo.join(&shown(path));
        let faults = py(record::faults(&repo, &before, &source))?;
        if !faults.is_empty() {
            return Err(faults.join("; "));
        }
        let after = path.with_file_name(format!("{name}.after.json"));
        let receipt = self.round()?.join("ratification.json");
        if receipt.is_file() {
            let receipt = read_json(&receipt)?;
            let manifest = read_json(&checked(Path::new("."), field(&receipt, "digest")?)?)?;
            let row = list(&manifest, "entries")?
                .iter()
                .find(|row| text(row, "name") == Ok(name))
                .ok_or("ruling missing from ratified digest")?;
            if !field(row, "before")?.py_eq(&pin(path)?) {
                return Err("ruling differs from the ratified question".into());
            }
            if let Some(veto) = self.reviewed_veto(row, &manifest)? {
                return Ok(Some(veto));
            }
            if let Some(settled) = optional(row, "after") {
                checked(Path::new("."), settled)?;
            } else if !after.is_file() {
                return Ok(None);
            } else if text(&read_json(&after)?, "settled_by")? != "owner" {
                return Err("ratified question requires an owner answer".into());
            }
            self.tool(&["ruling", "check", &shown(path), &shown(&after)])?;
            return Ok(Some(after));
        }
        let route = py(delegation::route_under(
            &repo,
            &before,
            None,
            None,
            Some(&source),
        ))?;
        if route.version != 4 {
            return Err("ruling did not bind adopted policy v4".into());
        }
        let case = text(field(&before, "case")?, "path")?;
        let mut row = obj([
            ("name", s(name)),
            ("type", field(&before, "decision_type")?.clone()),
            ("target", field(&before, "target")?.clone()),
            ("before", pin(path)?),
            ("case", s(case)),
        ]);
        if route.reasons.is_empty() {
            let selection = route.selection.ok_or("no v4 outcome")?;
            let answer = &selection.answer;
            let mut decision = obj([
                ("contract", int(2)),
                ("ruling", s(name)),
                ("before", pin(path)?),
                ("settled_by", s("agents")),
                ("policy", pin(self.policy())?),
                ("asked", int(0)),
                ("outcome", field(answer, "outcome")?.clone()),
                ("by_default", Value::Bool(false)),
                ("ground", Value::Null),
                ("miss", Value::Null),
                ("lesson", Value::Null),
                ("state", s("provisional")),
                ("tier", s(selection.tier)),
            ]);
            for key in ["same_fault_as", "facts"] {
                if let Some(value) = optional(answer, key) {
                    put(&mut decision, key, value.clone())?
                }
            }
            once(&after, &indented(&decision))?;
            self.tool(&["ruling", "check", &shown(path), &shown(&after)])?;
            put(&mut row, "after", pin(&after)?)?;
            put(&mut row, "tier", s(selection.tier))?;
            put(
                &mut row,
                "full",
                Value::Bool(selection.full || text(answer, "outcome")? == "admitted"),
            )?;
            put(&mut row, "outcome", field(answer, "outcome")?.clone())?;
            put(&mut row, "reason", field(answer, "reason")?.clone())?;
        } else {
            let blind = !route.withheld.is_empty();
            put(&mut row, "tier", s(if blind { "blind" } else { "owner" }))?;
            put(&mut row, "reason", s(route.reasons.join(", ")))?;
            if !list(&self.state, "pending")?
                .iter()
                .any(|n| n.as_str() == Some(name))
            {
                rows(&mut self.state, "pending")?.push(s(name));
            }
        }
        once(
            &self.round()?.join(format!("digest/{name}.json")),
            &indented(&row),
        )?;
        Ok(None)
    }

    pub(super) fn entries(&self) -> R<Vec<Value>> {
        let dir = self.round()?.join("digest");
        let mut entries = Vec::new();
        let repo = Repo::new(b".");
        if dir.is_dir() {
            for file in io(fs::read_dir(dir))? {
                let path = io(file)?.path();
                if path.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let row = read_json(&path)?;
                let name = local(text(&row, "name")?)?;
                if path != self.round()?.join(format!("digest/{name}.json")) {
                    return Err("digest entry name changed".into());
                }
                let before_path = self.round()?.join(format!("rulings/{name}.before.json"));
                let before = read_json(&before_path)?;
                if !pin(&before_path)?.py_eq(field(&row, "before")?)
                    || text(&before, "ruling")? != name
                    || text(&before, "decision_type")? != text(&row, "type")?
                    || text(&before, "target")? != text(&row, "target")?
                    || !list(&self.auth, "targets")?
                        .iter()
                        .any(|t| t.as_str() == optional(&row, "target").and_then(Value::as_str))
                    || text(field(&before, "case")?, "path")? != text(&row, "case")?
                    || !field(&before, "round_opening")?.py_eq(field(&self.auth, "opening")?)
                {
                    return Err(format!("digest entry {name} differs from its ruling"));
                }
                let faults = py(record::evidence_faults(
                    &repo,
                    &before,
                    &repo.join(&shown(&before_path)),
                ))?;
                if !faults.is_empty() {
                    return Err(faults.join("; "));
                }
                checked(Path::new("."), field(&before, "case")?)?;
                if let Some(after) = optional(&row, "after") {
                    let path = self.round()?.join(format!("rulings/{name}.after.json"));
                    let result = read_json(&path)?;
                    if !pin(&path)?.py_eq(after)
                        || !field(&result, "before")?.py_eq(field(&row, "before")?)
                        || text(&result, "ruling")? != name
                        || text(&result, "settled_by")? != "agents"
                        || text(&result, "state")? != "provisional"
                        || text(&result, "outcome")? != text(&row, "outcome")?
                        || text(&result, "tier")? != text(&row, "tier")?
                    {
                        return Err(format!("digest entry {name} differs from its settlement"));
                    }
                } else if !matches!(text(&row, "tier")?, "owner" | "blind") {
                    return Err("missing provisional settlement".into());
                }
                entries.push(row);
            }
        }
        entries.sort_by_key(|e| text(e, "name").unwrap_or_default().to_owned());
        Ok(entries)
    }
    pub(super) fn digest_v4(&mut self) -> R<()> {
        let entries = self.entries()?;
        let snapshot = read_json(&checked(Path::new("."), field(&self.auth, "opening")?)?)?;
        let names = entries
            .iter()
            .map(|r| text(r, "name").map(str::to_owned))
            .collect::<R<BTreeSet<_>>>()?;
        if names.len() != list(&snapshot, "rulings")?.len()
            || (!names.is_empty() && names != py(live::audit_roster(&snapshot))?)
        {
            return Err("digest must cover the registered rulings exactly".into());
        }
        let blind = live::audit_calls(text(&snapshot, "seed")?, &names);
        for row in &entries {
            if (text(row, "tier")? == "blind") != blind.contains(text(row, "name")?) {
                return Err("digest does not withhold exactly the selected blind calls".into());
            }
        }
        let mut reviews = Vec::new();
        for row in &entries {
            let name = text(row, "name")?;
            let veto = self.veto_path(name)?;
            if veto.exists() {
                let applied = pin(&veto)?;
                if !optional(&self.state, &format!("appliedVeto-{name}"))
                    .is_some_and(|p| p.py_eq(&applied))
                {
                    return Err(format!(
                        "veto {name} has not completed filing and regrading"
                    ));
                }
                let saved = read_json(&veto)?;
                if !field(&saved, "settlement")?.py_eq(field(row, "after")?) {
                    return Err("veto names another settlement".into());
                }
                reviews.push(applied);
            }
        }
        let mut activity = obj([
            ("batches", int(self.count("batches")?)),
            (
                "spentUpperUsd",
                field(&self.state, "spentUpperUsd")?.clone(),
            ),
        ]);
        for key in [
            "unregistered",
            "auditDeferred",
            "gradingListPriceUsd",
            "gradingSubscription",
        ] {
            if let Some(value) = optional(&self.state, key) {
                put(&mut activity, key, value.clone())?;
            }
        }
        let mut manifest = obj([
            ("render_version", int(2)),
            ("opening", field(&self.auth, "opening")?.clone()),
            ("vetoes", Value::Array(reviews)),
            ("entries", Value::Array(entries)),
            ("activity", activity),
        ]);
        let (report, selected) = live::render_digest(
            &Repo::new(b"."),
            &shown(&self.round()?),
            text(&self.auth, "round")?,
            &manifest,
        )?;
        save(&self.dir.join("digest.md"), &report)?;
        let path = self.round()?.join("digest.md");
        put(
            &mut manifest,
            "digest",
            obj([
                ("path", s(shown(&path))),
                ("sha256", s(hex_digest(report.as_bytes()))),
            ]),
        )?;
        put(
            &mut manifest,
            "read",
            Value::Array(selected.into_iter().map(s).collect()),
        )?;
        let mut journal = obj([]);
        for (name, content) in [("digest.md", report), ("digest.json", indented(&manifest))] {
            let old = saved_digest(&self.round()?.join(name))?;
            put(&mut journal, name, obj([("old", old), ("new", s(content))]))?;
        }
        save(&self.digest_journal(), &indented(&journal))?;
        self.finish_digest()
    }

    fn digest_journal(&self) -> PathBuf {
        self.dir.join("publishing-digest.json")
    }
    pub(super) fn recover_digest(&mut self) -> R<()> {
        if self.digest_journal().exists() {
            self.finish_digest()?;
        }
        Ok(())
    }
    fn finish_digest(&mut self) -> R<()> {
        let round = self.round()?;
        let journal = read_json(&self.digest_journal())?;
        for name in ["digest.md", "digest.json"] {
            let change = field(&journal, name)?;
            let content = text(change, "new")?;
            let path = round.join(name);
            let saved = saved_digest(&path)?;
            if saved.as_str() == Some(&hex_digest(content.as_bytes())) {
                continue;
            }
            if !saved.py_eq(field(change, "old")?) {
                return Err(format!("{name} changed while the digest was being saved"));
            }
            save(&path, content)?;
        }
        put(&mut self.state, "digest", pin(&round.join("digest.json"))?)?;
        self.checkpoint()?;
        io(fs::remove_file(self.digest_journal()))
    }
}
