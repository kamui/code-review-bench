import json, re

text = open("review.md", encoding="utf-8").read()
body = text.split("### Findings\n", 1)[1].split("\n### Five axes", 1)[0]
blocks = [b.strip() for b in re.split(r"(?m)^(?=#### )", body) if b.strip()]
auth = "django/contrib/auth/__init__.py"
base = "django/contrib/auth/base_user.py"
meta = [
    (auth, 213, "Critical",
     "Documented duck-typed user models get an AttributeError and HTTP 500 on any hash mismatch instead of being logged out.",
     "Guard the fallback lookup with hasattr(user, \"get_session_auth_fallback_hash\") and add a test with a user defining only get_session_auth_hash()."),
    (base, 141, "Required",
     "Overridden session hashes get no fallback support, and password-only hashes are accepted through the fallback path.",
     "Document that both methods must be overridden together, or give both one overridable hook that takes secret."),
    ("tests/auth_tests/test_basic.py", 143, "Required",
     "A regression accepting wrong hashes when fallbacks are set would stay green.",
     "Add rejection tests: unrelated fallback keys, and a password change while the old key is in the fallbacks."),
    (auth, 217, "Consider",
     "Overlapping requests on the first hit after rotation can log the user out.",
     "Assign the new hash without cycling the key, or accept the trade-off."),
    (base, 141, "Nit",
     "The singular name and missing docstring obscure that the public method yields several hashes.",
     "Rename to get_session_auth_fallback_hashes() and add a docstring."),
    (auth, 202, "Optional",
     "A conditionally assigned variable makes the control flow harder to follow.",
     "Extract a helper that verifies and, if needed, upgrades the session."),
    (auth, 107, "FYI",
     "Pre-existing: login() on a not-yet-upgraded session flushes its data.",
     None),
]
assert len(blocks) == len(meta)
findings = [
    {"title": b, "file": f, "line": l, "severity": s, "why_it_matters": w, "suggested_fix": x}
    for b, (f, l, s, w, x) in zip(blocks, meta)
]
with open("review.json", "w", encoding="utf-8") as out:
    json.dump({"status": "complete", "verdict": "Request changes", "findings": findings}, out, indent=2)
print(len(findings), [b.splitlines()[0] for b in blocks])
