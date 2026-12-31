import json, re, sys
d = sys.argv[1]
text = open(d + '/review.md').read()
body = text.split('\n**Summary:**')[0]
blocks = re.findall(r'^(#### [SP]\d\..*?)(?=^#{2,4} |\Z)', body, re.M | re.S)
F = 'packages/react/src/field/control/FieldControl.tsx'
T = 'packages/react/src/field/control/FieldControl.test.tsx'
meta = {'S1': (F, 110, 'low'), 'S2': (T, 26, 'nit'), 'P1': (F, 118, 'high'), 'P2': (F, 148, 'medium'),
        'P3': (F, 110, 'high'), 'P4': (F, 86, 'low'), 'P5': (F, 142, 'medium'), 'P6': (F, 99, 'medium')}
def field(b, name):
    m = re.search(r'^- \*\*%s:\*\* (.*)$' % name, b, re.M)
    return m.group(1) if m else None
out = []
for b in blocks:
    b = b.rstrip()
    k = b[5:7]
    f, line, sev = meta[k]
    out.append({'title': b, 'file': f, 'line': line, 'severity': sev, 'why_it_matters': field(b, 'Why it matters'),
                'suggested_fix': field(b, 'Suggested fix'), 'axis': 'Standards' if k[0] == 'S' else 'Spec'})
assert len(out) == 8
json.dump({'status': 'complete', 'verdict': 'not applicable', 'findings': out}, open(d + '/review.json', 'w'), indent=2)
print(len(out), [(o['line'], bool(o['why_it_matters']), bool(o['suggested_fix'])) for o in out])
