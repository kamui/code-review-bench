import { describe, expect, test } from 'bun:test'
import { MantineProvider } from '@mantine/core'
import { createMemoryHistory, createRootRoute, createRouter, RouterContextProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import type { Dataset } from '../lib/data'
import { assessment, build, claim, claims, family, preExistingScorecardFixture, remedy, review, scorecardFixture, task } from '../lib/fixture'
import { summarize } from '../lib/metrics'
import type { DetectionView } from '../lib/metrics'
import { leaderboard, matched, scorecard } from '../lib/scoring'
import { Chart, compactSetupLabel, setupParts } from './Chart'
import { PreExistingCatalog } from './EvidenceDrawer'
import { CoverageMatrix, Dashboard } from './Explorer'
import type { Page } from './SiteHeader'
import { scorecardTabs } from '../lib/view'
import type { ExplorerSearch } from '../lib/view'
import { MethodologyViews } from './MethodologyViews'
import { Overview } from './Overview'
import { firstLine, Markdown } from './Reading'
import { SeriousMisses } from './SeriousMisses'

const now = new Date('2026-10-03T12:00:00Z')
const text = (markup: string) => markup.replace(/<style[\s\S]*?<\/style>/g, '').replace(/<[^>]+>/g, ' ').replace(/&#x27;/g, "'").replace(/&amp;/g, '&').replace(/\s+/g, ' ')
const card = (dataset: Dataset, id: string) => scorecard(dataset, id, { taskIds: dataset.tasks.map(item => item.id), concern: null })
const router = createRouter({ routeTree: createRootRoute(), history: createMemoryHistory() })
const markup = (dataset: Dataset, view: Page, search: ExplorerSearch = {}) => renderToStaticMarkup(<RouterContextProvider router={router}><MantineProvider>
  <Dashboard dataset={dataset} page={view} search={search} onSearch={() => {}} now={now} /></MantineProvider></RouterContextProvider>)
const page = (dataset: Dataset) => text(`${markup(dataset, 'scorecard', { dimension: 'table' })} ${markup(dataset, 'tasks')}`)

function chart(dataset: Dataset, detection: DetectionView, view: 'setups' | 'tradeoff' = 'setups', axis: 'cost' | 'refuted' = 'cost', omit: string[] = [], highlight: 'minimums' | 'frontier' | null = null) {
  const selected = dataset.configurations.filter(configuration => !configuration.experimental && !omit.includes(configuration.id))
  const board = leaderboard(dataset, { selected: selected.map(configuration => configuration.id), candidateTaskIds: dataset.tasks.map(item => item.id), concern: null })
  const common = matched(dataset, selected.map(configuration => configuration.id), board.selection, 'refuted')
  const summaries = selected.flatMap(configuration => board.cards.flatMap(card => {
    const refuted = common.rows.find(row => row.configurationId === configuration.id)
    return card.configurationId === configuration.id && refuted ? [summarize(configuration, card, detection, refuted.equalPr)] : []
  }))
  return text(renderToStaticMarkup(<MantineProvider><Chart summaries={summaries} detection={detection} matching={{ included: common.included.length, excluded: common.excluded.length }}
    axis={axis} view={view} highlight={highlight} onSelect={() => {}} /></MantineProvider>))
}

function panels(dataset: Dataset, taskIds = dataset.tasks.map(item => item.id)) {
  const selected = dataset.configurations.filter(configuration => !configuration.experimental)
  const board = leaderboard(dataset, { selected: selected.map(configuration => configuration.id), candidateTaskIds: taskIds, concern: null })
  return scorecardTabs.map(tab => text(renderToStaticMarkup(<MantineProvider><MethodologyViews dataset={dataset} configurations={selected} cards={board.cards}
    selection={board.selection} detection={{ band: 'serious', estimator: 'equalProblem' }} now={now} onInspect={() => {}} tab={tab} onTab={() => {}} onCompare={() => {}} /></MantineProvider>))).join(' ')
}

describe('scorecard page on the fixture', () => {
  const fixture = scorecardFixture()
  const rendered = `${page(fixture)} ${panels(fixture)}`

  test('keeps the common comparisons visible and names the selected extra measure', () => {
    const nav = (dimension: ExplorerSearch['dimension']) => text(markup(fixture, 'scorecard', { dimension }).split('class="dimension-nav"')[1]?.split('role="tabpanel"')[0] ?? '')
    const primary = 'Detection Reliability Cost and time Compare setups Full table'
    expect(nav('detection')).toContain(`${primary} More measures`)
    expect(nav('misses')).toContain(`${primary} Serious misses More measures`)
  })

  test('shows the three separate measures for the two setups before the detection gap', () => {
    const comparison = markup(fixture, 'scorecard', { dimension: 'comparison' })
    const summary = comparison.split('aria-label="Setup comparison"')[1]?.split('</table>')[0] ?? ''
    expect(text(summary)).toContain('Serious problems found problems weighted equally')
    expect(text(summary)).toContain('Cost per trial')
    expect(text(summary)).toContain('Refuted or unproven Share of reviews with such a claim')
    expect(text(summary)).toContain('Median time Completed trials')
    expect(text(summary)).toContain('Usable reviews The rest count as catching nothing')
    expect(summary.match(/<td\b/g)).toHaveLength(10)
    expect(text(comparison)).toContain('Detection gap')
  })

  test('a comparison states its basis, stays provisional on one PR, and says no verdict yet when evidence is missing', () => {
    const subject = task('pr', [family('s', 'serious')])
    const verdict = (recoveries: Parameters<typeof review>[1]) => text(markup(build([subject], {
      a: [[subject, [review(subject, ['s'])]]], b: [[subject, [review(subject, recoveries)]]],
    }), 'scorecard', { dimension: 'comparison' }).split('compare-verdict')[1] ?? '')
    expect(verdict([])).toContain('Serious problems: provisional, prefers a, from 1 serious problem on 1 shared PR. Every serious problem compared is on one PR.')
    const quiet = task('quiet', [family('m', 'other-material')])
    const pair = build([subject, quiet], { a: [[subject, [review(subject, ['s'])]], [quiet, [review(quiet, ['m'])]]], b: [[subject, [review(subject, [])]], [quiet, [review(quiet, [])]]] })
    for (const band of ['serious', 'all', 'other-material'] as const) expect(text(markup(pair, 'scorecard', { dimension: 'comparison', band })))
      .toContain('from 1 serious problem on 1 shared PR. Every serious problem compared is on one PR.')
    const pending = build([subject], { a: [[subject, [{ attempts: [], pending: true }]]], b: [[subject, [review(subject, ['s'])]]] })
    const held = text(markup(pending, 'scorecard', { dimension: 'comparison' }))
    expect(held).toContain('no verdict yet')
    expect(held).not.toContain('no clear preference')
  })

  test('two setups of one model that find the same share are listed by the cheaper one', () => {
    const subject = task('pr', [family('s', 'serious')])
    const tied = (cost: number) => [[subject, [review(subject, ['s'], { cost })]]] as Parameters<typeof build>[1][string]
    const dataset = build([subject], { dear: tied(3), cheap: tied(1) })
    for (const configuration of dataset.configurations) configuration.models = ['same']
    expect(chart(dataset, { band: 'serious', estimator: 'equalProblem' }, 'tradeoff')).toContain('100.0% $1.00')
  })

  test('labels scrollable data regions and keeps the visible setup name available to voice control', () => {
    const home = markup(fixture, 'scorecard')
    expect(home).toMatch(/tabindex="0" role="region" aria-label="Detection by impact band and average, scroll for more columns"/)
    expect(home).toContain('class="text-button measure-setup" aria-description="Inspect evidence"')
    expect(home).not.toMatch(/class="text-button measure-setup"[^>]*aria-label=/)
  })

  test('offers a chart shortcut for a pair and a way back from the comparison', () => {
    const shortcut = 'class="text-button chart-compare"'
    expect(markup(fixture, 'scorecard', { setups: 'steady,risky' })).toContain(shortcut)
    expect(markup(fixture, 'scorecard', { setups: 'steady' })).not.toContain(shortcut)
    expect(markup(fixture, 'scorecard', { dimension: 'comparison' })).toContain('class="measure-link" href="#measure-lead"')
  })

  test('places the setup pickers over the values and only offers to plot a measurable pair', () => {
    const pair = (compareB: string) => markup(fixture, 'scorecard', { dimension: 'comparison', compareA: 'steady', compareB })
    const available = pair('risky')
    const header = available.split('aria-label="Setup comparison"')[1]?.split('</thead>')[0] ?? ''
    expect(text(header)).toMatch(/Setup A .*Fixture A.*Setup B .*Fixture A/)
    expect(available).toContain('Plot A/B')
    expect(pair('waiting')).not.toContain('Plot A/B')
    expect(text(markup(fixture, 'scorecard', { setups: 'steady', dimension: 'comparison' }))).toContain('Include at least two setups')
  })

  test('shows per-PR evidence in the same direction as the selected pair', () => {
    const gap = (compareA: string, compareB: string) => {
      const html = markup(fixture, 'scorecard', { dimension: 'comparison', compareA, compareB })
      const plot = html.split('class="delta-plot"')[1]?.split('</ul>')[0] ?? ''
      expect(plot.match(/aria-description="Inspect pull request evidence"/g)).toHaveLength(2)
      return text(plot)
    }
    expect(gap('steady', 'selective')).toContain('+100.0 points')
    expect(gap('selective', 'steady')).toContain('−100.0 points')
  })

  test('a shared comparison keeps its pair and never shows a gap for a setup the link did not name', () => {
    const shared = (compareA?: string, compareB?: string) => text(markup(fixture, 'scorecard', { dimension: 'comparison', setups: 'steady,risky', compareA, compareB })
      .split('class="pair-details')[1] ?? '')
    expect(shared()).toContain('Detection gap')
    expect(shared('steady', 'risky')).toContain('Detection gap')
    expect(shared('steady', 'risky')).not.toBe(shared('risky', 'steady'))
    for (const [a, b, notice] of [['steady', 'gone', 'setup B isn’t in these results'], ['gone', 'risky', 'setup A isn’t in these results'],
      ['steady', 'waiting', 'Filters hide setup B'], ['risky', 'risky', 'Choose setup B'], ['steady', undefined, 'Choose setup B']] as const) {
      const page = shared(a, b)
      expect(page).toContain(notice)
      expect(page).toContain('Choose a setup')
      expect(page).not.toContain('Detection gap')
      expect(page).not.toContain('Swap A/B')
    }
  })

  test('shows both averages for every band, serious-caught rates and repeated serious misses without a blended score', () => {
    for (const heading of ['Serious, per problem', 'Serious, per PR', 'Other material, per problem', 'Unknown impact, per PR', 'All references, per problem',
      'All labelled serious caught', 'Repeated serious misses']) expect(rendered).toContain(heading)
    expect(rendered).toContain('Approved references on the selected PRs: 3 serious · 3 other material · 3 unknown impact · 9 all references. 1 more awaits an eligibility ruling.')
    for (const retired of ['Findings score', 'findings score', '80%', 'Best tradeoff', 'Highest', 'Cheapest', 'Critical', 'leaderboard', 'Ranking'])
      expect(rendered).not.toContain(retired)
  })

  test('states every unavailable value with its reason and how many values it explains', () => {
    for (const reason of ['No admitted reviews.', '1 scheduled trial awaits execution.', '1 admitted review awaits assessment.', 'Ran 2 of 6 selected PRs.',
      'No admitted reviews on audited controls.']) expect(rendered).toMatch(new RegExp(`Unavailable \\d+ : ${reason.replace('.', '\\.')}`))
    expect(rendered).toMatch(/No admitted reviews\. \(\d+ values\)/)
    expect(rendered).toContain('v1 preview')
    expect(rendered).toContain('Fixture data for interface checks, not benchmark evidence. 92 of 93 admitted reviews are assessed.')
    expect(rendered).not.toContain('Current v1')
  })

  test('the serious-miss drill-down puts setups grouped by skill against serious problems grouped by PR, one dot per run', () => {
    expect(rendered).toContain('Serious references not caught All models Fixture A · 2 methods Fixture B · 2 methods Fixture C · 2 methods Each setup reviewed each PR 3 times; each dot is one run, in run order.')
    expect(rendered).toContain('Caught Not caught, including a failed run that produced no review Not determined yet: ungraded, unresolved or pending Not caught in two or more runs Show problems no setup missed (0)')
    expect(rendered).toContain('Serious problem ce-code-review Claude built-in Fixture A Fixture B Fixture C Fixture A Fixture B Fixture C example/payments #101 Bug fix TypeScript Retry handling in a payment client 2 serious problems Refund applied twice Functional Webhook signature unchecked Security example/queue #202')
    expect(rendered).not.toContain('Observed not caught / scheduled trials')
    const markup = renderToStaticMarkup(<MantineProvider><SeriousMisses dataset={fixture} configurations={fixture.configurations.filter(item => !item.experimental)}
      cards={leaderboard(fixture, { selected: fixture.configurations.map(item => item.id), candidateTaskIds: fixture.tasks.map(item => item.id), concern: null }).cards}
      selection={{ taskIds: fixture.tasks.map(item => item.id), concern: null }} onInspect={() => {}} /></MantineProvider>)
    for (const label of ['ce-code-review · Fixture B, run 2 of 3: Failed: this run produced no review, which counts as not caught. Open this review.',
      'ce-code-review · Fixture C, run 2 of 3: Not determined yet: this review awaits assessment. Open this review.',
      'Claude built-in · Fixture B, run 3 of 3: Not determined yet: this run is pending. Open this review.', 'Claude built-in · Fixture A, run 1 of 3: Caught. Open this review.'])
      expect(markup).toContain(`aria-label="${label}"`)
    expect(markup.match(/miss-repeated/g)).toHaveLength(6)
  })

  test('the drill-down hides problems no shown setup missed, says when one has no concern tag and when a setup did not run the PR', () => {
    const subject = task('pr', [family('found', 'serious', { shortLabel: 'Found by all', title: 'A problem every setup found' }),
      family('lost', 'serious', { shortLabel: 'Missed once', title: 'A problem one run missed', concerns: [] })], 'known-problems', { repo: 'example/pr', pr: 7 })
    const dataset = build([subject], {
      high: [[subject, [review(subject, ['found']), review(subject, ['found', 'lost'])]]],
      low: [[subject, [review(subject, ['found', 'lost']), review(subject, ['found', 'lost']), { attempts: [], pending: true }]]],
      other: [], },
    { configurations: { high: { short: 'Claude built-in / Model / High' }, low: { short: 'Claude built-in / Model / Low' }, other: { short: '/skill / Other / High' } } })
    const markup = renderToStaticMarkup(<MantineProvider><SeriousMisses dataset={dataset} configurations={dataset.configurations} cards={dataset.configurations.map(item => card(dataset, item.id))}
      selection={{ taskIds: ['pr'], concern: null }} onInspect={() => {}} /></MantineProvider>)
    const shown = text(markup)
    expect(shown).toContain('All models Model · 1 method Other · 1 method Each dot is one scheduled run of a setup on that PR, in run order.')
    expect(shown).toContain('Show problems no setup missed (1)')
    expect(shown).toContain('Serious problem /skill Claude built-in Other Model · High Model · Low example/pr #7')
    expect(shown).toContain('2 serious problems Missed once No concern tag Not run')
    expect(shown).not.toContain('Found by all')
    expect(markup).toContain('aria-label="Claude built-in · Model · Low, run 3 of 3: Not determined yet: this run is pending."')
    expect(markup).not.toContain('this run is pending. Open this review.')
  })

  test('qualifies harm bounds by final admission and reports pending cohorts as observed exposure', () => {
    const subject = task('pr', [family('s', 'serious')])
    const unsafe = review(subject, ['s'], { assessment: assessment(subject, ['s'], { recommendations: [remedy('r', ['c-s'], 'unsafe')] }) })
    const pending = panels(build([subject], { waiting: [[subject, [unsafe, { attempts: [], pending: true }]]] }))
    expect(pending).toContain('Only when admission is final and no trial is pending are unsafe recommendations per admitted review a lower bound')
    expect(pending).toContain('Pending cohorts show observed counts and assessed exposure without a final-cohort bound.')
    expect(pending).toContain('1 unsafe among 1 assessed remedies so far. 1 scheduled trial awaits execution. Admission is not final.')
    expect(pending).not.toContain('At least')
  })

  test('keeps delivery, selective admission, unassessed safety, unaudited controls and candidates explicit', () => {
    expect(rendered).toContain('1 Stopped attempt awaits replacement.')
    expect(rendered).toContain('2 harness-invalid: audit')
    expect(rendered).toContain('Matched PRs admitted only in part')
    expect(rendered).toContain('Safety, unassessed')
    expect(rendered).toMatch(/Min 0\.17/)
    expect(rendered).toContain('example/empty #505 : unaudited. No audit has been performed')
    expect(rendered).toContain('example/novel #606 : provisional. Independently audited; a novel candidate awaits a ruling')
    expect(rendered).toContain('Empty register, unaudited')
    expect(rendered).toContain('example/novel #606 13 days since 2026-09-20 A cache key omits the tenant and can serve another tenant\'s entry.')
    expect(rendered).toContain('Read from the diff only; no reproduction was run.')
    expect(rendered).toContain('Pending candidates (2)')
    expect(rendered).toContain('Setups also differ in client, network access, sandbox')
  })

  test('an effort every setup shares is stated once, not on each setup', () => {
    const scorecard = page(fixture)
    expect(scorecard).toContain('Every setup runs at high reasoning effort.')
    expect(scorecard).toContain('Claude built-in Fixture A')
    expect(scorecard).not.toMatch(/Fixture [ABC] · High/)
  })

  test('shows claim labels per admitted review, each suggestion kind apart, and why a setup has none', () => {
    const subject = task('pr', [family('s', 'serious')])
    const labelled = claims(subject, [claim('c-s', 'eligible', { nativeOutcome: 'problem', familyId: 's' }),
      claim('tip', 'advisory', { nativeOutcome: 'suggestion', kind: 'known-cause' }), claim('wrong', 'refuted', { nativeOutcome: 'refuted' })])
    const shown = panels(build([subject], { labelled: [[subject, [labelled]]], older: [[subject, [claims(subject, [claim('old', 'advisory')])]]] }))
    expect(shown).toContain('Suggestion: relied on, not promised Suggestion: cause of a known problem Outside this change Refuted Unproven Unresolved '
      + 'Problem, serious Problem, other material Problem, unknown impact labelled 1.00 0.00 0.00 0.00 0.00 0.00 0.00 1.00 0.00 1.00 0.00 0.00')
    expect(shown).toContain('older Unavailable 1 : 1 admitted review was graded before these labels.')
    for (const retired of ['Advisory claims', 'Non-material observations']) expect(shown).not.toContain(retired)
  })

  test('the task catalog mean says how many selected setups it covers and why the others are left out', () => {
    expect(rendered).toContain('54.2% Mean of 4 of 6 selected setups. Not included: 1 scheduled trial awaits execution. (1 setup) 1 admitted review awaits assessment. (1 setup)')
    expect(rendered).toContain('Unavailable No references in this band. Included')
  })

  test('keeps the task catalog on its own page, reached from the navigation and the filter chips', () => {
    const scorecard = markup(fixture, 'scorecard'), tasks = markup(fixture, 'tasks')
    expect(text(scorecard)).toContain('The scorecard')
    expect(text(scorecard)).not.toContain('Explore the tasks')
    expect(text(tasks)).toContain('Explore the tasks')
    for (const heading of ['The scorecard', 'How the benchmark is run and judged', 'PR tasks']) expect(text(tasks)).not.toContain(heading)
    for (const rendered of [scorecard, tasks]) expect(rendered).toContain('<a href="/tasks"')
    expect(tasks).toContain('href="/#scorecard"')
  })

  test('coverage counts only approved references, includes every concern and makes no comparability claim', () => {
    const subject = task('coverage', [family('approved', 'serious', { concerns: ['Compatibility'] }), family('untagged', 'serious', { concerns: [] }),
      family('pending', 'unknown', { eligibility: 'pending', concerns: ['Compatibility'] })], 'known-problems',
    { profile: { areas: [], technologies: [], changeKinds: [], concerns: ['Compatibility'] } })
    const dataset = build([subject], { a: [[subject, [review(subject, ['approved'])]]] })
    const shown = text(renderToStaticMarkup(<MantineProvider><CoverageMatrix tasks={dataset.tasks} /></MantineProvider>))
    expect(shown).toContain('Approved problems with this tag')
    expect(shown).toContain('Compatibility 1 of 1 1')
    expect(shown).toContain('No tag 0 of 1 1')
    expect(shown).not.toContain('Enough to compare')
    expect(shown).not.toContain('Comparable?')
    expect(text(markup(dataset, 'tasks'))).toContain('2 problems 1 awaiting eligibility')
    expect(renderToStaticMarkup(<MantineProvider><CoverageMatrix tasks={[]} /></MantineProvider>)).not.toContain('NaN')
  })

  test('notes the CE peer once in the method list and on each CE overview and table row, and never for a built-in', () => {
    const scorecardPage = text(markup(fixture, 'scorecard', { dimension: 'table' }))
    const ce = fixture.configurations.filter(configuration => configuration.method === 'ce-code-review')
    const overviewRows = ce.filter(configuration => !configuration.experimental).length
    expect(scorecardPage.match(/Cross-model peer off \(single provider\)/g)?.length).toBe(1 + overviewRows + ce.length)
    expect(scorecardPage).not.toContain('Cross-model peer none')
  })

  test('derives the hero counts from the whole export, experiments included', () => {
    expect(rendered).toContain('Benchmark totals PR tasks 6 provisional problems 10 review methods 2 models tested 4')
  })

  test('opens the last-push edition separately with experiments included', () => {
    const main = markup(fixture, 'scorecard', { setups: 'steady', models: 'fixture-a' })
    expect(main).not.toContain('edition=last-push')
    expect(markup(fixture, 'methodology')).toContain('href="/?edition=last-push"')
    expect(text(main)).toContain('Review setups (1/6)')
    expect(text(main)).toContain('Fixture D appears only in the full table, as an experiment.')
    const lastPush = markup(fixture, 'scorecard', { edition: 'last-push' })
    expect(text(lastPush)).toContain('Review setups (7/7)')
    expect(text(lastPush)).not.toContain('only in the full table')
    expect(text(lastPush)).toContain('information available at the last push')
    expect(lastPush).toMatch(/href="\/"[^>]*>Back to the main scorecard<\/a>/)
  })

  test('keeps methodology, audit and data download specific to the selected edition', () => {
    const main = markup(fixture, 'methodology')
    expect(main).toContain('href="/data/benchmark.json"')
    expect(main).toContain('graded samples of the judgments again')
    expect(main).not.toContain('538 judgments')
    const lastPush = markup(fixture, 'methodology', { edition: 'last-push' })
    expect(lastPush).toContain('href="/last-push/data/benchmark.json"')
    expect(lastPush).toContain('538 judgments')
    expect(lastPush).not.toContain('graded samples of the judgments again')
  })

  test('calls approved references known problems while reviews are ungraded and the audit is open', () => {
    const subject = task('pr', [family('f')])
    const ungraded = build([subject], { a: [[subject, [review(subject, null)]]] }, { audit: 'unassessed', coverage: { requiredReviews: 1, complete: false, reason: 'Ungraded.' } })
    expect(page(ungraded)).toContain('PR tasks 1 known problems 1 review methods 1 models tested 1')
  })
})

describe('pre-existing problems raised on the fixture', () => {
  test('the task catalog and evidence catalog expose pre-existing problems separately from references', () => {
    const fixture = preExistingScorecardFixture()
    expect(text(markup(fixture, 'tasks')).match(/1 pre-existing problem/g)).toHaveLength(2)
    const subject = fixture.tasks.find(task => task.id === 'audited')
    if (!subject?.preExistingProblems?.[0]) throw new Error('Fixture lacks the pre-existing problem')
    const shown = renderToStaticMarkup(<MantineProvider><PreExistingCatalog task={subject} /></MantineProvider>)
    for (const value of ['Approved pre-existing problems', 'silence creates no miss', 'OP-fixture / Impact Serious',
      'Pre-existing truncation loses a character'])
      expect(text(shown)).toContain(value)
    expect(renderToStaticMarkup(<MantineProvider><PreExistingCatalog task={task('empty', [])} /></MantineProvider>)).not.toContain('Approved pre-existing problems')
  })

  const fixture = preExistingScorecardFixture()
  const columns = 'Setup Approved catalog Times raised Distinct problems raised Reviews that raised one Observed raised Reviews graded / usable Unresolved Pending candidates'

  test('gives each count separately for serious and for other-material problems', () => {
    const rendered = panels(fixture, ['payments', 'queue', 'docs', 'audited', 'empty'])
    expect(rendered).toContain(`Serious pre-existing problems Swipe sideways for all 9 columns ${columns} ce-code-review / Fixture A / High 1 Unavailable 1 : Whether a pre-existing problem was raised is unresolved.`)
    expect(rendered).toContain('ce-code-review / Fixture B / High 1 0 0 0 0 3 / 3 0 0 Claude built-in / Fixture C')
    expect(rendered).toContain('Claude built-in / Fixture A / High 1 3 1 3 3 3 / 3 0 0 ce-code-review / Fixture B')
    expect(rendered).toContain(`Other material pre-existing problems Swipe sideways for all 9 columns ${columns} ce-code-review / Fixture A / High 1 0 0 0 0 3 / 3 0 0 Claude built-in / Fixture A / High 1 2 1 2 2 3 / 3 0 0 ce-code-review / Fixture B / High 1 1 1 1 1 3 / 3 0 0`)
    expect(rendered).toContain('Claude built-in / Fixture A / High 1 2 1 2 2 3 / 3 0 0 ce-code-review / Fixture B')
    for (const note of ['Whether a pre-existing problem was raised is unresolved. (3 values)', 'No admitted reviews for the pre-existing-problem catalog. (3 values)', 'Admitted reviews await pre-existing-problem assessment. (3 values)']) expect(rendered).toContain(note)
    expect(rendered).toContain('Claude built-in / Fixture B / High 1 0 0 0 0 3 / 3 0 0')
    expect(rendered).toContain('Claude built-in / Fixture C / High 1 Unavailable 1 : No admitted reviews for the pre-existing-problem catalog.')
  })

  test('withholds the final counts while a candidate awaits admission, for a label with no problem and for a selection with none', () => {
    const pending = panels(fixture)
    expect(pending).toContain('Claude built-in / Fixture A / High 1 Unavailable 2 : Pre-existing-problem candidates await admission. Unavailable 2 : Pre-existing-problem candidates await admission. Unavailable 2 : Pre-existing-problem candidates await admission. 3 3 / 3 0 1')
    expect(pending).toContain('Pre-existing-problem candidates await admission. (15 values)')
    expect(panels(fixture, ['audited'])).toContain('No approved pre-existing problem in this selection is labelled other-material. (18 values)')
    expect(panels(fixture, ['payments', 'docs']).split('No approved pre-existing problems in this selection. (18 values)')).toHaveLength(3)
  })

  test('the controls table says refuted or unproven', () => {
    const rendered = panels(fixture)
    for (const heading of ['Usable control reviews', 'Without a refuted or unproven claim', 'With a refuted or unproven claim', 'With an unresolved claim']) expect(rendered).toContain(heading)
    expect(rendered).not.toContain('refuted or unsupported')
  })
})

describe('overview', () => {
  const fixture = scorecardFixture()
  const dashboard = markup(fixture, 'scorecard')
  const shown = text(dashboard)
  const setups = (rendered: string) => [...rendered.matchAll(/class="text-button measure-setup".*?<strong>(.*?)<\/strong>.*?class="measure-model">(.*?)<\/span>/g)]
    .map(([, method, model]) => `${method} / ${text(model!).trim().replace(/(?:&nbsp;|\s)*· /, ' / ')}`)
  const selected = fixture.configurations.filter(configuration => !configuration.experimental)
  const board = leaderboard(fixture, { selected: selected.map(item => item.id), candidateTaskIds: fixture.tasks.map(item => item.id), concern: null })
  const summaries = selected.flatMap(configuration => board.cards.flatMap(card => card.configurationId === configuration.id
    ? [summarize(configuration, card, { band: 'all', estimator: 'equalProblem' }, { kind: 'unavailable', reason: 'Not compared.' })] : []))
  const overview = renderToStaticMarkup(<MantineProvider><Overview summaries={summaries} detection={{ band: 'all', estimator: 'equalProblem' }} axis="cost"
    matching={{ included: 0, excluded: 0 }} basis={{ problems: 9, withProblems: 1, known: 9, prs: 6, awaiting: 0 }} onSelect={() => {}} /></MantineProvider>)
  const measureCards = overview.slice(overview.indexOf('</section>', overview.indexOf('id="measure-lead"')))
  const card = (index: number) => setups(measureCards).slice(index * selected.length, (index + 1) * selected.length)

  test('leads with cost and shows refuted or unproven claims in the second chart', () => {
    expect(shown).toContain('Cost vs Serious problems found')
    expect(shown).toContain('Refuted or unproven vs Serious problems found')
    expect(overview).toMatch(/class="comparison-head".*?<p>Share of admitted reviews with at least one refuted or unproven claim\.<\/p>/)
    expect(shown).toContain('Charts side by side')
    expect(markup(fixture, 'scorecard')).toContain('value="Refuted or unproven"')
    expect(text(overview)).toContain('The 9 known problems weigh the same, so one problem caught in every review is 11.1 points.')
  })

  test('keeps cost first when the plotted measure is paired with it', () => {
    const linked = markup(fixture, 'scorecard', { axis: 'refuted' })
    expect(linked).toMatch(/Cost vs Serious problems found.*value="Refuted claims per review"/s)
    expect(linked).toContain('aria-label="Second chart measure"')
    expect(text(linked)).toContain('Find model Values')
    expect(text(linked)).toContain('Found Cost Refuted/review')
    expect(text(linked)).toContain('Refuted claims per review vs Serious problems found')
    for (const axis of ['time', 'tokens'] as const) {
      expect(text(markup(fixture, 'scorecard', { axis }))).toContain('Find model Values')
    }
    expect(linked.match(/class="comparison-head".*?<\/header>/)?.[0]).not.toContain('Share of admitted reviews')
  })

  test('the desktop cost key shows affected reviews even when the second chart shows time', () => {
    const stacked = renderToStaticMarkup(<MantineProvider><Chart summaries={summaries} detection={{ band: 'all', estimator: 'equalProblem' }}
      axis="cost" beside="time" view="tradeoff" sharedKey={false} matching={{ included: 0, excluded: 0 }} onSelect={() => {}}
      chosen={selected.slice(0, 2)} onPick={() => {}} onCompare={() => {}} /></MantineProvider>)
    const keys = stacked.match(/<aside class="method-key".*?<\/aside>/g) ?? []
    expect(keys).toHaveLength(2)
    expect(text(keys[0]!)).toContain('Found Cost Refuted or unproven')
    expect(keys[0]).toContain('aria-label="Found, sort ascending"')
    expect(keys[0]).toContain('aria-label="Cost, sort ascending"')
    expect(keys[1]).not.toContain('class="key-sort"')
    expect(keys[0]).toContain('aria-label="What does refuted or unproven mean?"')
    expect(keys[0]).toContain('aria-label="Compare A/B"')
    expect(keys[0]?.match(/from comparison"/g)).toHaveLength(2)
    expect(text(keys[1]!)).toContain('Found Time')
    expect(text(keys[1]!)).toContain('Values are for each model’s highest-detection setup.')
    expect(text(keys[1]!)).not.toContain('and its cost')
    expect(keys[1]).not.toContain('Compare A/B')
  })

  test('side by side shares one model key with both measures', () => {
    const paired = renderToStaticMarkup(<MantineProvider><Chart summaries={summaries} detection={{ band: 'all', estimator: 'equalProblem' }}
      axis="cost" view="tradeoff" paired matching={{ included: 0, excluded: 0 }} onSelect={() => {}} /></MantineProvider>)
    expect(paired.match(/class="method-key"/g)).toHaveLength(1)
    expect(text(paired)).toMatch(/\d+ models plotted Method Found Cost per trial Refuted or unproven/)
    expect(paired).not.toContain('href="#measure-lead"')
    expect(overview.match(/class="method-key"/g)).toHaveLength(1)
  })

  test('defaults to model lines and groups the same charts by method on request', () => {
    const main = markup(fixture, 'scorecard')
    expect(main).toContain('checked="" value="model"')
    expect(main).toContain('aria-label="Lines connect methods tested with the same model"')
    expect(text(main)).toContain('Values are for each model’s highest-detection setup.')
    expect(text(main)).toContain('This is the share of admitted reviews with at least one refuted or unproven claim.')
    expect(text(main)).toMatch(/Models · (\d+) plotted .*?\1 of 4 models plotted/)
    expect(text(main)).not.toContain('By setup')
    expect(text(overview)).toContain('Lines connect tested methods for the same model')
    expect(text(overview)).toContain('9 known problems in 1 of 6 shared PRs · weighted equally')
    expect(text(overview)).toContain('Find model Values')
    expect(overview.match(/<details class="key-help".*?<\/details>/)?.[0]).toContain('Min means actual cost may be higher.')
    expect(overview).toContain('href="#measure-lead" aria-label="Back to cost chart"')
    expect(overview).toContain('id="measure-lead" tabindex="-1"')
    expect(overview).toMatch(/aria-expanded="false" aria-description="[^"]+Compare \d+ setups"/)
    expect(overview).toMatch(/aria-pressed="false" aria-expanded="false" aria-description="[^"]+Highlight model"/)
    expect(text(overview)).toContain('Select a model to compare its setups in the key and on the plot.')
    expect(text(overview)).toContain('One dot per setup. Labels appear where they fit. Lines connect the same model.')
    expect(text(overview)).toMatch(/\d+ of \d+ costs may be higher/)
    expect(main.match(/Fixture D appears only in the full table/g)).toHaveLength(1)
    expect(main.match(/class="method-key".*?<\/aside>/)?.[0]).not.toContain('only in the full table')
    expect(text(overview)).toContain('Most found and lowest recorded cost for each model')
    const methods = markup(fixture, 'scorecard', { chart: 'skills' })
    expect(methods).toContain('checked="" value="method"')
    expect(methods).toContain('aria-label="Lines connect models tested with the same method"')
    expect(text(methods)).toContain('Find method Values')
    expect(text(methods)).toContain('Press Escape to clear the group.')
    expect(text(methods)).toContain('2 methods plotted')
    expect(text(methods)).toContain('Values are for each method’s highest-detection setup.')
    expect(text(methods)).toContain('Lines connect tested models for the same method')
    for (const rendered of [main, methods]) {
      expect(rendered).toContain('Cost vs Serious problems found')
      expect(rendered).toContain('Refuted or unproven vs Serious problems found')
    }
  })

  test('leaves the edition out of an experiment’s name when removing a shared effort', () => {
    const configuration = { ...fixture.configurations[0]!, experimental: true, method: 'review-code',
      reviewEdition: 'r2', short: '/review-code r2 / Sonnet 5.5 / High' }
    const { method, model } = setupParts(configuration)
    expect(method).toBe('/review-code')
    expect(compactSetupLabel(configuration)).toBe('/review-code · Sonnet 5.5 · High')
    expect(compactSetupLabel({ ...configuration, method: 'thermo-nuclear-review', short: '/thermo-nuclear-review / Gemini 4 Neon / High' }))
      .toBe('Thermo · Gemini 4 Neon · High')
    expect(setupParts({ ...configuration, short: `${method} / ${model}` }).method).toBe(method)
  })

  test('counts one published method across separately plotted experiment revisions', () => {
    const subject = task('pr', [family('s', 'serious')])
    const dataset = build([subject], {
      baseline: [[subject, [review(subject, ['s'])]]],
      early: [[subject, [review(subject, ['s'])]]],
      late: [[subject, [review(subject, ['s'])]]],
    }, { experimental: ['early', 'late'], configurations: {
      early: { method: 'demo', builtin: false, reviewEdition: 'early' },
      late: { method: 'demo', builtin: false, reviewEdition: 'late' },
    } })
    const standard = text(markup(dataset, 'scorecard', { chart: 'skills' }))
    expect(standard).toContain('1 of 2 methods plotted')
    expect(standard).toContain('/demo appears only in the full table, as an experiment.')
    const all = text(markup(dataset, 'scorecard', { chart: 'skills', edition: 'last-push' }))
    expect(all).toContain('2 methods · 3 editions')
    expect(all).not.toContain('/demo appears only in the full table, as an experiment.')
  })

  test('keeps setup marks and table bars in the chart grouping colors', () => {
    for (const [chart, palette] of [['models', 'model'], ['skills', 'series']] as const) {
      const html = markup(fixture, 'scorecard', { chart })
      const table = html.split('aria-label="Detection by impact band and average"')[1]?.split('</table>')[0] ?? ''
      const marks = [...table.matchAll(/--mark-color:var\(--([\w-]+)\)/g)].map(match => match[1])
      expect(marks.length).toBeGreaterThan(0)
      for (let i = 0; i < marks.length; i += 2) {
        expect(marks[i]).toStartWith(`${palette}-`)
        expect(marks[i + 1]).toBe(marks[i])
      }
    }
  })

  test('old setup links open the detailed comparison with the linked metric', () => {
    const rendered = markup(fixture, 'scorecard', { chart: 'setups', axis: 'time' })
    expect(rendered).toContain('class="chart-guide setup-comparison" open=""')
    expect(text(rendered)).toContain('Median time')
  })

  test('ranks each measure in its own chart, in that measure\'s order, with setups lacking a value last', () => {
    expect(text(overview)).toContain('Each ranks the setups by one measure, on its own scale; a setup without a value comes last.')
    expect(card(0)).toEqual(['ce-code-review / Fixture A / High', 'Claude built-in / Fixture A / High', 'ce-code-review / Fixture B / High',
      'Claude built-in / Fixture C / High', 'ce-code-review / Fixture C / High', 'Claude built-in / Fixture B / High'])
    expect(card(3)).toEqual(['Claude built-in / Fixture C / High', 'ce-code-review / Fixture B / High', 'ce-code-review / Fixture C / High',
      'Claude built-in / Fixture A / High', 'ce-code-review / Fixture A / High', 'Claude built-in / Fixture B / High'])
    expect(overview).toContain('aria-label="Cost per trial, lowest first"')
    expect(text(overview)).toContain('Unavailable 3 : 4 admitted reviews were graded before these labels.')
    expect(text(overview)).toContain('22.2%')
    expect(text(overview)).toMatch(/Min \$0\.37/)
  })

  test('the claims breakdown names each label and rate, and for a problem the known problems of its band caught', () => {
    expect(text(overview)).toContain('Problem, other material 0.33 per review, Other material known problems caught 2 of 3')
    expect(text(overview)).toMatch(/Minor defect 0\.17 per review(, Suggestion|\s)/)
  })

  test('says what to select when no setup is selected', () => {
    const empty = renderToStaticMarkup(<MantineProvider><Overview summaries={[]} detection={{ band: 'all', estimator: 'equalProblem' }} axis="cost"
      matching={{ included: 0, excluded: 0 }} basis={{ problems: 0, withProblems: 1, known: 0, prs: 0, awaiting: 0 }} onSelect={() => {}} /></MantineProvider>)
    expect(empty).toContain('role="status"')
    expect(text(empty)).toContain('Select at least one review method and model.')
    for (const filter of [{ setups: '' }, { models: '' }]) {
      const cleared = text(markup(fixture, 'scorecard', { ...filter, dimension: 'table' }))
      expect(cleared.match(/Restore all setups and models/g)).toHaveLength(2)
      expect(cleared).not.toContain('No other impact band or average is substituted.')
    }
  })
})

describe('chart', () => {
  const fixture = scorecardFixture()

  test('plots the selected band and average and names the setups it cannot plot', () => {
    const serious = chart(fixture, { band: 'serious', estimator: 'equalProblem' })
    expect(serious).toContain('Serious problems found, problems weighted equally')
    expect(serious).toContain('Rows are ordered by serious problems found, problems weighted equally.')
    expect(serious).toContain('sensitivity to these PRs, not a confidence interval')
    expect(serious).toContain('Not plotted, serious problems found, problems weighted equally unavailable: 1 scheduled trial awaits execution. (1 setup) 1 admitted review awaits assessment. (1 setup)')
    expect(serious).toContain('Cost per trial')
    expect(chart(fixture, { band: 'serious', estimator: 'equalPr' })).toContain('Serious problems found, PRs weighted equally')
  })

  test('explains unresolved detection counted as zero credit in every chart view', () => {
    const subject = task('pr', [family('s', 'serious'), family('m', 'other-material')])
    const open = review(subject, null, { cost: null, assessment: assessment(subject, ['s'], { families: [
      { familyId: 's', outcome: 'caught', sufficiency: 'absent', claimIds: ['c-s'] },
      { familyId: 'm', outcome: 'unresolved', sufficiency: 'unassessed', claimIds: [] }] }) })
    const dataset = build([subject], { a: [[subject, [open]]] })
    const note = '1 unresolved detection decision across 1 reference problem counts as zero credit.'
    for (const band of ['other-material', 'all'] as const) {
      for (const estimator of ['equalProblem', 'equalPr'] as const) {
        for (const view of ['setups', 'tradeoff'] as const) {
          const rendered = chart(dataset, { band, estimator }, view)
          expect(rendered).toContain('unresolved detection decisions as zero credit; point at it for the count.')
          expect(rendered).not.toContain('Not plotted,')
          expect(rendered).toContain('1 attempt has no recorded usage.')
        }
      }
    }
    expect(chart(dataset, { band: 'serious', estimator: 'equalProblem' })).not.toContain('zero credit')
    const rendered = panels(dataset)
    expect(rendered).toContain('0.0%')
    expect(rendered).toContain('50.0%')
    expect(rendered).toContain(note)
    expect(rendered).toMatch(/50\.0% \d+ : 1 unresolved detection decision/)
    expect(rendered).not.toContain('Unavailable : 1 unresolved detection decision')
  })

  test('the model view explains missing cost evidence with the kernel reason and attempt count', () => {
    const subject = task('pr', [family('s', 'serious')])
    const dataset = build([subject], { a: [[subject, [review(subject, ['s'], { cost: null })]]] })
    const models = chart(dataset, { band: 'serious', estimator: 'equalProblem' }, 'tradeoff')
    expect(models).toContain('100.0%')
    expect(models).toContain('No cost per trial for a (1 attempt has no recorded usage.).')
  })

  test('a lower-bound cost is shown with its reason in the table and plotted as a bound outside the frontier', () => {
    const subject = task('pr', [family('s', 'serious'), family('o')])
    const dataset = build([subject], {
      a: [[subject, [review(subject, ['s', 'o'], { cost: null, costLowerBound: 0.5 }), review(subject, ['s', 'o'])]]],
      b: [[subject, [review(subject, ['s']), review(subject, ['s'])]]],
    })
    const whole = page(dataset)
    expect(whole).toContain('1 of 2 costs may be higher.')
    expect(whole).toContain('Show minimums')
    expect(whole).toContain("Min $0.75 : 1 attempt's usage was only partly recorded.")
    expect(whole).toContain('Min marks the minimum known value where usage was only partly recorded')
    const setups = chart(dataset, { band: 'all', estimator: 'equalProblem' })
    expect(setups).toContain('a Nothing cheaper finds more 100.0% Min $0.75 b Nothing cheaper finds more 50.0% $1.00')
    expect(setups).toContain('Min means actual cost may be higher.')
    const overview = chart(dataset, { band: 'all', estimator: 'equalProblem' }, 'tradeoff')
    const minimums = chart(dataset, { band: 'all', estimator: 'equalProblem' }, 'tradeoff', 'cost', [], 'minimums')
    expect(minimums).toContain('Setup Found Min cost a Full usage on 1 of 2 attempts 100.0% $0.75 Partial usage records')
    const frontier = chart(dataset, { band: 'all', estimator: 'equalProblem' }, 'tradeoff', 'cost', [], 'frontier')
    expect(frontier).toContain('Nothing cheaper finds more Setup Found Cost a 100.0% Min $0.75 b Only if a costs over $1.00 50.0% $1.00 A solid ring marks a setup that found more problems than every cheaper one. A dashed ring depends on a cost known only as a minimum.')
    const exact = build([subject], { a: [[subject, [review(subject, ['s', 'o'])]]], b: [[subject, [review(subject, ['s'])]]] })
    expect(chart(exact, { band: 'all', estimator: 'equalProblem' }, 'tradeoff', 'cost', [], 'frontier')).toContain('Each found more problems than every cheaper setup. This looks only')
    expect(whole).toContain('Nothing cheaper finds more')
    expect(overview).toContain('Min $0.75')
    expect(overview.match(/Min means actual cost may be higher/g)).toHaveLength(1)
    expect(setups).not.toContain('No cost per trial for a')
  })

  test('an unlabelled dataset leaves serious detection unavailable instead of falling back to all references', () => {
    const subject = task('pr', [family('u1'), family('u2')])
    const unlabelled = build([subject], { a: [[subject, [review(subject, ['u1'])]]], b: [[subject, [review(subject, ['u1', 'u2'])]]] })
    const serious = chart(unlabelled, { band: 'serious', estimator: 'equalProblem' })
    expect(serious).toContain('Serious problems found, problems weighted equally is unavailable')
    expect(serious).toContain('No references in this band. (2 setups)')
    expect(serious).toContain('No other impact band or average is substituted.')
    expect(serious).not.toContain('%')
    expect(chart(unlabelled, { band: 'unknown', estimator: 'equalProblem' })).toContain('100.0%')
    const whole = page(unlabelled)
    expect(whole).toMatch(/Unavailable \d+ : No reference is labelled serious\./)
    expect(panels(unlabelled)).toContain('No reference on the selected PRs is labelled serious, so serious misses cannot be listed.')
  })

  test('the refuted-claims axis plots the matched rate and states its PR coverage', () => {
    const everyone = chart(fixture, { band: 'serious', estimator: 'equalProblem' }, 'setups', 'refuted')
    expect(everyone).toContain('Refuted claims are compared on the 0 of 6 selected PRs')
    expect(everyone).toContain('Unavailable No PR is commonly admitted and sufficiently assessed.')
    expect(everyone).not.toMatch(/unavailable\s*unavailable/i)
    expect(everyone).toContain('(No PR is commonly admitted and sufficiently assessed.)')
    const delivered = chart(fixture, { band: 'serious', estimator: 'equalProblem' }, 'setups', 'refuted', ['silent', 'waiting', 'ungraded'])
    expect(delivered).toContain('Refuted claims per review on matched PRs')
    expect(delivered).toContain('Refuted claims are compared on the 6 of 6 selected PRs')
    expect(delivered).toContain('0.33')
    expect(delivered).not.toContain('0.13')
  })

  test('the scatter distinguishes measured setups from intermediate values', () => {
    expect(chart(fixture, { band: 'all', estimator: 'equalPr' }, 'tradeoff'))
      .toContain('Lines connect tested methods for the same model. Values between dots were not tested.')
  })
})

describe('a linked view', () => {
  const fixture = scorecardFixture()

  test('leaves experiments off the main charts, keeps them in the full table and explains a link that compares one', () => {
    const home = markup(fixture, 'scorecard', { dimension: 'table' })
    expect(home).not.toContain('skill experiments')
    expect(text(home)).toContain('Review setups (6/6)')
    expect(text(home.split('aria-label="All review setup results"')[1]?.split('</table>')[0] ?? '')).toContain('Fixture D')
    const linked = text(markup(fixture, 'scorecard', { dimension: 'comparison', compareA: 'steady', compareB: 'sparse' }))
    expect(linked).toMatch(/Setup B, [^.]*, is an experiment listed only in the full table\. Choose another\./)
    expect(linked).not.toContain('Detection gap')
  })

  test('opens on the chart, measure, selection and dimension the link names', () => {
    const linked = markup(fixture, 'scorecard', { chart: 'skills', axis: 'tokens', band: 'serious', average: 'equalPr', dimension: 'delivery', edition: 'last-push' })
    expect(linked).toContain('checked="" value="method"')
    expect(linked).toContain('value="Tokens"')
    expect(linked).toContain('value="Serious (3)"')
    expect(linked).toContain('value="PRs weighted equally"')
    expect(linked).toMatch(/aria-selected="true"[^>]*><span[^>]*>Delivery</)
    expect(text(linked)).toContain('Review setups (7/7)')
  })

  test('keeps a chosen subset of setups and models', () => {
    const shown = text(markup(fixture, 'scorecard', { setups: 'steady,risky', models: 'fixture-a' }))
    expect(shown).toContain('Review setups (2/6)')
    expect(shown).toContain('Models (1/4)')
  })
})

describe('review text', () => {
  const rendered = renderToStaticMarkup(<Markdown text={'## Finding 1\n**Wrong day** in `date_picker.ts`\n\n- one\n- two\n\n| TZ | Day |\n|---|---|\n| UTC | Fri |\n\n<script>alert(1)</script>'} />)

  test('renders the Markdown a review writes, with code, lists and tables', () => {
    expect(rendered).toContain('<p class="md-heading">Finding 1</p>')
    expect(rendered).toContain('<strong>Wrong day</strong>')
    expect(rendered).toContain('<code class="inline-code">date_picker.ts</code>')
    expect(rendered).toContain('<li>two</li>')
    expect(rendered).toContain('<td>UTC</td>')
  })

  test('never renders raw HTML from a review', () => expect(rendered).not.toContain('<script>'))

  test('titles a finding with its first line, without Markdown markers', () =>
    expect(firstLine('## **Finding 1** — `x` breaks\n\nDetails')).toBe('Finding 1 — `x` breaks'))
})
