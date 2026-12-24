import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { main as fixturePreview } from '../../tools/fixture_preview'
import { main as scorecardCommand } from '../../tools/scorecard'
import { datasetSchema, detailSchema } from './data'
import type { Attempt, Dataset, Task } from './data'
import { assessment, build, claim, claims, failed, family, remedy, review, scorecardFixture, task } from './fixture'
import type { Trial } from './fixture'
import { summarize } from './metrics'
import { comparisonTasks, leaderboard, matched, meanTaskRecall, orderingConflicts, overviewOrder, pairwise, pendingCandidates, preExistingLabels, recommend, referenceCoverage, scorecard, seriousMatrix, skillsPerModel } from './scoring'
import type { Bounded } from './scoring'

const card = (data: Dataset, id: string, concern: string | null = null) => scorecard(data, id, { taskIds: data.tasks.map(item => item.id), concern })
const everything = (data: Dataset) => ({ taskIds: data.tasks.map(item => item.id), concern: null })
function value<T>(measure: Bounded<T>): T {
  if (measure.kind !== 'available') throw new Error(`${measure.kind}: ${measure.reason}`)
  return measure.value
}
const reason = (measure: Bounded<unknown>) => measure.kind === 'available' ? 'available' : measure.reason

describe('detection', () => {
  test('serious recall can be 100% against 0% while all-reference recovery is 20% against 80%', () => {
    const pr = task('pr', [family('s', 'serious'), ...['m1', 'm2', 'm3', 'm4'].map(id => family(id, 'other-material'))])
    const data = build([pr], { a: [[pr, [review(pr, ['s'])]]], b: [[pr, [review(pr, ['m1', 'm2', 'm3', 'm4'])]]] })
    const a = card(data, 'a'), b = card(data, 'b')
    expect([value(a.detection.serious.equalProblem), value(b.detection.serious.equalProblem)]).toEqual([1, 0])
    expect([value(a.detection.all.equalProblem), value(b.detection.all.equalProblem)]).toEqual([0.2, 0.8])
    expect([value(a.detection['other-material'].equalProblem), value(b.detection['other-material'].equalProblem)]).toEqual([0, 1])
    expect([a.detection.serious.primary, a.detection['other-material'].primary, a.detection.all.primary, a.detection.unknown.primary])
      .toEqual(['equalProblem', 'equalProblem', null, null])
    expect(reason(a.detection.unknown.equalProblem)).toBe('No references in this band.')
    expect(value(a.seriousCaught.equalPr)).toBe(1)
    expect(value(b.seriousCaught.equalPr)).toBe(0)
  })

  test('a singleton and a ten-problem PR give 1/11 against 9/11 by problem and 50% against 45% by PR', () => {
    const single = task('single', [family('one')])
    const many = task('many', Array.from({ length: 10 }, (_, index) => family(`m${index}`)))
    const data = build([single, many], {
      a: [[single, [review(single, ['one'])]], [many, [review(many, [])]]],
      b: [[single, [review(single, [])]], [many, [review(many, many.families.slice(0, 9).map(item => item.id))]]] })
    const a = card(data, 'a'), b = card(data, 'b')
    expect(value(a.detection.all.equalProblem)).toBeCloseTo(1 / 11)
    expect(value(b.detection.all.equalProblem)).toBeCloseTo(9 / 11)
    expect(value(a.detection.all.equalPr)).toBe(0.5)
    expect(value(b.detection.all.equalPr)).toBe(0.45)
    expect(a.detection.all).toMatchObject({ problems: 11, prs: 2, observed: { caught: 1, determined: 11 } })
    expect(a.detection.all.weights).toEqual([{ taskId: 'single', problems: 1, equalProblem: 1 / 11, equalPr: 0.5 },
      { taskId: 'many', problems: 10, equalProblem: 10 / 11, equalPr: 0.5 }])
    expect(orderingConflicts([a, b], 'all')).toMatchObject([{ a: 'a', b: 'b' }])
    expect(value(pairwise(a, b, 'all').aggregationSensitive)).toBe(true)
    expect(value(a.detection.all.omissions.equalProblem)).toMatchObject({ low: 0, high: 1 })
    expect(value(b.detection.all.omissions.equalPr).rows).toEqual([{ taskId: 'single', value: 0.9 }, { taskId: 'many', value: 0 }])
  })

  test('averages each family over the scheduled repetitions and counts a resolved unadmitted terminal as zero', () => {
    const pr = task('pr', [family('f', 'serious')])
    const data = build([pr], { a: [[pr, [review(pr, ['f']), review(pr, []), failed(pr), review(pr, ['f'])]]] })
    const result = card(data, 'a')
    expect(result.families).toMatchObject([{ familyId: 'f', scheduled: 4, caught: 2, missed: 1, unadmitted: 1, pending: 0 }])
    expect(value(result.detection.serious.equalProblem)).toBe(0.5)
    expect(value(result.detection.serious.admittedOnly.equalProblem)).toBeCloseTo(2 / 3)
    expect(result.detection.serious.admittedOnly).toMatchObject({ admittedReviews: 3, scheduledTrials: 4 })
    expect(result.tasks[0]?.bands.serious).toMatchObject({ repetitions: [1, 0, 0, 1], low: 0, high: 1 })
    expect(value(result.seriousCaught.equalPr)).toBe(0.5)
    expect(result.seriousCaught).toMatchObject({ prs: 1, trials: 4, caughtAll: 2 })
  })

  test("a stop kept as its trial's result shows the trial's reason, counts zero for recall and is missing output on a control", () => {
    const pr = task('pr', [family('f', 'serious')]), control = task('control', [], 'audited-clean')
    const kept = "Stopped attempt kept as the cell's result: reviewer-stop."
    const stop = (subject: Task) => ({ attempts: [failed(subject, { disposition: 'stopped: no result returned' })], reason: kept })
    const data = build([pr, control], { a: [[pr, [review(pr, ['f']), stop(pr)]], [control, [claims(control, []), stop(control), failed(control)]]] })
    const result = card(data, 'a')
    expect(result.delivery).toMatchObject({ scheduled: 5, admitted: 2, unadmitted: 3, pending: 0, pendingReasons: {} })
    expect(result.delivery.failureReasons).toEqual({ [kept]: 2, 'harness-invalid: audit': 1 })
    expect(result.families).toMatchObject([{ familyId: 'f', scheduled: 2, caught: 1, unadmitted: 1, pending: 0 }])
    expect(value(result.detection.serious.equalProblem)).toBe(0.5)
    expect(result.controls).toMatchObject({ audited: 1, admitted: 1, silent: 1, missingOutput: 2 })
    expect(value(result.controls.cleanFraction)).toBe(1)
  })

  test('a pending replacement withholds final rates and keeps observed counts labelled', () => {
    const pr = task('pr', [family('f')])
    const stopped = failed(pr, { disposition: 'stopped: infrastructure interruption', cost: 2, durationSeconds: 20 })
    const data = build([pr], { a: [[pr, [review(pr, ['f']), { attempts: [stopped], pending: true }]]] })
    const pending = card(data, 'a')
    expect(reason(pending.detection.all.equalPr)).toBe('1 scheduled trial awaits execution.')
    expect(pending.detection.all.observed).toEqual({ caught: 1, determined: 1 })
    expect(value(pending.detection.all.admittedOnly.equalProblem)).toBe(1)
    expect(reason(pending.cost.perTrial)).toBe('1 scheduled trial awaits execution.')
    expect(pending.cost).toMatchObject({ total: 3, measuredAttempts: 2, attempts: 2 })
    expect(reason(pending.reliability.outcomes.refuted.perAdmittedReview)).toBe('1 scheduled trial awaits execution.')
    expect(pending.remedies.harm).toEqual({ kind: 'observed', reason: '1 scheduled trial awaits execution. Admission is not final.' })
    expect(pending.delivery).toMatchObject({ pending: 1, pendingReasons: { 'Stopped attempt awaits replacement.': 1 } })
    const replaced = build([pr], { a: [[pr, [review(pr, ['f']), { attempts: [stopped, review(pr, [], { cost: 4, durationSeconds: 40, predecessor: stopped.id })] }]]] })
    const final = card(replaced, 'a')
    expect(value(final.detection.all.equalPr)).toBe(0.5)
    expect(value(final.cost.perTrial)).toBe(3.5)
    expect(final.delivery).toMatchObject({ scheduled: 2, attempts: 3, replacements: 1, pending: 0 })
    expect(value(final.time.summary)).toMatchObject({ median: 60, mean: 60 })
    expect(final.remedies.harm).toEqual({ kind: 'lower-bound', perAdmittedReview: 0, reviewFraction: 0 })
  })

  test('missing assessments and absent admitted reviews remain unavailable', () => {
    const pr = task('pr', [family('f')])
    const none = card(build([pr], { a: [[pr, [failed(pr), failed(pr)]]] }), 'a')
    expect(value(none.detection.all.equalProblem)).toBe(0)
    expect(reason(none.detection.all.admittedOnly.equalProblem)).toBe('No admitted reviews.')
    expect(reason(none.reliability.outcomes.refuted.perAdmittedReview)).toBe('No admitted reviews.')
    expect(none.remedies.harm).toEqual({ kind: 'unavailable', reason: 'No admitted reviews.' })
    expect(none.delivery.failureReasons).toEqual({ 'harness-invalid: audit': 2 })
    const ungraded = card(build([pr], { a: [[pr, [review(pr, ['f']), review(pr, null)]]] }), 'a')
    expect(reason(ungraded.detection.all.equalProblem)).toBe('1 admitted review awaits assessment.')
    expect(reason(ungraded.reliability.outcomes.refuted.perAdmittedReview)).toBe('1 admitted review awaits assessment.')
    expect(ungraded.reliability).toMatchObject({ admitted: 2, assessed: 1 })
  })

  test('unresolved outcomes get zero credit without losing catches, denominators or unresolved evidence', async () => {
    const one = task('one', [family('x', 'serious', { manifestations: ['CL-x', 'CL-y'] })])
    const many = task('many', [family('s', 'serious'), family('m', 'other-material')])
    const unresolved = () => review(one, null, { cost: null, outputTokens: null, assessment: assessment(one, [], { families: [
      { familyId: 'x', outcome: 'unresolved', sufficiency: 'unassessed', claimIds: [] }] }) })
    const partial = review(many, null, { assessment: assessment(many, ['s'], { families: [
      { familyId: 's', outcome: 'caught', sufficiency: 'absent', claimIds: ['c-s'] },
      { familyId: 'm', outcome: 'unresolved', sufficiency: 'unassessed', claimIds: [] }] }) })
    const caught = review(one, null, { assessment: assessment(one, ['x'], {
      claims: [claim('c-x', 'eligible', { familyId: 'x', canonicalId: 'CL-x' })] }) })
    const open = unresolved()
    const data = build([one, many], { a: [[one, [caught, open, unresolved()]], [many, [partial, review(many, ['s', 'm'])]]] })
    const result = card(data, 'a')
    expect(value(result.detection.all.equalProblem)).toBeCloseTo(11 / 18)
    expect(value(result.detection.all.equalPr)).toBeCloseTo(13 / 24)
    expect(value(result.detection.all.admittedOnly.equalProblem)).toBeCloseTo(11 / 18)
    expect(result.detection.all.zeroCredit).toEqual({ problems: 2, outcomes: 3,
      reason: '3 unresolved detection decisions across 2 reference problems count as zero credit. They remain in the denominator; confirmed detections still count.' })
    expect(result.detection.serious.zeroCredit).toMatchObject({ problems: 1, outcomes: 2 })
    expect(result.detection['other-material'].zeroCredit).toMatchObject({ problems: 1, outcomes: 1 })
    expect(result.detection.unknown.zeroCredit).toEqual({ problems: 0, outcomes: 0, reason: null })
    expect(result.detection.all.observed).toEqual({ caught: 4, determined: 4 })
    expect(result.families[0]).toMatchObject({ caught: 1, missed: 0, unresolved: 2 })
    expect(result.tasks[0]?.bands.all).toMatchObject({ repetitions: [1, 0, 0], low: 0, high: 1 })
    expect(result.tasks[1]?.bands.all.repetitions).toEqual([0.5, 1])
    expect(value(result.detection.all.omissions.equalPr)).toMatchObject({ low: 1 / 3, high: 0.75 })
    expect(value(result.detection.all.grouping)).toMatchObject({ units: 4, equalProblem: 11 / 24, equalPr: 11 / 24 })
    expect(value(result.seriousCaught.equalPr)).toBeCloseTo(2 / 3)
    expect(reason(result.seriousMisses.repeated)).toBe('2 serious outcomes are undetermined.')
    expect(result.cost.perTrial).toEqual({ kind: 'atLeast', value: 3 / 5,
      reason: '2 attempts have no recorded usage and are left out, so the true cost may be higher.' })
    expect(result.tokens.perTrial).toMatchObject({ kind: 'atLeast',
      reason: '2 attempts have no recorded usage and are left out, so the true output count may be higher.' })
    expect(open.assessment?.families[0]?.outcome).toBe('unresolved')
    expect(recommend(data, result, result, everything(data)).impact).toEqual({ kind: 'none',
      reasons: ['Detection recovery remains unresolved; zero-credit estimates do not establish a recommendation.'] })
    expect(meanTaskRecall([result], 'one', 'all').annotations).toMatchObject([{ configurationId: 'a',
      reason: '2 unresolved detection decisions across 1 reference problem count as zero credit. They remain in the denominator; confirmed detections still count.' }])
    const configuration = data.configurations[0]
    if (!configuration) throw new Error('Missing fixture configuration')
    for (const estimator of ['equalProblem', 'equalPr'] as const) {
      expect(summarize(configuration, result, { band: 'all', estimator }, { kind: 'available', value: 0 }))
        .toMatchObject({ detectionNote: result.detection.all.zeroCredit.reason, cost: 0.6, tokens: 60 })
    }
    const directory = await mkdtemp(join(tmpdir(), 'unresolved-scorecard-'))
    try {
      const path = join(directory, 'data.json')
      await writeFile(path, JSON.stringify(data))
      let output = ''
      expect(await scorecardCommand(['--data', path], { out: text => { output += text }, error: text => { throw new Error(text) } })).toBe(0)
      expect(output).toContain('Detection, all: equal-problem 61.1%; equal-PR 54.2%;')
      expect(output).toContain(result.detection.all.zeroCredit.reason ?? '')
    } finally { await rm(directory, { recursive: true, force: true }) }
  })

  test('reports per-PR rows, leave-one-PR-out deltas for both averages and repetition variation', () => {
    const one = task('one', [family('x')]), two = task('two', [family('y')]), clean = task('clean', [], 'unaudited')
    const data = build([one, two, clean], {
      a: [[one, [review(one, ['x']), review(one, [])]], [two, [review(two, ['y'])]], [clean, [review(clean, [])]]],
      b: [[one, [review(one, [])]], [two, [review(two, [])]], [clean, [review(clean, [])]]] })
    const result = pairwise(card(data, 'a'), card(data, 'b'), 'all')
    expect(result.taskIds).toEqual(['one', 'two'])
    expect(value(result.full.equalPr.delta)).toBe(0.75)
    expect(result.omissions.map(row => value(row.equalPr.delta))).toEqual([1, 0.5])
    expect(value(result.omissionRange.equalProblem)).toEqual({ low: 0.5, high: 1 })
    expect(result).toMatchObject({ wins: 2, ties: 0, losses: 0, pending: 0 })
    expect(card(data, 'a').tasks[0]?.bands.all).toMatchObject({ problems: 1, low: 0, high: 1 })
    expect(meanTaskRecall([card(data, 'a'), card(data, 'b')], 'one', 'all')).toEqual({ mean: { kind: 'available', value: 0.25 }, annotations: [], included: 2, selected: 2, withheld: [] })
    expect(meanTaskRecall([card(data, 'a')], 'clean', 'all')).toEqual({ mean: { kind: 'unavailable', reason: 'No selected setup has a final recall for this PR.' },
      annotations: [], included: 0, selected: 1, withheld: ['No references in this band.'] })
    const fixture = scorecardFixture(), all = { taskIds: fixture.tasks.map(item => item.id), concern: null }
    const partial = meanTaskRecall(['steady', 'selective', 'waiting', 'risky', 'silent', 'ungraded'].map(id => scorecard(fixture, id, all)), 'payments', 'serious')
    expect(value(partial.mean)).toBeCloseTo((1 + 1 / 6 + 1 + 0) / 4)
    expect(partial).toMatchObject({ included: 4, selected: 6, withheld: ['1 scheduled trial awaits execution.', '1 admitted review awaits assessment.'] })
    expect(meanTaskRecall([scorecard(fixture, 'sparse', all)], 'docs', 'all').withheld).toEqual(['No trials on this PR in the comparison.'])
    const alone = { taskIds: ['one'], concern: null }
    expect(reason(pairwise(scorecard(data, 'a', alone), scorecard(data, 'b', alone), 'all').omissionRange.equalPr)).toBe('No references in this band.')
    expect(card(data, 'a', 'Security').detection.all.problems).toBe(0)
  })

  test('recomputes recall with each recorded manifestation as its own unit', () => {
    const grouped = family('g', 'unknown', { manifestations: ['CL-1', 'CL-2'] })
    const pr = task('pr', [grouped, family('h')])
    const partial = review(pr, null, { assessment: assessment(pr, ['g'], { claims: [claim('c-g', 'eligible', { familyId: 'g', canonicalId: 'CL-1' })] }) })
    const result = card(build([pr], { a: [[pr, [partial]]] }), 'a')
    expect(value(result.detection.all.equalProblem)).toBe(0.5)
    expect(value(result.detection.all.grouping)).toEqual({ splitFamilies: 1, units: 3, equalProblem: 1 / 3, equalPr: 1 / 3 })
    expect(reason(card(build([pr], { a: [[pr, [review(pr, ['g'])]]] }), 'a').detection.all.grouping)).toBe('A recovery is not attributed to a recorded manifestation.')
    const plain = task('plain', [family('h')])
    expect(reason(card(build([plain], { a: [[plain, [review(plain, ['h'])]]] }), 'a').detection.all.grouping))
      .toBe('No reference family in this band records more than one manifestation.')
  })

  test('a newly approved family blocks comparison until every selected review of the PR is reconciled', () => {
    const before = task('pr', [family('known')])
    const expanded = task('pr', [family('known'), family('novel')])
    const discoverer = review(expanded, ['known', 'novel'])
    const stale = review(before, ['known'])
    const waiting = build([expanded], { a: [[expanded, [discoverer]]], b: [[expanded, [stale]]] })
    expect(value(card(waiting, 'a').detection.all.equalProblem)).toBe(1)
    expect(reason(card(waiting, 'b').detection.all.equalProblem)).toBe('1 admitted review awaits assessment.')
    expect(reason(pairwise(card(waiting, 'a'), card(waiting, 'b'), 'all').full.equalProblem.delta)).toBe('1 admitted review awaits assessment.')
    const reconciled = build([expanded], { a: [[expanded, [discoverer]]], b: [[expanded, [review(expanded, ['known', 'novel'])]]] })
    expect(value(pairwise(card(reconciled, 'a'), card(reconciled, 'b'), 'all').full.equalProblem.delta)).toBe(0)
  })
})

