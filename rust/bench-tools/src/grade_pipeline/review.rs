use super::*;

impl Pipeline {
    pub(super) fn veto_path(&self, name: &str) -> R<PathBuf> {
        veto_path(&self.round()?, name)
    }
    pub(super) fn reviewed_veto(&self, row: &Value, manifest: &Value) -> R<Option<PathBuf>> {
        let path = self.veto_path(text(row, "name")?)?;
        let reference = list(manifest, "vetoes")?
            .iter()
            .find(|v| text(v, "path") == Ok(&shown(&path)));
        match reference {
            Some(saved) if optional(row, "after").is_some() && pin(&path)?.py_eq(saved) => {
                Ok(Some(path))
            }
            None if !path.exists() => Ok(None),
            _ => Err("finish applying the veto and review the updated digest".into()),
        }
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
        live::verify_markdown(
            &crate::ruling::Repo::new(b"."),
            &shown(&self.round()?),
            text(&self.auth, "round")?,
            &manifest,
        )?;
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
        self.recover_digest()?;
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
        if kind == "reconciliation" && outcome == "undetermined" {
            return Err("settle the reconciliation before recording its veto".into());
        }
        if !live::veto_outcome(kind, outcome) {
            return Err("outcome needs a separate owner filing".into());
        }
        if kind == "band" {
            filing::check_owner_band(
                &read_json(&before)?,
                outcome,
                &read_json(&Path::new(CURRENT).join("adjudications.json"))?,
            )?;
        }
        if matches!(outcome, "problem" | "admitted") {
            let record = read_json(&before)?;
            let id = text(field(&record, "filing")?, "subject")?;
            self.admission(ruling, id, text(&record, "target")?)?;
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
        if !path.exists() && matches!(kind, "candidate" | "pre-existing-admission") {
            let record = read_json(&before)?;
            let subject = text(field(&record, "filing")?, "subject")?;
            if !self.can_file_veto(subject, ruling, &review)? {
                if optional(&self.state, "applyingVeto").is_some() {
                    put(&mut self.state, "applyingVeto", Value::Null)?;
                }
                return Err(format!(
                    "the remaining budget cannot fund the regrade that a veto of {ruling} needs"
                ));
            }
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
            "pre-existing-admission" | "candidate" => self
                .file_candidate(text(filing, "subject")?, path)
                .map(|_| ()),
            "band" => self.file_band(path, None),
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
        let receipt_path = self.round()?.join("ratification.json");
        let saved = if receipt_path.exists() {
            Some(self.saved_receipt()?)
        } else {
            None
        };
        let mut settled = Vec::new();
        let mut answers = Vec::new();
        let mut decided = Vec::new();
        for row in list(&manifest, "entries")? {
            let name = text(row, "name")?;
            if self.reviewed_veto(row, &manifest)?.is_some() {
                continue;
            }
            let Some(after) = optional(row, "after") else {
                let before = checked(Path::new("."), field(row, "before")?)?;
                let decision = before.with_file_name(format!("{name}.after.json"));
                let late = match &saved {
                    Some(receipt) => answer_pin(receipt, &decision)?.is_none(),
                    None => false,
                };
                if text(row, "tier")? == "blind" || decision.exists() && !late {
                    let after = read_json(&decision)?;
                    if text(&after, "settled_by")? != "owner" {
                        return Err("blind calls require an owner answer".into());
                    }
                    self.tool(&["ruling", "check", &shown(&before), &shown(&decision)])?;
                    if saved.is_none() && text(&after, "outcome")? == "undetermined" {
                        return Err(format!(
                            "settle {name} before ratifying its undetermined answer"
                        ));
                    }
                    if text(row, "type")? == "band" {
                        filing::check_owner_band(
                            &read_json(&before)?,
                            text(&after, "outcome")?,
                            &read_json(&Path::new(CURRENT).join("adjudications.json"))?,
                        )?;
                    }
                    decided.push((read_json(&before)?, after));
                    answers.push(pin(&decision)?);
                }
                continue;
            };
            let before = checked(Path::new("."), field(row, "before")?)?;
            let decision = checked(Path::new("."), after)?;
            self.tool(&["ruling", "check", &shown(&before), &shown(&decision)])?;
            decided.push((read_json(&before)?, read_json(&decision)?));
            settled.push(after.clone());
        }
        self.check_filings(&decided)?;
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
        live::check_receipt(
            &crate::ruling::Repo::new(b"."),
            field(&self.auth, "opening")?,
            &receipt,
        )
        .map_err(|error| error.describe())?;
        once(&receipt_path, &indented(&receipt))?;
        let sheet_path = self.round()?.join("rulings/round.json");
        let mut sheet = read_json(&sheet_path)?;
        put(&mut sheet, "ratification", pin(&receipt_path)?)?;
        save(&sheet_path, &indented(&sheet))?;
        let names = list(&manifest, "entries")?
            .iter()
            .map(|row| Ok(text(row, "name")?.to_owned()))
            .collect::<R<_>>()?;
        self.file_ratified(&manifest, &names)?;
        put(&mut self.state, "stage", s("ratified"))?;
        self.checkpoint()
    }
    fn saved_receipt(&self) -> R<Value> {
        let round = self.round()?;
        let path = round.join("ratification.json");
        let sheet = read_json(&round.join("rulings/round.json"))?;
        let unchanged = match optional(&sheet, "ratification") {
            Some(saved) => saved.py_eq(&pin(&path)?),
            None => text(&self.state, "stage")? != "ratified",
        };
        if !unchanged {
            return Err("ratification.json differs from the receipt that round.json pins".into());
        }
        read_json(&path)
    }
    pub(super) fn file_late_answers(&mut self) -> R<()> {
        self.recover_filing()?;
        let pending = list(&self.state, "pending")?
            .iter()
            .map(Value::py_str)
            .collect::<BTreeSet<_>>();
        let round = self.round()?;
        if !pending
            .iter()
            .any(|name| round.join(format!("rulings/{name}.after.json")).exists())
        {
            return self.checkpoint();
        }
        let receipt = self.saved_receipt()?;
        live::check_receipt(
            &crate::ruling::Repo::new(b"."),
            field(&self.auth, "opening")?,
            &receipt,
        )
        .map_err(|error| error.describe())?;
        let manifest = read_json(&checked(Path::new("."), field(&receipt, "digest")?)?)?;
        for name in &pending {
            if self.fileable(name)? {
                self.file_ratified(&manifest, &pending)?;
                break;
            }
        }
        self.checkpoint()
    }
    pub(super) fn fileable(&self, name: &str) -> R<bool> {
        let rulings = self.round()?.join("rulings");
        let after = rulings.join(format!("{name}.after.json"));
        if !after.exists() {
            return Ok(false);
        }
        let after = read_json(&after)?;
        match text(&after, "outcome")? {
            "cannot-tell" | "relied-on" | "not-applicable" | "unknown" | "undetermined" => {
                Ok(false)
            }
            "duplicate" => {
                let before = read_json(&rulings.join(format!("{name}.before.json")))?;
                let target = text(&before, "target")?;
                known_problem(Path::new("."), target, text(&after, "same_fault_as")?)
            }
            _ => Ok(true),
        }
    }
    fn file_ratified(&mut self, manifest: &Value, names: &BTreeSet<String>) -> R<()> {
        let audit_ready = self.audit()?;
        let mut entries = Vec::new();
        let mut pending = Vec::new();
        for row in list(manifest, "entries")? {
            let name = text(row, "name")?;
            if !names.contains(name) || self.reviewed_veto(row, manifest)?.is_some() {
                continue;
            }
            if !matches!(text(row, "type")?, "candidate" | "pre-existing-admission") {
                if !self.fileable(name)? {
                    pending.push(s(name));
                }
                continue;
            }
            let before = read_json(&checked(Path::new("."), field(row, "before")?)?)?;
            let subject = text(field(&before, "filing")?, "subject")?.to_owned();
            let after = self.round()?.join(format!("rulings/{name}.after.json"));
            let duplicate = after.exists() && text(&read_json(&after)?, "outcome")? == "duplicate";
            let interrupted = optional(&self.state, "filing").and_then(Value::as_str) == Some(name);
            entries.push((!interrupted, duplicate, name, subject, after, row));
        }
        // Until an interrupted regrade finishes, its stale batches fail every other check. A duplicate can name a
        // problem that this same round admits.
        entries.sort_by_key(|(waits, duplicate, ..)| (*waits, *duplicate));
        for (_, _, name, subject, after, row) in entries {
            if !audit_ready || !self.fileable(name)? {
                pending.push(s(name));
                continue;
            }
            put(&mut self.state, "filing", s(name))?;
            self.checkpoint()?;
            if !self.file_candidate(&subject, &after)? {
                eprintln!("{name} stays pending: the remaining budget cannot fund its regrade");
                pending.push(s(name));
                continue;
            }
            self.queue_for(&format!("file-{name}"), true, Some(text(row, "target")?))?;
        }
        self.bands()?;
        self.queue("ratified", true)?;
        self.check()?;
        put(&mut self.state, "filing", Value::Null)?;
        put(&mut self.state, "pending", Value::Array(pending))
    }
    pub(super) fn answer_filing(&self, path: &Path) -> R<Value> {
        let result = read_json(path)?;
        let receipt = read_json(&self.round()?.join("ratification.json"))?;
        let answer = pin(path)?;
        match answer_pin(&receipt, path)? {
            Some(saved) if saved.py_eq(&answer) => {}
            Some(_) => return Err("owner answer changed after ratification".into()),
            None => {
                let manifest = read_json(&checked(Path::new("."), field(&receipt, "digest")?)?)?;
                if text(&result, "settled_by")? != "owner"
                    || !list(&manifest, "entries")?.iter().any(|row| {
                        text(row, "name") == text(&result, "ruling")
                            && text(row, "tier") == Ok("owner")
                    })
                {
                    return Err("owner answer missing from ratification".into());
                }
            }
        }
        let outcome = text(&result, "outcome")?;
        let reason = match (
            optional(&result, "ground"),
            optional(&result, "same_fault_as"),
        ) {
            (Some(ground), _) => ground.clone(),
            (None, Some(problem)) => s(format!(
                "The owner selected {outcome} of {}.",
                problem.py_str()
            )),
            (None, None) => s(format!("The owner selected {outcome}.")),
        };
        Ok(obj([
            ("settled_by", s("owner")),
            ("receipt", answer),
            ("receipt_scope", s(indented(&s(outcome)).trim())),
            ("reason", reason),
            (
                "evidence",
                Value::Array(vec![field(&result, "before")?.clone()]),
            ),
        ]))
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
}

impl Pipeline {
    pub(super) fn admission(
        &self,
        ruling: &str,
        subject: &str,
        target: &str,
    ) -> R<(Option<Value>, Value)> {
        let path = self
            .round()?
            .join(format!("cases/{}/admission.json", local(ruling)?));
        let approved =
            optional(&self.auth, "admissions").and_then(|packets| optional(packets, subject));
        let saved = if path.exists() {
            Some(pin(&path)?)
        } else {
            None
        };
        let (supplied, data) = match (approved, saved) {
            (Some(packet), Some(saved)) if !packet.py_eq(&saved) => {
                return Err(format!(
                    "{} differs from the admission packet the authorization names",
                    shown(&path)
                ));
            }
            (Some(packet), _) => (None, read_json(&checked(Path::new("."), packet)?)?),
            (None, Some(saved)) => (Some(saved), read_json(&path)?),
            (None, None) => {
                return Err(format!(
                    "admitting {subject} needs its packet. Save it in {} and repeat the command",
                    shown(&path)
                ));
            }
        };
        let impact = field(&data, "impact")?;
        if text(field(&data, "family")?, "id")? != subject
            || text(impact, "subject")? != subject
            || text(impact, "target")? != target
            || text(impact, "dimension")? != "impact"
        {
            return Err("admission packet does not bind this candidate and impact decision".into());
        }
        for key in ["claims", "rulings"] {
            for new in list(&data, key)? {
                if text(new, "target")? != target
                    || !["family_id", "pre_existing_problem_id"]
                        .iter()
                        .any(|key| text(new, key) == Ok(subject))
                {
                    return Err("claim or credit outside the admitted family".into());
                }
            }
        }
        Ok((supplied, data))
    }
    fn check_filings(&self, decided: &[(Value, Value)]) -> R<()> {
        let mut admitted = BTreeSet::new();
        let mut duplicates = Vec::new();
        for (before, after) in decided {
            let name = text(before, "ruling")?;
            let target = text(before, "target")?;
            match text(after, "outcome")? {
                outcome @ ("problem" | "admitted") => {
                    let subject = text(field(before, "filing")?, "subject")?;
                    self.admission(name, subject, target)?;
                    if outcome == "problem" {
                        admitted.insert((target, subject));
                    }
                }
                "duplicate" => {
                    duplicates.push((name, target, text(after, "same_fault_as")?));
                }
                _ => {}
            }
        }
        for (name, target, problem) in duplicates {
            if !admitted.contains(&(target, problem))
                && !known_problem(Path::new("."), target, problem)?
            {
                return Err(format!(
                    "{name} is a duplicate of {problem}, which is no approved problem of {target}"
                ));
            }
        }
        Ok(())
    }
    pub(super) fn admit_candidate(
        packet: &Value,
        subject: &str,
        outcome: &str,
        id: &Value,
        mut decisions: Value,
        candidates: Value,
    ) -> R<Vec<(&'static str, Value)>> {
        let candidate = list(&candidates, "candidates")?
            .iter()
            .find(|c| text(c, "id") == Ok(subject))
            .ok_or("unknown candidate")?;
        let target = text(candidate, "target")?;
        let mut family = field(packet, "family")?.clone();
        let impact = field(packet, "impact")?;
        rows(&mut decisions, "decisions")?.push(impact.clone());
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
            let decision = list(&decisions, "decisions")?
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
            for new in list(packet, key)? {
                rows(document, key)?.push(new.clone());
            }
        }
        Ok(vec![
            ("adjudications.json", decisions),
            ("references.json", references),
            ("claims.json", claims),
            ("credits.json", credits),
            ("candidates.json", candidates),
        ])
    }
}

pub(super) fn veto_path(root: &Path, name: &str) -> R<PathBuf> {
    Ok(root.join(format!("vetoes/{}.json", local(name)?)))
}

fn answer_pin<'a>(receipt: &'a Value, answer: &Path) -> R<Option<&'a Value>> {
    let path = shown(answer.strip_prefix(".").unwrap_or(answer));
    Ok(list(receipt, "owner_answers")?
        .iter()
        .find(|pin| text(pin, "path") == Ok(&path)))
}

/// Whether `id` is an approved problem of `target` in the checkout at `root`.
pub(crate) fn known_problem(root: &Path, target: &str, id: &str) -> R<bool> {
    let references = read_json(&root.join(CURRENT).join("references.json"))?;
    for task in list(&references, "targets")? {
        if text(task, "target")? == target {
            return Ok(list(task, "families")?.iter().any(|family| {
                text(family, "id") == Ok(id)
                    && field(family, "eligibility")
                        .is_ok_and(|eligibility| text(eligibility, "state") == Ok("approved"))
            }));
        }
    }
    Ok(false)
}
