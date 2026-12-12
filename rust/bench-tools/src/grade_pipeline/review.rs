use super::*;

impl Pipeline {
    pub(super) fn veto_path(&self, name: &str) -> R<PathBuf> {
        Ok(self.round()?.join(format!("vetoes/{}.json", local(name)?)))
    }
    fn ready_for_review(&self) -> R<()> {
        if !self.v4() || text(&self.state, "stage")? != "awaiting-ratification" {
            return Err("review requires a completed provisional v4 round".into());
        }
        Ok(())
    }
    fn verified_digest(&self) -> R<(PathBuf, Value)> {
        let path = self.round()?.join("digest.json");
        if !pin(&path)?.py_eq(field(&self.state, "digest")?) {
            return Err("digest changed since the checkpoint".into());
        }
        let manifest = read_json(&path)?;
        checked(Path::new("."), field(&manifest, "digest")?)?;
        if !field(&manifest, "entries")?.py_eq(&Value::Array(self.entries()?)) {
            return Err("settlements changed since the digest was written".into());
        }
        Ok((path, manifest))
    }
    pub(super) fn ratified_settlement(&self, after: &Path) -> R<Value> {
        let decision = read_json(after)?;
        let receipt = self.round()?.join("ratification.json");
        let ratified = read_json(&receipt)?;
        let settlement = pin(after)?;
        if !list(&ratified, "settled")?
            .iter()
            .any(|entry| entry.py_eq(&settlement))
        {
            return Err("settlement was not ratified".into());
        }
        let policy = read_json(self.policy())?;
        let name = local(text(&decision, "ruling")?)?;
        let row = read_json(&self.round()?.join(format!("digest/{name}.json")))?;
        Ok(obj([
            ("settled_by", s("agents")),
            ("settlement", settlement),
            ("state", s("ratified")),
            ("ratification", pin(&receipt)?),
            ("receipt", field(&policy, "receipt")?.clone()),
            ("receipt_scope", field(&policy, "adoption_scope")?.clone()),
            (
                "reason",
                s(format!(
                    "Settled by agents under policy v4 ({}). {}",
                    text(&decision, "tier")?,
                    text(&row, "reason")?
                )),
            ),
            (
                "evidence",
                Value::Array(vec![field(&decision, "before")?.clone()]),
            ),
        ]))
    }
    pub(super) fn veto(&mut self, ruling: &str, outcome: &str, reason: &str) -> R<()> {
        self.ready_for_review()?;
        if self.round()?.join("ratification.json").exists() {
            return Err("a ratified decision requires a review of the saved ruling".into());
        }
        if optional(&self.state, "applyingVeto")
            .is_some_and(|n| n.truthy() && n.as_str() != Some(ruling))
        {
            return Err("finish the interrupted veto before another review".into());
        }
        self.recover_filing()?;
        let path = self.veto_path(ruling)?;
        let (_, manifest) = self.verified_digest()?;
        let row = list(&manifest, "entries")?
            .iter()
            .find(|row| text(row, "name") == Ok(ruling))
            .ok_or("unknown ruling")?;
        let after = checked(Path::new("."), field(row, "after")?)?;
        let before = checked(Path::new("."), field(row, "before")?)?;
        self.tool(&["ruling", "check", &shown(&before), &shown(&after)])?;
        let kind = text(row, "type")?;
        let allowed = crate::ruling::record::DECISION_TYPES
            .iter()
            .any(|(name, outcomes, _)| kind == *name && outcomes.contains(&outcome));
        if !allowed || reason.trim().is_empty() || outcome == text(row, "outcome")? {
            return Err("veto requires a different valid outcome and the owner's reason".into());
        }
        if !matches!(
            (kind, outcome),
            (
                "candidate",
                "problem"
                    | "suggestion"
                    | "minor-defect"
                    | "refuted"
                    | "outside-scope"
                    | "unproven"
            ) | ("pre-existing-admission", "admitted" | "not-admitted")
                | ("band", "serious" | "other-material")
                | (
                    "reconciliation",
                    "first-error" | "first-correct" | "undetermined"
                )
        ) {
            return Err("outcome needs a separate owner filing".into());
        }
        if matches!(outcome, "problem" | "admitted") {
            let record = read_json(&before)?;
            let id = text(field(&record, "filing")?, "subject")?;
            checked(Path::new("."), field(field(&self.auth, "admissions")?, id)?)?;
        }
        let review = obj([
            ("round", field(&self.auth, "round")?.clone()),
            ("ruling", s(ruling)),
            ("settled_by", s("owner")),
            ("settlement", field(row, "after")?.clone()),
            ("before", field(row, "before")?.clone()),
            ("outcome", s(outcome)),
            ("reason", s(reason)),
            ("target", field(row, "target")?.clone()),
        ]);
        if path.exists() && read(&path)? != indented(&review) {
            return Err("cannot change an existing veto".into());
        }
        put(&mut self.state, "applyingVeto", s(ruling))?;
        self.checkpoint()?;
        once(&path, &indented(&review))?;
        self.apply_review(row, &path)?;
        self.queue_for(&format!("veto-{ruling}"), true, Some(text(row, "target")?))?;
        put(
            &mut self.state,
            &format!("appliedVeto-{ruling}"),
            pin(&path)?,
        )?;
        self.digest_v4()?;
        put(&mut self.state, "applyingVeto", Value::Null)?;
        self.checkpoint()
    }
    fn apply_review(&self, row: &Value, path: &Path) -> R<()> {
        let before = read_json(&checked(Path::new("."), field(row, "before")?)?)?;
        let filing = field(&before, "filing")?;
        match text(row, "type")? {
            "pre-existing-admission" | "candidate" => {
                self.file_candidate(text(filing, "subject")?, path)
            }
            "band" => self.file_band_override(&before, path),
            "reconciliation" => Ok(()),
            _ => Err("veto is not a delegated decision type".into()),
        }
    }
    pub(super) fn ratify(&mut self, expected: &str, answer: &str) -> R<()> {
        self.ready_for_review()?;
        if optional(&self.state, "applyingVeto").is_some_and(Value::truthy) {
            return Err("finish the interrupted veto before ratification".into());
        }
        self.recover_filing()?;
        let (path, manifest) = self.verified_digest()?;
        if answer.trim().is_empty() || digest(&path)? != expected {
            return Err(
                "ratification needs the reviewed digest.json SHA-256 and owner's answer".into(),
            );
        }
        let mut settled = Vec::new();
        let mut unresolved = Vec::new();
        let mut answers = Vec::new();
        for row in list(&manifest, "entries")? {
            let name = text(row, "name")?;
            let Some(after) = optional(row, "after") else {
                let before = checked(Path::new("."), field(row, "before")?)?;
                let decision = before.with_file_name(format!("{name}.after.json"));
                if text(row, "tier")? == "blind" || decision.exists() {
                    if text(&read_json(&decision)?, "settled_by")? != "owner" {
                        return Err("blind calls require an owner answer".into());
                    }
                    self.tool(&["ruling", "check", &shown(&before), &shown(&decision)])?;
                    answers.push(pin(&decision)?);
                } else {
                    unresolved.push(s(name))
                }
                continue;
            };
            let veto = self.veto_path(name)?;
            if veto.exists() {
                if !list(&manifest, "vetoes")?
                    .iter()
                    .any(|v| pin(&veto).is_ok_and(|saved| saved.py_eq(v)))
                {
                    return Err("finish applying the veto and review the updated digest".into());
                }
                continue;
            }
            let before = checked(Path::new("."), field(row, "before")?)?;
            self.tool(&[
                "ruling",
                "check",
                &shown(&before),
                &shown(&checked(Path::new("."), after)?),
            ])?;
            settled.push(after.clone());
        }
        for reference in list(&manifest, "vetoes")? {
            checked(Path::new("."), reference)?;
        }
        let receipt = obj([
            ("round", field(&self.auth, "round")?.clone()),
            ("policy", pin(self.policy())?),
            ("digest", pin(&path)?),
            ("settled", Value::Array(settled)),
            ("answer", s(answer)),
            ("owner_answers", Value::Array(answers)),
        ]);
        once(
            &self.round()?.join("ratification.json"),
            &indented(&receipt),
        )?;
        let sheet_path = self.round()?.join("rulings/round.json");
        let mut sheet = read_json(&sheet_path)?;
        put(
            &mut sheet,
            "ratification",
            pin(&self.round()?.join("ratification.json"))?,
        )?;
        save(&sheet_path, &indented(&sheet))?;
        put(&mut self.state, "pending", Value::Array(unresolved))?;
        for row in list(&manifest, "entries")? {
            if let Some(after) = optional(row, "after")
                && !self.veto_path(text(row, "name")?)?.exists()
                && matches!(text(row, "type")?, "candidate" | "pre-existing-admission")
            {
                let before = read_json(&checked(Path::new("."), field(row, "before")?)?)?;
                let subject = text(field(&before, "filing")?, "subject")?;
                self.file_candidate(subject, &checked(Path::new(""), after)?)?;
                self.queue_for(
                    &format!("file-{}", text(row, "name")?),
                    true,
                    Some(text(row, "target")?),
                )?;
            }
        }
        self.bands()?;
        self.queue("ratified", true)?;
        if optional(&self.state, "auditDeferred").is_none() {
            self.audit()?;
        }
        self.check()?;
        put(&mut self.state, "stage", s("ratified"))?;
        self.checkpoint()
    }
    pub(super) fn owner_filing(&self, path: &Path) -> R<Value> {
        let review = read_json(path)?;
        let reason = text(&review, "reason")?;
        Ok(obj([
            ("settled_by", s("owner")),
            ("receipt", pin(path)?),
            ("receipt_scope", s(indented(&s(reason)).trim())),
            ("reason", s(reason)),
            (
                "evidence",
                Value::Array(vec![
                    field(&review, "before")?.clone(),
                    field(&review, "settlement")?.clone(),
                ]),
            ),
        ]))
    }
    fn file_band_override(&self, before: &Value, path: &Path) -> R<()> {
        let review = read_json(path)?;
        let outcome = text(&review, "outcome")?;
        if !matches!(outcome, "serious" | "other-material") {
            return Err("impact override needs an applicable label".into());
        }
        let filing = field(before, "filing")?;
        let id = text(filing, "subject")?;
        let _lock = io(current_grading::record_lock(b"."))?;
        let root = Path::new(CURRENT);
        let mut decisions = read_json(&root.join("adjudications.json"))?;
        let mut references = read_json(&root.join("references.json"))?;
        let row = rows(&mut decisions, "decisions")?
            .iter_mut()
            .find(|d| text(d, "subject") == Ok(id) && text(d, "dimension") == Ok("impact"))
            .ok_or("unknown impact proposal")?;
        if text(row, "status")? == "approved" {
            if field(row, "receipt")?.py_eq(&pin(path)?) {
                return Ok(());
            }
            return Err("cannot replace an approved impact decision".into());
        }
        for (k, v) in self.owner_filing(path)?.as_object().unwrap().iter() {
            put(row, k, v.clone())?
        }
        rows(row, "evidence")?.push(field(filing, "card")?.clone());
        put(row, "status", s("approved"))?;
        put(row, "authority", s("human"))?;
        put(row, "outcome", s(outcome))?;
        let task = rows(&mut references, "targets")?
            .iter_mut()
            .find(|r| text(r, "target") == text(before, "target"))
            .ok_or("unknown target")?;
        let family = rows(task, "families")?
            .iter_mut()
            .find(|f| text(f, "id") == Ok(id))
            .ok_or("unknown family")?;
        let impact = members(family)?.get_mut("impact").ok_or("missing impact")?;
        put(impact, "band", s(outcome))?;
        put(impact, "adjudication", field(row, "id")?.clone())?;
        put(impact, "reason", field(&review, "reason")?.clone())?;
        self.publish(&[
            ("adjudications.json", &decisions),
            ("references.json", &references),
        ])
    }
}