describe('reliability, remedies and controls', () => {
  test('ten trials with eight admitted and two refuted claims each give 2 per admitted review', () => {
    const pr = task('pr', [family('f')])
    const noisy = () => claims(pr, [claim('r1', 'refuted'), claim('r2', 'refuted')])
    const result = card(build([pr], { a: [[pr, [...Array.from({ length: 8 }, noisy), failed(pr), failed(pr)]]] }), 'a')
    expect(result.delivery).toMatchObject({ scheduled: 10, admitted: 8, unadmitted: 2 })
    expect(result.reliability.outcomes.refuted).toMatchObject({ distinct: 16, occurrences: 16, reviews: 8 })
    expect(value(result.reliability.outcomes.refuted.perAdmittedReview)).toBe(2)
    expect(value(result.reliability.outcomes.refuted.reviewFraction)).toBe(1)
    expect(value(result.reliability.outcomes.unsupported.perAdmittedReview)).toBe(0)
  })

  test('counts duplicate allegations once and keeps the outcomes of a mixed item separate', () => {
    const pr = task('pr', [family('f')])
    const mixed = review(pr, null, { observedItems: 3, assessment: assessment(pr, ['f'], { claims: [
      claim('c-f', 'eligible', { familyId: 'f', itemId: 'item-0' }), claim('again', 'eligible', { familyId: 'f', itemId: 'item-1', duplicateGroup: 'same' }),
      claim('more', 'eligible', { familyId: 'f', itemId: 'item-2', duplicateGroup: 'same' }), claim('wrong', 'refuted', { itemId: 'item-0' }),
      claim('thin', 'unsupported', { itemId: 'item-2' })] }) })
    const result = card(build([pr], { a: [[pr, [mixed]]] }), 'a')
    expect(value(result.detection.all.equalProblem)).toBe(1)
    expect(result.reliability.outcomes.eligible).toMatchObject({ distinct: 2, occurrences: 3 })
    expect(result.reliability).toMatchObject({ duplicates: 1, mixedItems: 2, items: 3 })
    expect(value(result.reliability.outcomes.refuted.perAdmittedReview)).toBe(1)
    expect(value(result.reliability.outcomes.unsupported.perAdmittedReview)).toBe(1)
    expect(value(result.reliability.itemsPerAdmittedReview)).toBe(3)
  })

  test('ineffective fixes keep detection credit and skipped safety stays outside the assessed denominator', () => {
    const pr = task('pr', [family('x'), family('y')])
    const remedies = [remedy('ineffective', ['c-x'], 'unassessed', [{ familyId: 'x', outcome: 'ineffective' }]),
      remedy('useful', ['c-y'], 'unsafe', [{ familyId: 'y', outcome: 'partial' }])]
    const checked = review(pr, null, { assessment: assessment(pr, ['x', 'y'], { recommendations: remedies,
      families: [{ familyId: 'x', outcome: 'caught', sufficiency: 'ineffective', claimIds: ['c-x'] },
        { familyId: 'y', outcome: 'caught', sufficiency: 'partial', claimIds: ['c-y'] }] }) })
    const data = datasetSchema.parse(build([pr], { a: [[pr, [checked]]] }))
    const result = card(data, 'a')
    expect(value(result.detection.all.equalProblem)).toBe(1)
    expect(result.remedies).toMatchObject({ safe: 0, unsafe: 1, unassessed: 1,
      sufficiency: { sufficient: 0, partial: 1, ineffective: 1, absent: 0, unassessed: 0 } })
    expect(value(result.remedies.unsafePerAssessedRemedy)).toBe(1)
  })

  test('a remedy shared by two allegations counts once and harm per admitted review differs from harm per assessed remedy', () => {
    const pr = task('pr', [family('x'), family('y')])
    const shared = remedy('fix', ['c-x', 'c-y'], 'unsafe', [{ familyId: 'x', outcome: 'sufficient' }, { familyId: 'y', outcome: 'partial' }])
    const harmful = review(pr, null, { assessment: assessment(pr, ['x', 'y'], { recommendations: [shared, remedy('other', ['c-x'], 'unsafe')],
      families: [{ familyId: 'x', outcome: 'caught', sufficiency: 'sufficient', claimIds: ['c-x'] }, { familyId: 'y', outcome: 'caught', sufficiency: 'partial', claimIds: ['c-y'] }] }) })
    const sound = review(pr, null, { assessment: assessment(pr, ['x'], { recommendations: [remedy('fine', ['c-x'], 'safe', [{ familyId: 'x', outcome: 'sufficient' }])],
      families: [{ familyId: 'x', outcome: 'caught', sufficiency: 'sufficient', claimIds: ['c-x'] }, { familyId: 'y', outcome: 'missed', sufficiency: 'unassessed', claimIds: [] }] }) })
    const result = card(build([pr], { a: [[pr, [harmful, sound]]] }), 'a')
    expect(result.remedies).toMatchObject({ recommendations: 3, unsafe: 2, safe: 1, unassessed: 0, inventoried: 2, unsafeReviews: 1,
      sufficiency: { sufficient: 2, partial: 1, absent: 0, unassessed: 0 } })
    expect(result.remedies.harm).toEqual({ kind: 'lower-bound', perAdmittedReview: 1, reviewFraction: 0.5 })
    expect(value(result.remedies.unsafePerAssessedRemedy)).toBeCloseTo(2 / 3)
    expect(value(result.detection.all.equalProblem)).toBe(0.75)
  })

  test('unassessed safety never reads as safe', () => {
    const pr = task('pr', [family('x')])
    const open = review(pr, null, { assessment: assessment(pr, ['x'], { recommendations: [remedy('fix', ['c-x'], 'unassessed')] }) })
    const data = build([pr], { a: [[pr, [open]]], b: [[pr, [review(pr, null)]]] })
    const result = card(data, 'a')
    expect(result.remedies).toMatchObject({ recommendations: 1, unassessed: 1, safe: 0 })
    expect(result.remedies.harm).toEqual({ kind: 'lower-bound', perAdmittedReview: 0, reviewFraction: 0 })
    expect(reason(result.remedies.unsafePerAssessedRemedy)).toBe('No remedy has an assessed safety.')
    expect(card(data, 'b').remedies.harm).toEqual({ kind: 'unavailable', reason: 'No admitted review has a complete remedy inventory.' })
    expect(matched(data, ['a'], everything(data), 'harmful')).toMatchObject({ included: [],
      excluded: [{ taskId: 'pr', reason: 'a: Remedy safety is not assessed for every admitted review.' }] })
    const partial = review(pr, null, { assessment: assessment(pr, ['x'], { state: 'unassessed', recommendations: [remedy('fix', ['c-x'], 'unsafe')] }) })
    const inventoried = build([pr], { a: [[pr, [partial]]] })
    expect(inventoried.attempts[0]?.assessment).toMatchObject({ state: 'unassessed', remedyInventory: 'complete' })
    expect(matched(inventoried, ['a'], everything(inventoried), 'harmful').rows[0]?.perTask).toMatchObject([{ taskId: 'pr', rate: 1, admitted: 1 }])
    expect(card(inventoried, 'a').remedies.harm).toEqual({ kind: 'lower-bound', perAdmittedReview: 1, reviewFraction: 1 })
  })

  test('matches commonly admitted PRs before comparing conditional reliability', () => {
    const one = task('one', [family('x')]), two = task('two', [family('y')])
    const refuted = (subject: Task, count: number) => claims(subject, Array.from({ length: count }, (_, index) => claim(`r${index}`, 'refuted')))
    const data = build([one, two], {
      a: [[one, [refuted(one, 2), failed(one)]], [two, [failed(two), failed(two)]]],
      b: [[one, [refuted(one, 1), refuted(one, 1)]], [two, [refuted(two, 0), refuted(two, 4)]]] })
    const result = matched(data, ['a', 'b'], everything(data), 'refuted')
    expect(result.included).toEqual(['one'])
    expect(result.excluded).toEqual([{ taskId: 'two', reason: 'a: No admitted reviews.' }])
    expect(result.rows).toMatchObject([
      { configurationId: 'a', perTask: [{ taskId: 'one', rate: 2, admitted: 1, scheduled: 2 }], delivery: { admitted: 1, scheduled: 4 }, selectivelyAdmitted: 1 },
      { configurationId: 'b', perTask: [{ taskId: 'one', rate: 1, admitted: 2, scheduled: 2 }], delivery: { admitted: 4, scheduled: 4 }, selectivelyAdmitted: 0 }])
    expect(result.rows.map(row => value(row.equalPr))).toEqual([2, 1])
    expect(value(card(data, 'b').reliability.outcomes.refuted.perAdmittedReview)).toBe(1.5)
    expect(recommend(data, card(data, 'a'), card(data, 'b'), everything(data)).reliability).toEqual({ kind: 'provisional', prefer: 'b',
      reasons: ['1 selected PR is outside the matched comparison.', 'a admitted only part of its trials on 1 matched PR.', 'Only one PR could be matched.'] })
  })

  test('only audited clean controls receive a clean percentage and missing output is not silence', () => {
    const audited = task('audited', [], 'audited-clean'), empty = task('empty', [], 'unaudited')
    const data = build([audited, empty], { a: [
      [audited, [claims(audited, []), claims(audited, [claim('advice', 'advisory')]), claims(audited, [claim('wrong', 'unsupported')]), failed(audited)]],
      [empty, [claims(empty, [])]]] })
    const result = card(data, 'a')
    expect(result.controls).toMatchObject({ audited: 1, unaudited: ['empty'], admitted: 3, silent: 2, alarmed: 1, missingOutput: 1 })
    expect(value(result.controls.cleanFraction)).toBeCloseTo(2 / 3)
    expect(matched(data, ['a'], everything(data), 'clean')).toMatchObject({ included: ['audited'], excluded: [{ taskId: 'empty', reason: 'a: Not an audited clean control.' }] })
    const open = build([audited], { a: [[audited, [claims(audited, []), claims(audited, [claim('open', 'unresolved')])]]] })
    expect(card(open, 'a').controls).toMatchObject({ admitted: 2, silent: 1, unresolved: 1 })
    expect(reason(card(open, 'a').controls.cleanFraction)).toBe('1 control review has an unresolved claim.')
    expect(matched(open, ['a'], everything(open), 'clean').excluded).toEqual([{ taskId: 'audited', reason: 'a: A control review has an unresolved claim.' }])
    const unaudited = card(build([empty], { a: [[empty, [claims(empty, [])]]] }), 'a')
    expect(reason(unaudited.controls.cleanFraction)).toBe('No audited clean control in this selection.')
  })

  test('advice benefit stays a sampled dossier with coverage, not a count of advisory claims', () => {
    const pr = task('pr', [])
    const sample = { population: 'Advisory claims in admitted reviews', selection: 'Every third claim', limits: 'One reviewer' }
    const sampled = claims(pr, [claim('tip', 'advisory'), claim('other', 'advisory')], { advice: [
      { id: 'd1', claimIds: ['tip'], kind: 'sampled', benefit: 'supported', sample }, { id: 'd2', claimIds: ['other'], kind: 'generic', benefit: 'unresolved', sample: null }] })
    const result = card(build([pr], { a: [[pr, [sampled, claims(pr, [claim('tip', 'advisory')])]]] }), 'a')
    expect(result.advice).toMatchObject({ admitted: 2, sampledReviews: 1, supported: 1, unsupported: 0, generic: 1 })
    expect(result.advice.dossiers).toHaveLength(2)
    expect(result.reliability.outcomes.advisory.distinct).toBe(3)
  })
})

