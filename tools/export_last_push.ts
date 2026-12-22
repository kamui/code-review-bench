import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { linkSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { reused } from '../bench/editions/last-push/research/issue-527-cutoff/reused-sources.v1.json'
import registry from '../bench/scoreboard.last-push.json'

const edition = 'bench/editions/last-push/'
const current = 'bench/grading/current/'
const tool = 'bench/tools/bench-tools'

// Grader receipts pin paths under grading/current. Recreate those paths in an
// isolated view so both editions can use the same validator and exporter.
export function destination(path: string) {
  if (path === 'bench/scoreboard.current.json' || path.startsWith(current)) return null
  if (path === 'bench/scoreboard.last-push.json') return 'bench/scoreboard.current.json'
  if (!path.startsWith(edition)) return path
  const relative = path.slice(edition.length)
  if (relative.startsWith('grading/')) return current + relative.slice('grading/'.length)
  if (relative.startsWith('research/')) return 'docs/' + relative
  if (relative.startsWith('regrading/')) return 'bench/' + relative
  return null
}

// Both editions pin some decision records at one validation path with different bytes.
// The edition's receipts name its own copy, so that copy wins in the isolated view.
export function overlay(paths: string[]) {
  const sources = new Map<string, string>()
  for (const path of paths) {
    const relative = destination(path)
    if (!relative) continue
    const held = sources.get(relative)
    if (held !== undefined && held.startsWith(edition) === path.startsWith(edition)) {
      throw new Error(`${held} and ${path} both map to ${relative}`)
    }
    if (held === undefined || path.startsWith(edition)) sources.set(relative, path)
  }
  return sources
}

function prepare(root: string) {
  const runs = registry.sources.map(source => 'bench/' + source.run)
  const files = execFileSync('git', ['ls-files', '-z', '--', 'docs', 'bench', ':(exclude)bench/runs/**',
    ':(exclude)bench/regrading/**', ':(exclude)bench/grading/current/**'], { encoding: 'utf8', maxBuffer: 16 << 20 })
  const reviews = execFileSync('git', ['ls-files', '-z', '--', ...new Set(runs)], { encoding: 'utf8', maxBuffer: 16 << 20 })
  const directories = new Set<string>()
  for (const [relative, path] of overlay((files + reviews).split('\0').filter(Boolean))) {
    if (!lstatSync(path).isFile()) throw new Error(`Expected a regular file at ${path}`)
    const target = join(root, relative)
    const parent = dirname(target)
    if (!directories.has(parent)) {
      mkdirSync(parent, { recursive: true })
      directories.add(parent)
    }
    linkSync(path, target)
  }
}

function restoreDossiers(root: string) {
  for (const { source, local } of reused) {
    const from = resolve(root, source.path)
    const to = resolve(root, local)
    if (!from.startsWith(root + '/docs/research/') || !to.startsWith(root + '/docs/research/issue-527-cutoff/cases/')) {
      throw new Error('Unexpected last-push dossier path')
    }
    if (createHash('sha256').update(readFileSync(from)).digest('hex') !== source.sha256) {
      throw new Error(`Changed dossier evidence at ${source.path}`)
    }
    mkdirSync(dirname(to), { recursive: true })
    linkSync(from, to)
  }
}

if (import.meta.main) {
  mkdirSync('.cache', { recursive: true })
  const root = mkdtempSync(resolve('.cache/last-push-'))
  const base = (process.env.BASE_PATH || '/').replace(/\/+$/, '')
  const env: NodeJS.ProcessEnv = { ...process.env, BASE_PATH: base + '/last-push/' }
  if (env.BENCH_EVIDENCE_CACHE === 'local') env.BENCH_EVIDENCE_CACHE = resolve('.cache/evidence')
  function run(...args: string[]) {
    execFileSync(tool, [...args, '--root', root], { stdio: 'inherit', env })
  }
  try {
    prepare(root)
    run('evidence', 'fetch', '--scope', 'explorer')
    run('evidence', 'fetch', '--scope', 'verify')
    restoreDossiers(root)
    run('calibration', 'check')
    run('export-explorer', '--public', resolve('public/last-push'))
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}
