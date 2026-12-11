import re, sys, pathlib
skill = pathlib.Path(sys.argv[1]); run_dir = pathlib.Path(sys.argv[2]); run_id = run_dir.name
tmpl_src = (skill / "references/subagent-template.md").read_text().splitlines()
start = next(i for i, l in enumerate(tmpl_src) if l.startswith("You are a specialist code reviewer."))
end = max(i for i, l in enumerate(tmpl_src) if l.strip() == "</review-context>")
template = "\n".join(tmpl_src[start:end + 1])
inp = run_dir / "inputs"
intent = (inp / "intent.txt").read_text().strip()
pr = (inp / "pr-context.txt").read_text().strip()
extra = (inp / "context-extra.txt").read_text()
prior = (inp / "prior-comments.txt").read_text()
files = (run_dir / "files.txt").read_text().strip()
diff = (run_dir / "full.diff").read_text()
scope = (skill / "references/diff-scope.md").read_text().strip()
schema = (skill / "references/findings-schema.json").read_text().strip()
personas = {"correctness": "correctness-reviewer", "testing": "testing-reviewer", "api-contract": "api-contract-reviewer", "adversarial": "adversarial-reviewer", "previous-comments": "previous-comments-reviewer"}
for name, asset in personas.items():
    persona = (skill / f"references/personas/{asset}.md").read_text().strip().replace("<root>", "docs")
    values = {"persona_file": persona, "diff_scope_rules": scope, "schema": schema, "pr_metadata": pr, "run_id": run_id, "run_dir": str(run_dir), "reviewer_name": name, "intent_summary": intent, "file_list": "\n" + files, "diff": diff}
    body = re.sub(r"\{(" + "|".join(values) + r")\}", lambda m: values[m.group(1)], template)
    add = extra.replace("{reviewer_name}", name) + (prior if name == "previous-comments" else "")
    assert body.rstrip().endswith("</review-context>")
    body = body.rstrip()[: -len("</review-context>")] + add + "\n</review-context>\n"
    assert not re.search(r"\{(" + "|".join(values) + r")\}", body), name
    (run_dir / "prompts" / f"{name}.prompt.md").write_text(body)
    print(name, len(body))