describe('claim labels per admitted review', () => {
  const pr = task('pr', [family('s', 'serious'), family('m', 'other-material')])
  const says = (...ids: string[]) => ids.map(familyId => ({ familyId, saysWhat: 'yes' as const, identifiesCause: 'no' as const, reason: 'Says what goes wrong' }))
  const suggestion = (id: string, kind: 'improvement' | 'outside-supported-use' | 'relied-on' | 'known-cause') => claim(id, 'advisory', { nativeOutcome: 'suggestion', kind })

  test('counts each label per admitted review, a problem in its most severe band and each suggestion kind apart', () => {
    const first = claims(pr, [claim('both', 'eligible', { nativeOutcome: 'problem', knownProblems: [...says('m', 's')] }),
      claim('other', 'eligible', { nativeOutcome: 'problem', knownProblems: says('m') }),
      claim('repeat-1', 'eligible', { nativeOutcome: 'problem', knownProblems: says('m'), duplicateGroup: 'g' }),
      claim('repeat-2', 'eligible', { nativeOutcome: 'problem', knownProblems: says('m'), duplicateGroup: 'g' }),
      suggestion('tip', 'improvement'), suggestion('edge', 'outside-supported-use'), suggestion('relied', 'relied-on'), suggestion('cause', 'known-cause'),
      claim('nit', 'inconsequential', { nativeOutcome: 'minor-defect' }), claim('elsewhere', 'scope-excluded', { nativeOutcome: 'outside-this-change' })])
    const second = claims(pr, [claim('wrong', 'refuted', { nativeOutcome: 'refuted' }), claim('thin', 'unsupported', { nativeOutcome: 'unproven' }),
      claim('open', 'unresolved', { nativeOutcome: 'unresolved' }), suggestion('tip-2', 'improvement')])
    const rates = card(build([pr], { a: [[pr, [first, second, failed(pr)]]] }), 'a').reliability.labelsPerAdmittedReview
    expect(Object.fromEntries(Object.entries(rates).map(([segment, rate]) => [segment, value(rate)]))).toEqual({
      'problem:serious': 0.5, 'problem:other-material': 1, 'problem:unknown': 0, 'minor-defect': 0.5, 'suggestion:improvement': 1,
      'suggestion:outside-supported-use': 0.5, 'suggestion:relied-on': 0.5, 'suggestion:known-cause': 0.5, 'outside-this-change': 0.5,
      refuted: 0.5, unproven: 0.5, unresolved: 0.5 })
  })

  test('merges only claims in the same duplicate group, even when a claim id equals a group id', () => {
    const shared = claims(pr, [suggestion('g', 'improvement'), claim('one', 'advisory', { nativeOutcome: 'suggestion', kind: 'improvement', duplicateGroup: 'g' }),
      claim('two', 'advisory', { nativeOutcome: 'suggestion', kind: 'improvement', duplicateGroup: 'g' })])
    expect(value(card(build([pr], { a: [[pr, [shared]]] }), 'a').reliability.labelsPerAdmittedReview['suggestion:improvement'])).toBe(2)
  })

  test('withholds every label while a review was graded before these labels or lacks a fact the label needs', () => {
    const labelled = claims(pr, [claim('tip', 'advisory', { nativeOutcome: 'suggestion', kind: 'improvement' })])
    const reasons = (reviews: Attempt[]) => new Set(Object.values(card(build([pr], { a: [[pr, reviews]] }), 'a').reliability.labelsPerAdmittedReview).map(reason))
    expect(reasons([labelled, claims(pr, [claim('old', 'advisory')]), claims(pr, [claim('old', 'eligible', { familyId: 's' })])]))
      .toEqual(new Set(['2 admitted reviews were graded before these labels.']))
    expect(reasons([claims(pr, [claim('tip', 'advisory', { nativeOutcome: 'suggestion' })])])).toEqual(new Set(['A suggestion has no recorded kind.']))
    expect(reasons([claims(pr, [claim('lost', 'eligible', { nativeOutcome: 'problem', knownProblems: [] })])]))
      .toEqual(new Set(['A problem claim names no known problem of its PR.']))
    expect(reasons([labelled, review(pr, null)])).toEqual(new Set(['1 admitted review awaits assessment.']))
  })
})