impl Pipeline {
    pub(super) fn admit_candidate(
        &self,
        subject: &str,
        outcome: &str,
        id: &Value,
        decisions: &mut Value,
        candidates: &Value,
    ) -> R<()> {
        let candidate = list(candidates, "candidates")?
            .iter()
            .find(|c| text(c, "id") == Ok(subject))
            .ok_or("unknown candidate")?;
        let target = text(candidate, "target")?;
        let bundle = field(field(&self.auth, "admissions")?, subject)?;
        let data = read_json(&checked(Path::new("."), bundle)?)?;
        let mut family = field(&data, "family")?.clone();
        let impact = field(&data, "impact")?;
        if text(&family, "id")? != subject
            || text(impact, "subject")? != subject
            || text(impact, "target")? != target
            || text(impact, "dimension")? != "impact"
        {
            return Err("admission packet does not bind this candidate and impact decision".into());
        }
        rows(decisions, "decisions")?.push(impact.clone());
        let root = Path::new(CURRENT);
        let mut references = read_json(&root.join("references.json"))?;
        let task = rows(&mut references, "targets")?
            .iter_mut()
            .find(|r| text(r, "target") == Ok(target))
            .ok_or("unknown target")?;
        if outcome == "admitted" {
            put(&mut family, "admission", id.clone())?;
            if optional(task, "pre_existing_problems").is_none() {
                put(task, "pre_existing_problems", Value::Array(vec![]))?;
            }
            rows(task, "pre_existing_problems")?.push(family);
        } else {
            let decision = list(decisions, "decisions")?
                .iter()
                .find(|d| optional(d, "id").is_some_and(|v| v.py_eq(id)))
                .ok_or("missing eligibility")?;
            put(
                &mut family,
                "eligibility",
                obj([
                    ("state", s("approved")),
                    ("adjudication", id.clone()),
                    ("reason", field(decision, "reason")?.clone()),
                ]),
            )?;
            rows(task, "families")?.push(family);
        }
        let mut claims = read_json(&root.join("claims.json"))?;
        let mut credits = read_json(&root.join("credits.json"))?;
        for (document, key) in [(&mut claims, "claims"), (&mut credits, "rulings")] {
            for new in list(&data, key)? {
                if text(new, "target")? != target
                    || !["family_id", "pre_existing_problem_id"]
                        .iter()
                        .any(|key| text(new, key) == Ok(subject))
                {
                    return Err("claim or credit outside the admitted family".into());
                }
                rows(document, key)?.push(new.clone());
            }
        }
        self.publish(&[
            ("adjudications.json", decisions),
            ("references.json", &references),
            ("claims.json", &claims),
            ("credits.json", &credits),
            ("candidates.json", candidates),
        ])
    }
}
