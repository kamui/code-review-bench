import json, re, sys
d = sys.argv[1]
md = open(d + "/review.md").read()
findings = []
for axis in ("Standards", "Spec"):
    sec = md.split(f"\n## {axis}\n", 1)[1]
    sec = re.split(r"\n## |\n---\n", sec)[0]
    for block in re.split(r"\n(?=\*\*|### )", sec):
        m = re.match(r"\*\*(\d+)\. (.*?)\*\*", block)
        if not m:
            continue
        head = block.split("\n")[0]
        sev = next((s for s in ("Critical", "High", "Medium", "Minor") if m[2].startswith(s)), None)
        if sev is None:
            sev = re.search(r"(\w+) severity", head)[1]
        line = re.search(r"adapters\.py:(\d+)", block)
        why = re.search(r"- \*\*Why it matters:\*\* (.*)", block)
        fix = re.search(r"- \*\*Fix:\*\* (.*)", block)
        findings.append({
            "title": block.strip(), "axis": axis, "file": "src/requests/adapters.py",
            "line": int(line[1]), "severity": sev.lower(),
            "why_it_matters": why[1] if why else None,
            "suggested_fix": fix[1] if fix else None,
        })
json.dump({"status": "complete", "verdict": "not applicable", "findings": findings},
          open(d + "/review.json", "w"), indent=1)
for f in findings:
    print(f["axis"], f["line"], f["severity"], bool(f["why_it_matters"]), bool(f["suggested_fix"]), len(f["title"]))