describe('overview measures and order', () => {
  const pr = task('pr', [family('s', 'serious'), family('m', 'other-material'), family('u')])
  const says = (...ids: string[]) => ids.map(familyId => ({ familyId, saysWhat: 'yes' as const, identifiesCause: 'no' as const, reason: 'Says what goes wrong' }))
  const problem = (id: string, familyId: string, overrides = {}) => claim(id, 'eligible', { nativeOutcome: 'problem', knownProblems: says(familyId), ...overrides })
  const native = (id: string, label: 'refuted' | 'unproven' | 'unresolved') => claim(id, label === 'unproven' ? 'unsupported' : label, { nativeOutcome: label })
  const graded = (caught: string[], found: ReturnType<typeof claim>[]) => review(pr, null, { assessment: assessment(pr, caught, { claims: [...caught.map(id => problem(`c-${id}`, id)), ...found] }) })

  test('counts distinct problem claims per review across bands, one per duplicate group, with no id and group collision', () => {
    const first = graded([], [problem('a', 's', { duplicateGroup: 'g' }), problem('b', 'm', { duplicateGroup: 'g' }), problem('g', 'm'), problem('c', 'u'),
      claim('tip', 'advisory', { nativeOutcome: 'suggestion', kind: 'improvement' })])
    const second = graded([], [native('wrong', 'refuted')])
    const result = card(build([pr], { a: [[pr, [first, second]]] }), 'a').reliability
    expect(value(result.problemClaimsPerReview)).toBe(1.5)
    expect((['problem:serious', 'problem:other-material', 'problem:unknown'] as const).map(segment => value(result.labelsPerAdmittedReview[segment]))).toEqual([0.5, 1, 0.5])
  })

  test('gives the share of reviews with a refuted or unproven claim and, apart, those whose only doubt is unresolved', () => {
    const reviews = [graded([], [native('w', 'refuted'), native('o', 'unresolved')]), graded([], [native('t', 'unproven')]), graded([], [native('o', 'unresolved')]), graded([], [])]
    const doubt = card(build([pr], { a: [[pr, reviews]] }), 'a').reliability.reviewsWithDoubt
    expect([value(doubt.refutedOrUnproven), value(doubt.onlyUnresolved)]).toEqual([0.5, 0.25])
  })

  test('withholds the overview measures for the same reasons as the claim labels', () => {
    const reasons = (reviews: (Attempt | Trial)[]) => {
      const { reliability } = card(build([pr], { a: [[pr, reviews]] }), 'a')
      return new Set([reliability.problemClaimsPerReview, reliability.reviewsWithDoubt.refutedOrUnproven, reliability.reviewsWithDoubt.onlyUnresolved].map(reason))
    }
    expect(reasons([graded([], [claim('old', 'refuted')])])).toEqual(new Set(['1 admitted review was graded before these labels.']))
    expect(reasons([graded([], []), review(pr, null)])).toEqual(new Set(['1 admitted review awaits assessment.']))
    expect(reasons([graded([], []), { attempts: [], pending: true }])).toEqual(new Set(['1 scheduled trial awaits execution.']))
    expect(reasons([graded([], [claim('lost', 'eligible', { nativeOutcome: 'problem', knownProblems: [] })])])).toEqual(new Set(['A problem claim names no known problem of its PR.']))
  })

  test('counts known problems of a band caught in at least one admitted review, and withholds the count while it could still change', () => {
    const caught = card(build([pr], { a: [[pr, [graded(['s'], []), graded(['s', 'u'], []), failed(pr)]]] }), 'a').problemsCaught
    expect([value(caught.serious), value(caught['other-material']), value(caught.unknown), value(caught.all)])
      .toEqual([{ caught: 1, known: 1 }, { caught: 0, known: 1 }, { caught: 1, known: 1 }, { caught: 2, known: 3 }])
    const open = graded(['s'], [])
    const recovery = open.assessment?.families.find(row => row.familyId === 'm')
    if (recovery) recovery.outcome = 'unresolved'
    const withheld = (reviews: (Attempt | Trial)[]) => card(build([pr], { a: [[pr, reviews]] }), 'a').problemsCaught
    expect(reason(withheld([open])['other-material'])).toBe('A recovery in this band is unresolved.')
    expect(value(withheld([open]).serious)).toEqual({ caught: 1, known: 1 })
    expect(reason(withheld([graded(['s'], []), review(pr, null)]).serious)).toBe('An admitted review awaits assessment.')
    expect(reason(withheld([graded(['s'], []), { attempts: [], pending: true }]).serious)).toBe('A scheduled trial awaits execution.')
    expect(reason(card(build([task('none', [])], { a: [[task('none', []), [review(task('none', []), [])]]] }), 'a').problemsCaught.serious)).toBe('No references in this band.')
  })

  test('sorts by one column, a lower-bound cost by its bound, puts unavailable values last in both directions and breaks ties by name', () => {
    const many = graded([], [problem('a', 's'), problem('b', 'm')]), one = graded([], [problem('a', 's')])
    const data = build([pr], { tie: [[pr, [one]]], many: [[pr, [many]]], early: [[pr, [one]]], old: [[pr, [graded([], [claim('x', 'eligible', { familyId: 's' })])]]],
      bound: [[pr, [review(pr, null, { assessment: assessment(pr, [], { claims: [] }), cost: null, costLowerBound: 0.01 })]]],
      none: [[pr, [review(pr, null, { assessment: assessment(pr, [], { claims: [] }), cost: null })]]] })
    const rows = data.configurations.map(item => ({ name: item.id, card: card(data, item.id) }))
    const order = (column: Parameters<typeof overviewOrder>[2]['column'], direction: 'ascending' | 'descending') =>
      overviewOrder(rows, row => row, { column, direction }, 'all', 'equalProblem').map(row => row.name)
    expect(order('claims', 'descending')).toEqual(['many', 'early', 'tie', 'bound', 'none', 'old'])
    expect(order('claims', 'ascending')).toEqual(['bound', 'none', 'early', 'tie', 'many', 'old'])
    expect(order('cost', 'ascending')).toEqual(['bound', 'early', 'many', 'old', 'tie', 'none'])
    expect(order('cost', 'descending')).toEqual(['early', 'many', 'old', 'tie', 'bound', 'none'])
    expect(order('setup', 'descending')).toEqual(['tie', 'old', 'none', 'many', 'early', 'bound'])
  })
})

