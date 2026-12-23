"""Remove the pre-2026-12-23 /review-code setups from one edition's registry and current grading record.

Usage: python3 -I prune.py <repo> <git-rev-before-removal> main|last-push [--write]
Reads the registry and records at the revision, so a dry run reproduces dropped.<edition>.json at any time.
"""
import json, subprocess, sys
from pathlib import Path

repo, rev, edition, write = Path(sys.argv[1]), sys.argv[2], sys.argv[3], '--write' in sys.argv
registry_path, current = {'main': ('bench/scoreboard.current.json', 'bench/grading/current'),
                          'last-push': ('bench/scoreboard.last-push.json', 'bench/editions/last-push/grading')}[edition]


def before(path):
    return subprocess.check_output(['git', '-C', str(repo), 'show', f'{rev}:{path}'], text=True)


def save(path, value):
    text = before(path)
    (repo / path).write_text(json.dumps(value, indent=2, ensure_ascii=text.isascii()) + ('\n' if text.endswith('\n') else ''))


def prune_registry(path):
    registry = json.loads(before(path))
    gone = {c['id'] for c in registry['configurations'] if c['method'] == 'review-code'}
    sources = [s for s in registry['sources'] if s['configuration'] in gone]
    registry['configurations'] = [c for c in registry['configurations'] if c['id'] not in gone]
    registry['sources'] = [s for s in registry['sources'] if s['configuration'] not in gone]
    for suite in registry['suites']:
        suite['configurations'] = [c for c in suite['configurations'] if c not in gone]
    return registry, sorted(gone), sources


registry, setups, sources = prune_registry(registry_path)
arms = {(s['run'], s['arm']) for s in sources}
kept_runs = {s['run'] for s in registry['sources']}
attempts = {}


def is_old(review):
    """A run can hold other arms too, so the attempt's own arm decides."""
    path = Path(review['path'])
    attempt = repo / path.parent
    if attempt not in attempts:
        attempts[attempt] = json.loads((attempt / 'attempt.json').read_text())['cell']['arm']
    return ('/'.join(path.parts[1:3]), attempts[attempt]) in arms


grades, claims, adjudications, credits, candidates = (json.loads(before(f'{current}/{n}.json')) for n in ('grades', 'claims', 'adjudications', 'credits', 'candidates'))
removed_runs = {s['run'] for s in sources} - kept_runs
dropped = {'configurations': setups,
           'arms': sorted(f'{run} {arm}' for run, arm in arms), 'removed_runs': sorted(removed_runs),
           'grades.batches': [f"{b['run']}/{b['target']}" for b in grades['batches'] if b['run'] in removed_runs]}
grades['batches'] = [b for b in grades['batches'] if b['run'] not in removed_runs]

stripped, orphans, kept_claims = 0, [], []
for claim in claims['claims']:
    links = [link for link in claim['links'] if not is_old(link['review'])]
    stripped += len(claim['links']) - len(links)
    if links:
        kept_claims.append({**claim, 'links': links})
    else:
        orphans.append(claim['id'])
claims['claims'] = kept_claims
dropped['claims.links_stripped'], dropped['claims'] = stripped, orphans

dropped['credits.rulings'] = [r['id'] for r in credits['rulings'] if is_old(r['review'])]
credits['rulings'] = [r for r in credits['rulings'] if not is_old(r['review'])]

old_candidates = {c['id'] for c in candidates['candidates'] if c['anchors'] and all(is_old(a['review']) for a in c['anchors'])}
dropped['candidates'] = sorted(old_candidates)
anchors = sum(is_old(a['review']) for c in candidates['candidates'] if c['id'] not in old_candidates for a in c['anchors'])
candidates['candidates'] = [{**c, 'anchors': [a for a in c['anchors'] if not is_old(a['review'])]} for c in candidates['candidates'] if c['id'] not in old_candidates]
dropped['candidates.anchors_stripped'] = anchors

gone = set(orphans) | set(dropped['credits.rulings']) | old_candidates
dropped['adjudications.decisions'] = [d['id'] for d in adjudications['decisions'] if d['subject'] in gone]
adjudications['decisions'] = [d for d in adjudications['decisions'] if d['subject'] not in gone]

print(json.dumps({k: (len(v) if isinstance(v, list) else v) for k, v in dropped.items()}, indent=1))
if write:
    save(registry_path, registry)
    for name, value in (('grades', grades), ('claims', claims), ('adjudications', adjudications), ('credits', credits), ('candidates', candidates)):
        save(f'{current}/{name}.json', value)
    (Path(__file__).parent / f'dropped.{edition}.json').write_text(json.dumps(dropped, indent=2) + '\n')
