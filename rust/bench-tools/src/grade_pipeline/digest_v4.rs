use super::*;
use crate::delegation;
use crate::ruling::{Repo, record};
use std::collections::BTreeMap;

fn py<T>(result: crate::pyvalue::Py<T>) -> R<T> {
    result.map_err(|e| e.describe())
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
        let after = path.with_file_name(format!("{name}.after.json"));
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
        if self.round()?.join("ratification.json").is_file() && self.veto_path(name)?.is_file() {
            return self.veto_path(name).map(Some);
        }
        if self.round()?.join("ratification.json").is_file() && after.is_file() {
            self.tool(&["ruling", "check", &shown(path), &shown(&after)])?;
            return Ok(Some(after));
        }
        Ok(None)
    }

    pub(super) fn entries(&self) -> R<Vec<Value>> {
        let dir = self.round()?.join("digest");
        let mut entries = Vec::new();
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
        let mut vetoed = BTreeSet::new();
        let mut reviews = Vec::new();
        let mut vetoes = BTreeMap::new();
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
                vetoed.insert(name);
                reviews.push(applied);
                *vetoes.entry(text(row, "type")?).or_insert(0usize) += 1;
            }
        }
        let mut report = format!(
            "# Provisional grading digest for {}\n\n{} batches, upper spend ${}.\n\n## Circuit breaker\n",
            text(&self.auth, "round")?,
            self.count("batches")?,
            field(&self.state, "spentUpperUsd")?.py_str()
        );
        let mut paused = BTreeSet::new();
        for (kind, n) in vetoes {
            if n >= live::VETO_LIMIT {
                paused.insert(kind);
                let _ = writeln!(
                    report,
                    "- {kind} paused after {n} vetoes. Review every settlement."
                );
            }
        }
        if paused.is_empty() {
            report += "\nNo types paused.\n"
        }
        let (mut queue, mut full, mut audit, mut sample) =
            (String::new(), String::new(), String::new(), Vec::new());
        let deferred = match optional(&self.state, "unregistered") {
            Some(value) => value.as_array().ok_or("invalid deferred list")?,
            None => &[],
        };
        let mut owner = 0;
        let mut totals = BTreeMap::new();
        let mut selected = BTreeSet::new();
        for row in &entries {
            let name = text(row, "name")?;
            let kind = text(row, "type")?;
            let tier = text(row, "tier")?;
            let case = text(row, "case")?;
            let case = Path::new(case)
                .strip_prefix(self.round()?)
                .map_err(|_| "case outside round")?
                .display();
            let before = read_json(&checked(Path::new("."), field(row, "before")?)?)?;
            let line = format!("- [{name}]({case}) ({kind}, {})", text(row, "target")?);
            if tier == "blind" {
                let _ = writeln!(audit, "{line}");
                continue;
            }
            let mut picks = String::new();
            for party in list(&before, "answers")? {
                let _ = write!(
                    picks,
                    " {} chose {}.",
                    text(party, "by")?,
                    text(party, "outcome")?
                );
                for k in ["rule_gap", "conflict"] {
                    if let Some(value) = optional(party, k).filter(|v| v.truthy()) {
                        let _ = write!(picks, " {k} “{}”.", value.py_str());
                    }
                }
            }
            if tier == "owner" {
                owner += 1;
                let _ = writeln!(queue, "{line} {}.{picks}", text(row, "reason")?);
                continue;
            }
            let counts = totals.entry((kind, tier)).or_insert([0usize; 3]);
            counts[0] += 1;
            let mut line = format!("{line} {} by {tier}.", text(row, "outcome")?);
            if vetoed.contains(name) {
                let veto = read_json(&self.veto_path(name)?)?;
                let _ = write!(
                    line,
                    " Vetoed to {}. {}",
                    text(&veto, "outcome")?,
                    text(&veto, "reason")?
                );
                counts[1] += 1;
            }
            if field(row, "full")?.truthy() || paused.contains(kind) || vetoed.contains(name) {
                let _ = writeln!(full, "{line} {}{picks}", text(row, "reason")?);
                if let Some(proof) = optional(&before, "proof") {
                    let evidence = Path::new(text(field(proof, "source")?, "path")?)
                        .strip_prefix(self.round()?)
                        .map_err(|_| "proof outside round")?;
                    let _ = writeln!(full, "  [Evidence]({})", evidence.display());
                }
                counts[2] += 1;
                selected.insert(name);
            } else {
                sample.push((
                    text(field(row, "before")?, "sha256")?,
                    name,
                    kind,
                    tier,
                    line,
                ));
            }
        }
        if !deferred.is_empty() {
            report += "\n## Deferred candidates\n\n";
            for name in deferred {
                let _ = writeln!(
                    report,
                    "- {} needs a new round. It was absent from the opening roster.",
                    name.py_str()
                );
            }
        }
        let mut sampled = String::new();
        sample.sort();
        for (_, name, kind, tier, line) in sample.iter().step_by(live::SAMPLE_INTERVAL) {
            let _ = writeln!(sampled, "{line}");
            selected.insert(name);
            totals.get_mut(&(*kind, *tier)).unwrap()[2] += 1;
        }
        for (heading, lines) in [
            ("Owner queue", queue),
            ("Read in full", full),
            ("Blind audit calls", audit),
            ("Sample", sampled),
        ] {
            let _ = writeln!(report, "\n## {heading}\n");
            report += if lines.is_empty() { "None.\n" } else { &lines };
        }
        report += "\n## Counts\n\n";
        let settled: usize = totals.values().map(|counts| counts[0]).sum();
        let _ = writeln!(
            report,
            "| Measure | Count |\n\
             | --- | ---: |\n\
             | Registered rulings | {} |\n\
             | Agent settlements before vetoes | {settled} |\n\
             | Owner questions | {owner} |\n\
             | Blind audit calls | {} |\n\
             | Vetoed settlements | {} |\n\
             | Candidates outside the roster | {} |\n",
            names.len(),
            blind.len(),
            vetoed.len(),
            deferred.len(),
        );
        if names.is_empty() {
            report += "No rulings were registered, so this round cannot measure adjudication automation. Owner ratification is still required.\n";
        }
        for ((kind, tier), [settled, vetoes, read]) in totals {
            let _ = writeln!(
                report,
                "- {kind} ({tier}, entry bar met) {settled} settled, {vetoes} vetoed, {read} selected for reading."
            );
        }
        if let Some(reason) = optional(&self.state, "auditDeferred") {
            let _ = writeln!(report, "\nAudit deferred pending {}.", reason.py_str());
        }
        let path = self.round()?.join("digest.md");
        save(&path, &report)?;
        save(&self.dir.join("digest.md"), &report)?;
        let manifest = obj([
            ("vetoes", Value::Array(reviews)),
            ("digest", pin(&path)?),
            ("entries", Value::Array(entries.clone())),
            ("read", Value::Array(selected.into_iter().map(s).collect())),
        ]);
        let path = self.round()?.join("digest.json");
        save(&path, &indented(&manifest))?;
        put(&mut self.state, "digest", pin(&path)?)
    }
}