describe('serious misses, reference coverage and pending candidates', () => {
  const data = scorecardFixture()
  const everything = { taskIds: data.tasks.map(item => item.id), concern: null }

  test('a serious reference not caught in two or more scheduled trials is a repeated miss, failed trials included', () => {
    const selective = scorecard(data, 'selective', everything)
    expect(selective.seriousMisses.families).toEqual([
      { taskId: 'payments', familyId: 'S1', scheduled: 3, caught: 1, notCaught: 2, undetermined: 0, repeated: { kind: 'available', value: true } },
      { taskId: 'payments', familyId: 'S2', scheduled: 3, caught: 0, notCaught: 3, undetermined: 0, repeated: { kind: 'available', value: true } },
      { taskId: 'queue', familyId: 'S3', scheduled: 3, caught: 0, notCaught: 3, undetermined: 0, repeated: { kind: 'available', value: true } }])
    expect(value(selective.seriousMisses.repeated)).toBe(3)
    expect(value(selective.seriousCaught.equalPr)).toBe(0)
    expect(value(scorecard(data, 'steady', everything).seriousMisses.repeated)).toBe(0)
    expect(value(scorecard(data, 'silent', everything).seriousMisses.repeated)).toBe(3)
  })

  test('repeated serious misses are unavailable without serious labels or while a serious outcome is undetermined', () => {
    expect(reason(scorecard(data, 'steady', { taskIds: ['docs'], concern: null }).seriousMisses.repeated)).toBe('No reference is labelled serious.')
    const waiting = scorecard(data, 'waiting', everything)
    expect(reason(waiting.seriousMisses.repeated)).toBe('2 serious outcomes are undetermined.')
    expect(waiting.seriousMisses.families).toEqual([
      { taskId: 'payments', familyId: 'S1', scheduled: 3, caught: 2, notCaught: 0, undetermined: 1, repeated: { kind: 'unavailable', reason: '1 serious outcome is undetermined.' } },
      { taskId: 'payments', familyId: 'S2', scheduled: 3, caught: 1, notCaught: 1, undetermined: 1, repeated: { kind: 'unavailable', reason: '1 serious outcome is undetermined.' } }])
    expect(reason(scorecard(data, 'sparse', everything).seriousMisses.repeated)).toBe('Ran 2 of 6 selected PRs.')
  })

  test('per-family repeated status distinguishes final misses from unresolved, ungraded and pending outcomes', () => {
    const subject = task('pr', [family('s', 'serious')])
    const unresolved = review(subject, [], { assessment: assessment(subject, [], { families: [
      { familyId: 's', outcome: 'unresolved', sufficiency: 'unassessed', claimIds: [] }] }) })
    const dataset = build([subject], {
      final: [[subject, [review(subject, ['s']), review(subject, [])]]],
      waiting: [[subject, [review(subject, []), unresolved, review(subject, null), { attempts: [], pending: true }]]],
      repeated: [[subject, [review(subject, []), failed(subject), { attempts: [], pending: true }]]],
    })
    expect(card(dataset, 'final').seriousMisses.families[0]).toMatchObject({ notCaught: 1, undetermined: 0, repeated: { kind: 'available', value: false } })
    expect(card(dataset, 'waiting').seriousMisses.families[0]).toMatchObject({ notCaught: 1, undetermined: 3,
      repeated: { kind: 'unavailable', reason: '3 serious outcomes are undetermined.' } })
    expect(card(dataset, 'repeated').seriousMisses.families[0]).toMatchObject({ notCaught: 2, undetermined: 1, repeated: { kind: 'available', value: true } })
  })

  test('each family row lists its scheduled trials in order with the replicate, terminal review attempt and outcome', () => {
    const subject = task('pr', [family('s', 'serious')])
    const unresolved = review(subject, [], { assessment: assessment(subject, [], { families: [
      { familyId: 's', outcome: 'unresolved', sufficiency: 'unassessed', claimIds: [] }] }) })
    const caught = review(subject, ['s']), missed = review(subject, []), stopped = failed(subject), ungraded = review(subject, null)
    const interrupted = failed(subject, { disposition: 'stopped: infrastructure interruption' })
    const dataset = build([subject], { a: [[subject, [caught, missed, stopped, unresolved, ungraded, { attempts: [interrupted], pending: true }, { attempts: [], pending: true }]]] })
    const row = card(dataset, 'a').families[0]
    expect(row?.trials).toEqual([
      { replicate: 1, attemptId: caught.id, verdict: 'caught', outcome: 'caught' },
      { replicate: 2, attemptId: missed.id, verdict: 'missed', outcome: 'not-caught' },
      { replicate: 3, attemptId: stopped.id, verdict: 'unadmitted', outcome: 'not-caught' },
      { replicate: 4, attemptId: unresolved.id, verdict: 'unresolved', outcome: 'undetermined' },
      { replicate: 5, attemptId: ungraded.id, verdict: 'ungraded', outcome: 'undetermined' },
      { replicate: 6, attemptId: interrupted.id, verdict: 'pending', outcome: 'undetermined' },
      { replicate: 7, attemptId: null, verdict: 'pending', outcome: 'undetermined' }])
    expect(row).toMatchObject({ caught: 1, missed: 1, unadmitted: 1, unresolved: 1, ungraded: 1, pending: 2 })
    expect(card(dataset, 'a').seriousMisses.families[0]).toMatchObject({ notCaught: 2, undetermined: 4, repeated: { kind: 'available', value: true } })
  })

  test('the serious matrix groups serious references by PR, gives one cell per given setup and flags observed misses among them', () => {
    const one = task('one', [family('s1', 'serious'), family('s2', 'serious'), family('m', 'other-material')]), two = task('two', [family('s3', 'serious')])
    const data = build([one, two], {
      a: [[one, [review(one, ['s1']), review(one, ['s1'])]], [two, [review(two, null), review(two, null)]]],
      b: [[one, [review(one, ['s1', 's2']), failed(one)]]],
      c: [[one, [review(one, ['s1', 's2']), review(one, ['s1', 's2']), review(one, ['s1', 's2'])]]] }, { experimental: ['b', 'c'] })
    const selection = { taskIds: ['one', 'two'], concern: null }
    const cells = (matrix: ReturnType<typeof seriousMatrix>) => matrix.tasks.map(row => [row.taskId, row.problems.map(problem =>
      [problem.familyId, problem.missed, problem.cells.map(cell => cell && [cell.configurationId, cell.notCaught, cell.undetermined, cell.repeated])])])
    const both = seriousMatrix(data, selection, ['b', 'a'].map(id => scorecard(data, id, selection)))
    expect(cells(both)).toEqual([
      ['one', [['s1', true, [['b', 1, 0, { kind: 'available', value: false }], ['a', 0, 0, { kind: 'available', value: false }]]],
        ['s2', true, [['b', 1, 0, { kind: 'available', value: false }], ['a', 2, 0, { kind: 'available', value: true }]]]]],
      ['two', [['s3', false, [null, ['a', 0, 2, { kind: 'unavailable', reason: '2 serious outcomes are undetermined.' }]]]]]])
    expect([both.missed, both.unmissed, both.trialsPerCell]).toEqual([2, 1, 2])
    expect(both.tasks.map(row => [row.taskId, row.serious])).toEqual([['one', 2], ['two', 1]])
    expect(both.tasks[0]?.problems[0]?.cells[0]?.trials.map(trial => trial.outcome)).toEqual(['caught', 'not-caught'])
    const alone = seriousMatrix(data, selection, [scorecard(data, 'a', selection)])
    expect(alone.tasks.flatMap(row => row.problems.map(problem => [problem.familyId, problem.missed]))).toEqual([['s1', false], ['s2', true], ['s3', false]])
    expect(seriousMatrix(data, selection, ['a', 'c'].map(id => scorecard(data, id, selection))).trialsPerCell).toBeNull()
    expect(seriousMatrix(data, { taskIds: ['one'], concern: 'Security' }, []).tasks).toEqual([])
  })

  test('trials keep numeric replicate order when the export lists them as text would sort', () => {
    const subject = task('pr', [family('s', 'serious')])
    const reviews = Array.from({ length: 10 }, (_, index) => review(subject, index === 1 ? [] : ['s']))
    const data = build([subject], { a: [[subject, reviews]] })
    const outcome = data.outcomes[0]
    if (!outcome) throw new Error('Fixture lacks its outcome')
    outcome.trials.sort((left, right) => String(left.replicate).localeCompare(String(right.replicate)))
    expect(outcome.trials.map(trial => trial.replicate).slice(0, 3)).toEqual([1, 10, 2])
    const selection = { taskIds: ['pr'], concern: null }
    const trials = seriousMatrix(data, selection, [scorecard(data, 'a', selection)]).tasks[0]?.problems[0]?.cells[0]?.trials
    expect(trials?.map(trial => trial.replicate)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
    expect(trials?.[1]).toEqual({ replicate: 2, attemptId: reviews[1]?.id ?? null, verdict: 'missed', outcome: 'not-caught' })
    expect(scorecard(data, 'a', selection).tasks[0]?.trials.map(trial => trial.replicate)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
  })

  test('skills per model counts distinct skills among the given setups, in model name order', () => {
    expect(skillsPerModel([{ model: 'Opus', skill: '/a' }, { model: 'Luna', skill: '/a' }, { model: 'Opus', skill: '/b' }, { model: 'Opus', skill: '/b' }]))
      .toEqual([{ model: 'Luna', skills: 1 }, { model: 'Opus', skills: 2 }])
    expect(skillsPerModel([])).toEqual([])
  })

  test('reference coverage counts approved references by band and keeps unaudited and provisional controls apart from audited ones', () => {
    expect(referenceCoverage(data, everything)).toEqual({ bands: { serious: 3, 'other-material': 3, unknown: 3, all: 9 }, pendingFamilies: 1,
      controls: { audited: ['audited'], provisional: ['novel'], unaudited: ['empty'] } })
    expect(referenceCoverage(data, { taskIds: ['docs'], concern: null }).bands).toEqual({ serious: 0, 'other-material': 0, unknown: 2, all: 2 })
    expect(referenceCoverage(data, { taskIds: everything.taskIds, concern: 'Security' }).bands).toEqual({ serious: 1, 'other-material': 0, unknown: 0, all: 1 })
  })

  test('a novel candidate keeps its task, age and limits and withholds recommendations on its PR', () => {
    const now = new Date('2026-10-03T12:00:00Z')
    expect(pendingCandidates(data, everything.taskIds, now)).toMatchObject([{ id: 'NC-00000000f1c5', taskId: 'novel', ageDays: 13, limits: 'Read from the diff only; no reproduction was run.' }])
    expect(pendingCandidates(data, ['payments'], now)).toEqual([])
    expect(pendingCandidates(data, everything.taskIds, new Date('2026-09-01T00:00:00Z'))[0]?.ageDays).toBe(0)
    expect(scorecard(data, 'steady', everything).limits.pendingCandidates).toEqual([{ taskId: 'queue', id: 'P1', kind: 'family' }, { taskId: 'novel', id: 'NC-00000000f1c5', kind: 'novel' }])
    expect(scorecard(data, 'steady', { taskIds: ['payments'], concern: null }).limits.pendingCandidates).toEqual([])
    expect(scorecard(data, 'steady', everything).controls).toMatchObject({ audited: 1, unaudited: ['empty', 'novel'] })
  })
})

describe('cost and time', () => {
  test('cost divides every attempt by scheduled trials', () => {
    const pr = task('pr', [])
    const lost = failed(pr, { cost: 2, outputTokens: 200, durationSeconds: 20 })
    const data = build([pr], { a: [[pr, [{ attempts: [lost, review(pr, [], { cost: 3, outputTokens: 300, durationSeconds: 40 })] }, review(pr, [], { durationSeconds: 120 })]]] })
    const result = card(data, 'a')
    expect(value(result.cost.perTrial)).toBe(3)
    expect(value(result.tokens.perTrial)).toBe(300)
    expect(value(result.time.summary)).toEqual({ median: 90, mean: 90, q1: 75, q3: 105 })
    expect(result.time).toMatchObject({ completed: 2, scheduled: 2, failed: 0, incomplete: 0, missing: 0, tasks: 1 })
    const unmetered = card(build([pr], { a: [[pr, [review(pr, [], { cost: null, outputTokens: null, durationSeconds: null }), failed(pr), review(pr, [], { complete: false })]]] }), 'a')
    expect(unmetered.cost.perTrial).toEqual({ kind: 'atLeast', value: 2 / 3,
      reason: '1 attempt has no recorded usage and is left out, so the true cost may be higher.' })
    expect(unmetered.tokens.perTrial).toEqual({ kind: 'atLeast', value: 200 / 3,
      reason: '1 attempt has no recorded usage and is left out, so the true output count may be higher.' })
    expect(reason(unmetered.time.summary)).toBe('1 completed trial has no recorded duration.')
    expect(unmetered.time).toMatchObject({ completed: 1, scheduled: 3, failed: 1, incomplete: 1, missing: 1 })
  })

  test('partly metered attempts give a lower bound and attempts with no usage at all leave cost and output tokens unavailable', () => {
    const pr = task('pr', [])
    const partial = (low: number) => failed(pr, { cost: null, costLowerBound: low })
    const bounded = card(build([pr], { a: [[pr, [{ attempts: [partial(0.5), review(pr, [])] }, review(pr, [])]]] }), 'a')
    expect(bounded.cost.perTrial).toEqual({ kind: 'atLeast', value: 1.25, reason: "1 attempt's usage was only partly recorded." })
    expect(bounded.cost).toMatchObject({ total: 2, measuredAttempts: 2, attempts: 3 })
    const both = card(build([pr], { a: [[pr, [partial(1), partial(1), review(pr, [], { cost: null })]]] }), 'a')
    expect(both.cost.perTrial).toEqual({ kind: 'atLeast', value: 2 / 3, reason:
      "2 attempts' usage was only partly recorded. 1 attempt has no recorded usage and is left out, so the true cost may be higher." })
    const tokens = card(build([pr], { a: [[pr, [failed(pr, { cost: null, costLowerBound: 1, outputTokens: null, outputTokensLowerBound: 50 }),
      failed(pr, { cost: null, outputTokens: null }), review(pr, [])]]] }), 'a')
    expect(tokens.tokens.perTrial).toEqual({ kind: 'atLeast', value: 50, reason:
      "1 attempt's usage was only partly recorded. 1 attempt has no recorded usage and is left out, so the true output count may be higher." })
    const tokensUnrecorded = card(build([pr], { a: [[pr, [review(pr, [], { outputTokens: null }), failed(pr, { outputTokens: null })]]] }), 'a')
    expect(tokensUnrecorded.tokens.perTrial).toEqual({ kind: 'unavailable', reason: '2 attempts have no recorded usage.' })
    const unrecorded = card(build([pr], { a: [[pr, [review(pr, [], { cost: null }), failed(pr, { cost: null })]]] }), 'a')
    expect(unrecorded.cost.perTrial).toEqual({ kind: 'unavailable', reason: '2 attempts have no recorded usage.' })
    const waiting = card(build([pr], { a: [[pr, [partial(1), { attempts: [failed(pr)], pending: true }]]] }), 'a')
    expect(waiting.cost.perTrial).toEqual({ kind: 'unavailable', reason: '1 scheduled trial awaits execution.' })
  })
})

describe('recommendation limits', () => {
  const pr = task('pr', [family('s', 'serious'), ...['u1', 'u2', 'u3', 'u4', 'u5'].map(id => family(id))])
  const compare = (data: Dataset) => recommend(data, card(data, 'a'), card(data, 'b'), everything(data)).impact

  test('an intermediate assignment of unknown labels can reverse an ordering both endpoints agree on', () => {
    const data = build([pr], { a: [[pr, [review(pr, ['s', 'u1', 'u2', 'u3'])]]], b: [[pr, [review(pr, ['u4', 'u5'])]]] })
    const a = card(data, 'a'), b = card(data, 'b')
    expect([value(a.detection.serious.equalProblem), value(b.detection.serious.equalProblem)]).toEqual([1, 0])
    expect([value(a.detection.all.equalProblem), value(b.detection.all.equalProblem)]).toEqual([4 / 6, 2 / 6])
    expect(compare(data)).toEqual({ kind: 'none', reasons: ['The serious-detection ordering changes across assignments of 5 unknown impact labels.'] })
  })

  test('an ordering that holds under every assignment stays provisional while labels are unknown', () => {
    const data = build([pr], { a: [[pr, [review(pr, ['s', 'u1'])]]], b: [[pr, [review(pr, [])]]] })
    expect(compare(data)).toEqual({ kind: 'provisional', prefer: 'a',
      reasons: ['Holds under all 32 assignments of 5 unknown impact labels; the labels remain unapproved.', 'Every serious or unlabelled problem compared is on one PR.'] })
  })

  test('candidates, an incomplete audit and too many unknown labels each prevent a recommendation', () => {
    const labelled = task('pr', [family('s', 'serious')])
    const cells = (subject: Task) => ({ a: [[subject, [review(subject, ['s'])]]], b: [[subject, [review(subject, [])]]] } satisfies Parameters<typeof build>[1])
    expect(compare(build([labelled], cells(labelled)))).toMatchObject({ kind: 'provisional', prefer: 'a' })
    expect(compare(build([labelled], cells(labelled), { audit: 'unassessed' }))).toEqual({ kind: 'none', reasons: ['The evaluator audit is not complete.'] })
    const candidate = task('pr', [family('s', 'serious'), family('new', 'unknown', { eligibility: 'pending' })])
    expect(compare(build([candidate], cells(candidate)))).toEqual({ kind: 'none', reasons: ['1 candidate family awaits an eligibility ruling.'] })
    const novel = { id: 'NC-000000000001', taskId: 'pr', recordedAt: '2026-10-01T00:00:00Z', claim: 'A retry repeats the write.', limits: 'No reproduction.', relevance: 'New family.' }
    expect(compare(build([labelled], cells(labelled), { candidates: [novel] }))).toEqual({ kind: 'none', reasons: ['1 new candidate awaits a ruling.'] })
    const many = task('pr', [family('s', 'serious'), ...Array.from({ length: 13 }, (_, index) => family(`u${index}`))])
    expect(compare(build([many], cells(many)))).toEqual({ kind: 'none', reasons: ['Exhaustive scenario analysis is deferred for 13 unknown impact labels.'] })
    const none = task('pr', [family('m', 'other-material')])
    expect(compare(build([none], { a: [[none, [review(none, ['m'])]]], b: [[none, [review(none, [])]]] }))).toEqual({ kind: 'none', reasons: ['No reference is labelled serious.'] })
  })

  test('a preference that rests on one PR is provisional, and a second PR with the evidence supports it', () => {
    const first = task('first', [family('s1', 'serious'), family('s2', 'serious')]), second = task('second', [family('s3', 'serious')]), quiet = task('quiet', [family('m', 'other-material')])
    const verdicts = (tasks: Task[]) => {
      const data = build(tasks, { a: tasks.map((subject): [Task, Attempt[]] => [subject, [review(subject, subject.families.map(item => item.id))]]),
        b: tasks.map((subject): [Task, Attempt[]] => [subject, [claims(subject, [claim('wrong', 'refuted')])]]) })
      return recommend(data, card(data, 'a'), card(data, 'b'), everything(data))
    }
    expect(verdicts([first])).toEqual({ impact: { kind: 'provisional', prefer: 'a', reasons: ['Every serious problem compared is on one PR.'] },
      reliability: { kind: 'provisional', prefer: 'a', reasons: ['Only one PR could be matched.'] } })
    expect(verdicts([first, quiet])).toEqual({ impact: { kind: 'provisional', prefer: 'a', reasons: ['Every serious problem compared is on one PR.'] },
      reliability: { kind: 'supported', prefer: 'a', reasons: [] } })
    expect(verdicts([first, second])).toEqual({ impact: { kind: 'supported', prefer: 'a', reasons: [] }, reliability: { kind: 'supported', prefer: 'a', reasons: [] } })
    const unlabelled = task('unlabelled', [family('u')]), stable = 'Holds under all 2 assignments of 1 unknown impact label; the labels remain unapproved.'
    expect(verdicts([first, unlabelled]).impact).toEqual({ kind: 'provisional', prefer: 'a', reasons: [stable] })
    expect(verdicts([unlabelled, quiet]).impact).toEqual({ kind: 'provisional', prefer: 'a', reasons: [stable, 'Every serious or unlabelled problem compared is on one PR.'] })
  })

  test('reliability is recommended only on matched, resolved and audited evidence', () => {
    const subject = task('pr', [])
    const data = build([subject], { a: [[subject, [claims(subject, [])]]], b: [[subject, [claims(subject, [claim('wrong', 'refuted')])]]] })
    expect(recommend(data, card(data, 'a'), card(data, 'b'), everything(data)).reliability).toMatchObject({ kind: 'provisional', prefer: 'a' })
    const open = build([subject], { a: [[subject, [claims(subject, [claim('open', 'unresolved')])]]], b: [[subject, [claims(subject, [claim('wrong', 'refuted')])]]] })
    expect(recommend(open, card(open, 'a'), card(open, 'b'), everything(open)).reliability)
      .toEqual({ kind: 'none', reasons: ['Unresolved claims on the matched PRs could change the comparison.'] })
  })
})

describe('selection', () => {
  const tasks = Array.from({ length: 6 }, (_, index) => task(`t${index}`, [family(`f${index}`)]))
  const cover = (covered: Task[]) => covered.map((subject): [Task, Attempt[]] => [subject, [review(subject, subject.families.map(item => item.id))]])
  const data = build(tasks, { a: cover(tasks), b: cover(tasks), other: cover(tasks.slice(0, 4)), experiment: cover(tasks.slice(0, 2)) }, { experimental: ['experiment'] })
  const ids = (subjects: Task[]) => subjects.map(subject => subject.id)

  test('compares on tasks shared by the selected standard setups and leaves sparse setups unavailable', () => {
    expect(comparisonTasks(data, ['a', 'b'], ids(tasks))).toEqual(ids(tasks))
    expect(comparisonTasks(data, ['a', 'b', 'other'], ids(tasks))).toEqual(ids(tasks.slice(0, 4)))
    expect(comparisonTasks(data, ['a', 'experiment'], ids(tasks))).toEqual(ids(tasks))
    expect(comparisonTasks(data, ['experiment'], ids(tasks))).toEqual(ids(tasks.slice(0, 4)))
    expect(comparisonTasks(data, [], ids(tasks))).toEqual([])
    const board = leaderboard(data, { selected: ['a', 'b'], candidateTaskIds: ids(tasks), concern: null })
    const sparse = board.cards.find(item => item.configurationId === 'other')
    expect(sparse?.coverage).toEqual({ ran: 4, selected: 6, missing: ['t4', 't5'] })
    expect(sparse && reason(sparse.detection.all.equalPr)).toBe('Ran 4 of 6 selected PRs.')
    expect(sparse && reason(sparse.cost.perTrial)).toBe('Ran 4 of 6 selected PRs.')
    expect(board.cards.filter(item => ['a', 'b'].includes(item.configurationId)).map(item => value(item.detection.all.equalPr))).toEqual([1, 1])
  })

  test('the explorer summary only projects kernel values', () => {
    const board = leaderboard(data, { selected: ['a', 'b'], candidateTaskIds: ids(tasks), concern: null })
    const [first] = board.cards
    const [configuration] = data.configurations
    if (!first || !configuration) throw new Error('Missing fixture scorecard')
    const view = { band: 'all', estimator: 'equalPr' } as const
    const [refuted] = matched(data, ['a', 'b'], board.selection, 'refuted').rows
    if (!refuted) throw new Error('Missing matched row')
    expect(summarize(configuration, first, view, refuted.equalPr)).toMatchObject({ detection: 100, range: { low: 100, high: 100 }, cost: 1, tokens: 100, refuted: 0,
      time: { median: 60, mean: 60, q1: 60, q3: 60, reviews: 6, tasks: 6 }, admitted: 6, completed: 6, trials: 6, tasks: 6 })
    const sparse = board.cards.find(item => item.configurationId === 'other')
    expect(sparse && summarize(configuration, sparse, view, { kind: 'unavailable', reason: 'Not among the selected setups.' })).toMatchObject({ detection: null, range: null,
      cost: null, refuted: null, time: null, tasks: 4, reasons: { detection: 'Ran 4 of 6 selected PRs.', cost: 'Ran 4 of 6 selected PRs.', refuted: 'Not among the selected setups.' } })
  })

  test('the export boundary rejects facts that name unknown attempts, families or claims', () => {
    const subject = task('pr', [family('f')])
    const valid = build([subject], { a: [[subject, [review(subject, ['f'])]]] })
    const broken = (change: (copy: Dataset) => void) => {
      const copy = structuredClone(valid)
      change(copy)
      return datasetSchema.safeParse(copy).success
    }
    expect(broken(() => {})).toBe(true)
    expect(broken(copy => { copy.outcomes[0]?.trials[0]?.attemptIds.push('run/missing') })).toBe(false)
    expect(broken(copy => { copy.attempts[0]?.assessment?.families.push({ familyId: 'ghost', outcome: 'caught', sufficiency: 'absent', claimIds: [] }) })).toBe(false)
    expect(broken(copy => { copy.attempts[0]?.assessment?.recommendations.push(remedy('fix', ['ghost'], 'safe')) })).toBe(false)
  })
})

describe('export and command line', () => {
  const benchTools = (root: string, ...args: string[]) => {
    const run = Bun.spawnSync(['bench/tools/bench-tools', ...args, '--root', root],
      { stderr: 'pipe', env: { ...process.env, BASE_PATH: '' } })
    if (run.exitCode !== 0) throw new Error(run.stderr.toString())
    return run.stdout.toString()
  }

  async function facts(root: string, mode: 'pending' | 'single') {
    const write = async (name: string, value: unknown) => {
      await mkdir(dirname(join(root, name)), { recursive: true })
      await writeFile(join(root, name), typeof value === 'string' ? value : `${JSON.stringify(value, null, 2)}\n`)
      return pin(name)
    }
    const pin = (name: string) => ({ path: name, sha256: createHash('sha256').update(readFileSync(join(root, name))).digest('hex') })
    const current = 'bench/grading/current'
    const packet = await write('bench/targets/t-example/packet.md', 'Frozen task packet\n')
    const revision = { head: 'a'.repeat(40), base_sha: 'b'.repeat(40), packet_sha256: packet.sha256, diff_manifest_sha256: 'c'.repeat(64) }
    await write('bench/targets/t-example/target.json', { id: 't-example', ...revision, repo: 'example/repo', pr: 1, shape: 'fixture', language: 'Python' })
    const arm = await write('bench/arms/high.json', { model: 'example', effort: 'high' })
    const cells = [{ target: 't-example', arm: 'high', replicate: 1 }, { target: 't-example', arm: 'high', replicate: 2 }]
    await write('bench/runs/run/manifest.json', { run_id: 'run', arms: [{ id: 'high', arm_file_sha256: arm.sha256, resolved_skill_tree: null }],
      cohort: [{ target: 't-example', ...revision }], planned_cells: mode === 'single' ? cells.slice(0, 1) : cells })
    const example: { usage: object } = JSON.parse(await readFile('bench/schema/examples/attempt.example.json', 'utf8'))
    const payload = await write('bench/runs/run/attempts/att-001/payload.json', { fixture: true })
    await write('bench/runs/run/attempts/att-001/attempt.json', { ...example, attempt_id: 'att-001', run_id: 'run', cell: cells[0], predecessor: null,
      retry_reason: null, disposition: 'valid completed', arm_reported_complete: true, native_payload: { path: 'payload.json', sha256: payload.sha256 },
      phase_reached: 'result', normalized: { path: 'normalized.json', parse_status: 'parsed', reason: null },
      usage: { ...example.usage, requests: 'usage-requests.jsonl', billing: 'list-price-equivalent', metering_status: 'complete' } })
    const review = await write('bench/runs/run/attempts/att-001/normalized.json', { parse_status: 'parsed', items: [
      { claim: 'A write is lost.', proposed_fix: null, consequence: 'Data loss' }] })
    await write('bench/runs/run/attempts/att-001/usage-requests.jsonl', '{"output_tokens": 3}\n')
    await write('bench/scoreboard.current.json', { schema_version: 1, contract: 'current-cohort-input/v1', description: 'Selected fixture sources',
      tasks: [{ id: 't-example', revision }],
      configurations: [{ id: 'setup', label: 'Setup', short: 'Setup', method: 'codex', version: 'fixture', experimental: false,
        review_edition: 'builtin', review_change: null, note: 'Fixture' }],
      sources: [{ run: 'runs/run', arm: 'high', configuration: 'setup', tasks: ['t-example'] }],
      suites: [{ id: 'suite', title: 'Fixture', tasks: ['t-example'], configurations: ['setup'] }] })
    const approved = async (subject: string) => {
      const scope = `Human approves ${subject} for eligibility: eligible.`
      const receipt = await write(`receipt-${subject}-eligibility.md`, scope)
      return { id: `AD-${subject}-eligibility`, target: 't-example', revision, subject, dimension: 'eligibility', status: 'approved', outcome: 'eligible',
        authority: 'human', reason: 'Saved ruling', receipt, receipt_scope: scope, boundary: null, evidence: [receipt], independent_checks: [] }
    }
    const decisions = [await approved('GT-t1'), await approved('CL-t1')]
    await write(`${current}/adjudications.json`, { schema_version: 1, decisions })
    await write(`${current}/references.json`, { schema_version: 1, targets: [{ target: 't-example', revision, families: [{
      id: 'GT-t1', title: 'Lost write', obligation: 'Preserve writes', trigger: 'Concurrent writes', mechanism: 'Read/modify/write loses an update',
      grouping_reason: 'Same shared update mechanism', evidence: [packet],
      eligibility: { state: 'approved', reason: 'Saved human eligibility ruling', adjudication: 'AD-GT-t1-eligibility' },
      impact: { band: 'unknown', reason: 'Awaiting calibration', adjudication: null } }],
      control: { status: 'known-problems', reason: 'Provisional known problem', adjudication: null, evidence: [packet] } }] })
    await write(`${current}/claims.json`, { schema_version: 1, claims: [{ id: 'CL-t1', target: 't-example', revision,
      claim: { trigger: 'Concurrent writes', mechanism: 'Lost update', consequence: 'Data loss', change_relation: 'Introduced',
        settlement_question: 'Does the update serialize?' },
      evidence: [{ source: packet, stance: 'supports', summary: 'Source shows a shared update' }],
      links: [{ review, attempt_id: 'att-001', item_id: 'item-0', relation: 'equivalent', reason: 'Same trigger and mechanism' }],
      adjudication: 'AD-CL-t1-eligibility', family_id: 'GT-t1' }] })
    await write(`${current}/grades.json`, { schema_version: 1, batches: [] })
    await write(`${current}/candidates.json`, { schema_version: 1, candidates: [] })
    await write(`${current}/credits.json`, { schema_version: 1, rulings: [] })
    await write(`${current}/audits.json`, { state: 'unassessed', evidence: [] })
    await write(`${current}/validation-policy.json`, { contract: 'fixture/v1', recovery: 'Supported attributable material claim' })
    await write('bench/import-manifest.json', { revision: 'fixture', files: [], transcripts: [] })
    await write('bench/profiles.json', { status: 'proposed', tasks: { 't-example': {
      changeKinds: [], areas: [], technologies: [], concerns: [], findings: {}, labels: { 'GT-t1': 'Write is lost' } } } })
    await write('bench/skill-provenance.v2.json', { skills: {} })
    benchTools(root, 'current-grading', 'inventory', '--out', join(root, current, 'inventory.json'))
    const [{ input_fingerprint: fingerprint }]: [{ input_fingerprint: string }] = JSON.parse(benchTools(root, 'current-grading', 'fingerprints'))
    const assessment = `${current}/assessments/run/t-example/assessment-1`
    const verdicts = await write(`${assessment}/verdicts.json`, { reviews: {} })
    const receipt = await write(`${assessment}/receipt.json`, { input_fingerprint: fingerprint, verdicts_sha256: verdicts.sha256,
      provenance: { kind: 'manual', identity: 'fixture' } })
    const anchor = { review, item_id: 'item-0', quote: 'A write is lost.' }
    await write(`${current}/grades.json`, { schema_version: 1, batches: [{ run: 'runs/run', target: 't-example', reviews: [{
      attempt_id: 'att-001', state: 'assessed', reason: 'All original allegations examined',
      claims: [{ id: 'c1', anchor, canonical_id: 'CL-t1', outcome: 'eligible',
        assessment: { support: 'supported', attribution: 'introduced', reachability: 'reachable', materiality: 'material' },
        family_id: 'GT-t1', duplicate_group: null, reason: 'Supported introduced loss', evidence: [review] }],
      families: [{ family_id: 'GT-t1', outcome: 'caught', claim_ids: ['c1'], sufficiency: 'absent', reason: 'No recommendation inventoried yet' }],
      recommendations: [], remedy_inventory: { state: 'complete', reason: 'No recommendation in this example', anchors: [] }, advice: [] }],
      input_fingerprint: fingerprint, assessor: { kind: 'manual', receipt, verdicts } }] })
  }

  async function exported(mode: 'pending' | 'single') {
    const root = await mkdtemp(join(tmpdir(), 'scoring-export-'))
    await facts(root, mode)
    benchTools(root, 'export-explorer', '--public', join(root, 'public'))
    const path = join(root, 'public/data/benchmark.json')
    return { root, path, data: datasetSchema.parse(JSON.parse(await readFile(path, 'utf8'))) }
  }

  test('exported facts parse at the boundary and give the hand-calculated kernel values', async () => {
    const single = await exported('single')
    const result = card(single.data, 'setup')
    expect(single.data.tasks[0]?.families).toMatchObject([{ id: 'GT-t1', eligibility: 'approved', impact: 'unknown', manifestations: ['CL-t1'] }])
    expect(single.data.attempts[0]?.assessment).toMatchObject({ state: 'assessed', families: [{ familyId: 'GT-t1', outcome: 'caught', claimIds: ['c1'] }],
      claims: [{ id: 'c1', itemId: 'item-0', outcome: 'eligible', canonicalId: 'CL-t1' }], remedyInventory: 'complete' })
    expect(value(result.detection.unknown.equalProblem)).toBe(1)
    expect(value(result.detection.all.equalPr)).toBe(1)
    expect(value(result.reliability.outcomes.eligible.perAdmittedReview)).toBe(1)
    expect(value(result.reliability.outcomes.refuted.perAdmittedReview)).toBe(0)
    expect(reason(result.detection.serious.equalProblem)).toBe('No references in this band.')
    expect(result.limits).toMatchObject({ unknownImpact: 1, auditComplete: false })
    await rm(single.root, { recursive: true })
    const pending = await exported('pending')
    expect(pending.data.outcomes[0]?.trials.map(trial => trial.state)).toEqual(['resolved', 'pending'])
    expect(reason(card(pending.data, 'setup').detection.all.equalPr)).toBe('1 scheduled trial awaits execution.')
    expect(card(pending.data, 'setup').detection.all.observed).toEqual({ caught: 1, determined: 1 })
    await rm(pending.root, { recursive: true })
  })

  test('the fixture preview writes a current export with a readable detail for every attempt', async () => {
    const root = await mkdtemp(join(tmpdir(), 'fixture-preview-'))
    let printed = ''
    expect(await fixturePreview(['--out', root], text => { printed += text })).toBe(0)
    expect(printed).toContain('Not benchmark evidence')
    const data = datasetSchema.parse(JSON.parse(await readFile(join(root, 'benchmark.json'), 'utf8')))
    expect(data.evidence.coverage.complete).toBe(false)
    for (const attempt of data.attempts)
      expect(detailSchema.parse(JSON.parse(await readFile(join(root, attempt.detailUrl.replace('/data/', '')), 'utf8'))).id).toBe(attempt.id)
    await rm(root, { recursive: true })
  })

  test('the default fixture preview keeps both editions and their evidence under the deployed base path', async () => {
    const root = await mkdtemp(join(tmpdir(), 'fixture-editions-'))
    try {
      const result = Bun.spawnSync([process.execPath, join(import.meta.dir, '../../tools/fixture_preview.ts')], {
        cwd: root, stdout: 'ignore', env: { ...process.env, BASE_PATH: '/bench/' },
      })
      if (result.exitCode !== 0) throw new Error(result.stderr.toString())
      for (const edition of ['', '/last-push']) {
        const directory = join(root, 'public', edition, 'data')
        const data = datasetSchema.parse(await Bun.file(join(directory, 'benchmark.json')).json())
        const attempt = data.attempts[0]!
        expect(attempt.detailUrl).toBe(`/bench${edition}/data/attempts/${attempt.id}.json`)
        const detail = detailSchema.parse(await Bun.file(join(directory, 'attempts', `${attempt.id}.json`)).json())
        expect(detail.recordUrl).toBe(`/bench${edition}/data/fixture-evidence.json`)
        expect(await Bun.file(join(directory, 'fixture-evidence.json')).exists()).toBe(true)
      }
    } finally {
      await rm(root, { recursive: true })
    }
  })

  test('the scorecard command reports the same kernel selection and values as the explorer', async () => {
    const single = task('single', [family('one')]), many = task('many', Array.from({ length: 10 }, (_, index) => family(`m${index}`)))
    const data = build([single, many], {
      a: [[single, [review(single, ['one'])]], [many, [review(many, [])]]],
      b: [[single, [review(single, [])]], [many, [review(many, many.families.slice(0, 9).map(item => item.id))]]],
      sparse: [[single, [review(single, ['one'])]]] }, { experimental: ['sparse'] })
    const root = await mkdtemp(join(tmpdir(), 'scorecard-'))
    const path = join(root, 'benchmark.json')
    await writeFile(path, JSON.stringify(data))
    const run = async (...flags: string[]) => {
      let stdout = ''
      const exitCode = await scorecardCommand(['--data', path, ...flags], { out: text => { stdout += text }, error: () => {} })
      return { exitCode, stdout }
    }
    const board = leaderboard(data, { selected: ['a', 'b'], candidateTaskIds: ['single', 'many'], concern: null })
    const printed = JSON.parse((await run('--json')).stdout)
    expect(printed.selection).toEqual(board.selection)
    expect(printed.cards).toEqual(JSON.parse(JSON.stringify(board.cards.filter(item => item.configurationId !== 'sparse'))))
    expect(printed.orderingConflicts.all).toMatchObject([{ a: 'a', b: 'b' }])
    const text = (await run()).stdout
    expect(text).toContain('Detection, all: equal-problem 9.1%; equal-PR 50.0%; 11 problems on 2 PRs; observed 1/11 caught.')
    expect(text).toContain('Aggregation-sensitive orderings: unknown: a and b; all: a and b.')
    expect(text).toContain('Matched refuted per admitted review on 2/2 PRs: a 0.00 (2/2 trials admitted overall); b 0.00 (2/2 trials admitted overall). Excluded: none. Partly admitted matched PRs: none.')
    expect((await run('--configuration', 'ghost')).exitCode).toBe(1)
    await writeFile(path, JSON.stringify({ ...data, schemaVersion: 3 }))
    expect((await run()).exitCode).toBe(2)
    await rm(root, { recursive: true })
  })

  test('the scorecard command does not call a caught-plus-pending family a confirmed miss', async () => {
    const subject = task('pr', [family('s', 'serious')])
    const data = build([subject], { a: [[subject, [review(subject, ['s']), { attempts: [], pending: true }]]] })
    const root = await mkdtemp(join(tmpdir(), 'scorecard-pending-'))
    const path = join(root, 'benchmark.json')
    await writeFile(path, JSON.stringify(data))
    let stdout = ''
    expect(await scorecardCommand(['--data', path], { out: text => { stdout += text }, error: () => {} })).toBe(0)
    expect(stdout).toContain('Repeated serious misses: unavailable (1 serious outcome is undetermined.); 1 serious references with observed misses or undetermined outcomes.')
    expect(stdout).not.toContain('not caught in at least one scheduled trial')
    await rm(root, { recursive: true })
  })
})

describe('pre-existing problems raised', () => {
  type Problem = NonNullable<Task['preExistingProblems']>[number]
  const preExisting: Problem = { id: 'OP-1', title: 'Pre-existing lost write', trigger: 'Concurrent writes', consequence: 'Lost update',
    requiredOutcome: 'Preserve writes', concerns: ['Reliability'], impact: 'serious', admissionUrl: '/fixture/ruling' }
  const minor: Problem = { ...preExisting, id: 'OP-2', title: 'Pre-existing dropped header', impact: 'other-material' }
  const subject = (problems = [preExisting], id = 'pre-existing') => task(id, [], 'audited-clean', { preExistingProblems: problems })
  type Result = 'raised' | 'not-raised' | 'unresolved'
  const assessed = (pr: ReturnType<typeof task>, outcome: Result, others: Record<string, Result> = {}) => {
    const results = Object.entries({ [preExisting.id]: outcome, ...others })
    return review(pr, null, { assessment: assessment(pr, [], {
      claims: results.flatMap(([id, result]) => result === 'raised' ? [claim(`c-${id}`, 'scope-excluded')] : []),
      preExistingProblems: results.map(([problemId, result]) => ({ problemId, outcome: result, claimIds: result === 'raised' ? [`c-${problemId}`] : [],
        saysWhat: result === 'raised' ? 'yes' : result === 'not-raised' ? 'no' : 'cannot-tell', identifiesCause: 'no' })) }) })
  }
  const serious = (data: Dataset, concern: string | null = null) => card(data, 'a', concern).preExisting.labels.serious

  test('counts per admitted repetition, excludes failed and superseded attempts, and leaves ordinary dimensions unchanged', () => {
    const pr = subject(), first = assessed(pr, 'raised'), second = assessed(pr, 'raised'), quiet = assessed(pr, 'not-raised')
    const data = build([pr], { a: [[pr, [{ attempts: [failed(pr), first] }, second, quiet, failed(pr)]]] })
    const result = card(data, 'a')
    expect(result.preExisting.labels.serious).toMatchObject({ catalog: 1, admitted: 3, assessed: 3, unresolved: 0,
      observed: { raised: 2, problems: 1, reviews: 2 }, raised: { kind: 'available', value: 2 } })
    const without = structuredClone(data)
    for (const row of without.attempts) if (row.assessment) row.assessment.preExistingProblems = null
    const ordinary = ({ preExisting: _preExisting, ...rest }: ReturnType<typeof scorecard>) => rest
    expect(ordinary(result)).toEqual(ordinary(card(without, 'a')))
    expect(result.controls.silent).toBe(3)
    expect(result.detection.all.equalProblem.kind).toBe('unavailable')
  })

  test('gives each count separately for serious and for other-material problems and adds no total', () => {
    const pr = subject([preExisting, minor])
    const data = build([pr], { a: [[pr, [assessed(pr, 'raised', { [minor.id]: 'raised' }), assessed(pr, 'raised', { [minor.id]: 'not-raised' }),
      assessed(pr, 'not-raised', { [minor.id]: 'not-raised' })]]] })
    const result = card(data, 'a').preExisting
    expect(Object.keys(result).sort()).toEqual(['candidates', 'labels'])
    expect(result.labels.serious).toMatchObject({ catalog: 1, admitted: 3, assessed: 3, raised: { kind: 'available', value: 2 },
      problems: { kind: 'available', value: 1 }, reviews: { kind: 'available', value: 2 }, rows: [{ problemId: preExisting.id, raised: 2 }] })
    expect(result.labels['other-material']).toMatchObject({ catalog: 1, admitted: 3, assessed: 3, raised: { kind: 'available', value: 1 },
      problems: { kind: 'available', value: 1 }, reviews: { kind: 'available', value: 1 }, rows: [{ problemId: minor.id, raised: 1 }] })
  })

  test('withholds one label for its own reason and leaves the other final', () => {
    const grave = subject(), light = subject([minor], 'light')
    const quiet = (outcome: Result) => review(light, null, { assessment: assessment(light, [], { preExistingProblems: [
      { problemId: minor.id, outcome, claimIds: [], saysWhat: outcome === 'unresolved' ? 'cannot-tell' : 'no', identifiesCause: 'no' }] }) })
    const withheld: [Attempt | Trial, string][] = [[assessed(grave, 'unresolved'), 'Whether a pre-existing problem was raised is unresolved.'],
      [review(grave, null), 'Admitted reviews await pre-existing-problem assessment.'],
      [{ attempts: [failed(grave)], pending: true }, 'Scheduled trials await execution.']]
    for (const [extra, reason] of withheld) {
      const result = card(build([grave, light], { a: [[grave, [assessed(grave, 'raised'), extra]], [light, [quiet('not-raised')]]] }), 'a').preExisting.labels
      expect(result.serious.raised).toEqual({ kind: 'unavailable', reason })
      expect(result.serious.observed.raised).toBe(1)
      expect(result['other-material'].raised).toEqual({ kind: 'available', value: 0 })
    }
    const only = card(build([grave], { a: [[grave, [assessed(grave, 'raised')]]] }), 'a').preExisting.labels
    expect(only.serious.raised).toEqual({ kind: 'available', value: 1 })
    expect(only['other-material']).toMatchObject({ catalog: 0,
      raised: { kind: 'unavailable', reason: 'No approved pre-existing problem in this selection is labelled other-material.' } })
  })

  test('a problem without an approved label withholds both labels', () => {
    const pr = subject([preExisting, { ...minor, impact: 'unknown' }])
    const result = card(build([pr], { a: [[pr, [assessed(pr, 'raised', { [minor.id]: 'raised' })]]] }), 'a').preExisting.labels
    for (const label of preExistingLabels) expect(result[label].raised).toEqual({ kind: 'unavailable', reason: '1 pre-existing problem awaits an impact label.' })
    expect([result.serious.observed.raised, result['other-material'].catalog]).toEqual([1, 0])
  })

  test('keeps the observed count and catalog available when a result is unresolved or coverage or admission is incomplete', () => {
    const pr = subject()
    for (const extra of [assessed(pr, 'unresolved'), review(pr, null), { attempts: [failed(pr)], pending: true as const }]) {
      const result = serious(build([pr], { a: [[pr, [assessed(pr, 'raised'), extra]]] }))
      expect(result.catalog).toBe(1)
      expect(result.observed.raised).toBe(1)
      expect(result.raised.kind).toBe('unavailable')
    }
    const missing = build([pr, task('missing', [])], { a: [[pr, [assessed(pr, 'raised')]]] })
    expect(serious(missing).raised.kind).toBe('unavailable')
  })

  test('complete silence is a zero count and empty selections are unavailable', () => {
    const pr = subject()
    expect(value(serious(build([pr], { a: [[pr, [assessed(pr, 'not-raised')]]] })).raised)).toBe(0)
    expect(serious(build([pr], { a: [[pr, [failed(pr)]]] })).raised.kind).toBe('unavailable')
    const plain = task('plain', [])
    for (const label of preExistingLabels) expect(card(build([plain], { a: [[plain, [review(plain, [])]]] }), 'a').preExisting.labels[label].raised)
      .toEqual({ kind: 'unavailable', reason: 'No approved pre-existing problems in this selection.' })
    expect(serious(build([pr], { a: [[pr, [assessed(pr, 'raised')]]] }), 'Security').catalog).toBe(0)
  })

  test('keeps pending admission unavailable and preserves independent false claims and unsafe remedies', () => {
    const pr = subject(), found = assessed(pr, 'raised')
    if (!found.assessment) throw new Error('fixture needs assessment')
    found.assessment.claims.push(claim('false', 'refuted'))
    found.assessment.recommendations.push(remedy('unsafe', [`c-${preExisting.id}`], 'unsafe'))
    const data = build([pr], { a: [[pr, [found]]] }, { candidates: [{ id: 'pending', taskId: pr.id, kind: 'pre-existing-problem',
      recordedAt: '2026-10-13T00:00:00Z', claim: 'Another pre-existing fault', limits: 'Not admitted', relevance: 'Reliability' }] })
    const result = card(data, 'a')
    expect(result.preExisting.labels.serious.raised).toEqual({ kind: 'unavailable', reason: 'Pre-existing-problem candidates await admission.' })
    expect(result.preExisting.labels.serious.observed.raised).toBe(1)
    expect(result.controls.alarmed).toBe(1)
    expect(result.remedies.unsafe).toBe(1)
  })

  test('the command prints each label on its own lines and the controls wording in force', async () => {
    const pr = subject([preExisting, minor])
    const data = build([pr], { a: [[pr, [assessed(pr, 'raised', { [minor.id]: 'not-raised' })]]] })
    const root = await mkdtemp(join(tmpdir(), 'scorecard-'))
    const path = join(root, 'benchmark.json')
    await writeFile(path, JSON.stringify(data))
    let stdout = ''
    expect(await scorecardCommand(['--data', path], { out: text => { stdout += text }, error: () => {} })).toBe(0)
    expect(stdout).toContain('Pre-existing problems raised, serious: 1 per review and problem; 1 distinct problems; 1 reviews that raised one. Observed: 1 raised; 1/1 reviews assessed; 1 approved problems; 0 unresolved; 0 pending candidates.\n  OP-1: observed raised 1 times; 1 assessments; 0 unresolved.')
    expect(stdout).toContain('Pre-existing problems raised, other-material: 0 per review and problem; 0 distinct problems; 0 reviews that raised one. Observed: 0 raised; 1/1 reviews assessed; 1 approved problems; 0 unresolved; 0 pending candidates.\n  OP-2: observed raised 0 times; 1 assessments; 0 unresolved.')
    expect(stdout).toContain('without a refuted or unproven claim;')
    expect(stdout).not.toContain('unsupported claim')
    await rm(root, { recursive: true })
  })
})
