import { useContext, useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import { ArrowLeftRight, ArrowUp, ChartNoAxesCombined, ChevronDown, ChevronRight, CircleCheck, ScanSearch, TableProperties } from 'lucide-react'
import { Combobox, Group, Menu, Paper, Select, Stack, Switch, Table, Tabs, Text, Title, VisuallyHidden, useCombobox } from '@mantine/core'
import type { Configuration, Dataset } from '../lib/data'
import { bandLabels, compact, conditionDifferences, detectionLabel, failureSummary, foundLabels, duration, estimatorLabels, lowerFirst, measured, minimum, percent, perReview, plural, points, reading, scaled, share } from '../lib/metrics'
import type { DetectionView, Reading } from '../lib/metrics'
import { bands, candidates as pendingFamilies, conditionalMetrics, estimators, matched, orderingConflicts, overviewOrder, pairwise, pendingCandidates, preExistingLabels, recommend, referenceCoverage } from '../lib/scoring'
import type { ConditionalMetric, Estimator, Pairwise, PreExistingLabel, Scorecard, Selection } from '../lib/scoring'
import { comparisonPair, scorecardTabs } from '../lib/view'
import type { Inspection, ScorecardTab, Section } from '../lib/view'
import { ClaimLabels } from './ClaimLabels'
import { compactSetupLabel, Mark, seriesColor, SeriesGrouping, SetupName, setupLabel, setupParts } from './Chart'
import { costNote, costText, DataTable, Disclosure, Referenced, Rich, Value } from './Reading'
import { SeriousMisses } from './SeriousMisses'
import type { Column } from './Reading'
import { VendorMark } from './VendorMark'

const signed = (value: number) => `${value > 0 ? '+' : value < 0 ? '−' : ''}${Math.abs(value).toFixed(1)} points`
const span = (range: { low: number; high: number }) => `${percent(range.low * 100)} to ${percent(range.high * 100)}`
const reasons = (counts: Record<string, number>) => Object.entries(counts).map(([reason, count]) => `${count} ${reason}`).join('; ') || 'None'
const averages: Record<Estimator, string> = { equalProblem: 'per problem', equalPr: 'per PR' }
const matchedLabels: Record<ConditionalMetric, string> = {
  refuted: 'Refuted claims per review', unsupported: 'Unproven claims per review', unresolved: 'Unresolved claims per review',
  harmful: 'Unsafe fixes per review', clean: 'Correctly silent share of admitted control reviews',
}

function harm(card: Scorecard): Reading {
  const { harm: bound, safe, unsafe } = card.remedies
  if (bound.kind === 'lower-bound') return { text: minimum(bound.perAdmittedReview.toFixed(2)), reason: null }
  return { text: 'Unavailable', reason: bound.kind === 'observed' ? `${unsafe} unsafe among ${safe + unsafe} assessed remedies so far. ${bound.reason}` : bound.reason }
}

export function MethodologyViews({ fullTable, dataset, configurations, cards, selection, detection, now, onInspect, tab, onTab, compareA, compareB, onPlotPair, onCompare }: {
  onPlotPair?: (a: string, b: string) => void
  compareA?: string; compareB?: string; onCompare: (a?: string, b?: string) => void
  fullTable?: ReactNode; dataset: Dataset; configurations: Configuration[]; cards: Scorecard[]; selection: Selection; detection: DetectionView; now: Date
  onInspect: (inspection: Inspection, section?: Section) => void; tab: ScorecardTab; onTab: (tab: ScorecardTab) => void
}) {
  const [metric, setMetric] = useState<ConditionalMetric>('refuted')
  const [showTables, setShowTables] = useState(false)
  const { band, estimator } = detection
  const byName = configurations.flatMap(configuration => {
    const card = cards.find(item => item.configurationId === configuration.id)
    return card ? [{ configuration, card }] : []
  }).sort((left, right) => left.configuration.short.localeCompare(right.configuration.short))
  const rows = overviewOrder(byName, row => ({ name: row.configuration.short, card: row.card }), { column: 'detection', direction: 'descending' }, band, estimator)
  type Row = (typeof rows)[number]
  const key = (row: Row) => row.configuration.id
  const grouping = useContext(SeriesGrouping)
  const tint = (row: Row) => seriesColor(row.configuration, grouping)
  const setup: Column<Row> = { label: 'Setup', value: row => row.configuration.short, render: row => <button type="button" className="text-button setup-open" aria-description="Inspect evidence" onClick={() => onInspect({ kind: 'configuration', id: key(row) })}><SetupName configuration={row.configuration} /></button> }
  const short = (id: string) => {
    const configuration = configurations.find(item => item.id === id)
    return configuration ? setupLabel(configuration) : id
  }
  const task = (taskId: string) => dataset.tasks.find(item => item.id === taskId)
  const name = (taskId: string) => {
    const found = task(taskId)
    return found ? `${found.repo} #${found.pr}` : taskId
  }
  const coverage = referenceCoverage(dataset, selection)
  const conflicts = orderingConflicts(rows.map(row => row.card), band)
  const common = matched(dataset, rows.map(key), selection, metric)
  const novel = pendingCandidates(dataset, selection.taskIds, now)
  const awaiting = dataset.tasks.filter(item => selection.taskIds.includes(item.id))
    .flatMap(item => pendingFamilies(item, selection.concern).map(family => ({ taskId: item.id, family })))
  const samples = rows.flatMap(row => row.card.advice.dossiers).flatMap(dossier => dossier.sample ?? [])
    .filter((sample, index, all) => all.findIndex(other => JSON.stringify(other) === JSON.stringify(sample)) === index)
  const choices = rows.map(row => {
    const cost = row.card.cost.perTrial
    return { configuration: row.configuration, found: share(row.card.detection[band][estimator]).text, bounded: cost.kind === 'atLeast',
      cost: cost.kind === 'unavailable' ? 'No cost' : costText(row.configuration, configurations)(cost.value) }
  })
  const pair = comparisonPair(rows, compareA, compareB)
  const a = pair.a.kind === 'chosen' ? pair.a.row : undefined
  const b = pair.b.kind === 'chosen' ? pair.b.row : undefined
  const sides = [pair.a, pair.b]
  const lost = (['A', 'B'] as const).flatMap((side, index) => {
    const slot = sides[index]
    if (slot?.kind !== 'missing') return []
    const known = dataset.configurations.find(item => item.id === slot.id)
    if (known?.experimental && !configurations.some(item => item.experimental)) return `Setup ${side}, ${setupLabel(known)}, is an experiment listed only in the full table. Choose another.`
    return known ? `Filters hide setup ${side}, ${setupLabel(known)}. Include it in Filters or choose another.`
      : `This link’s setup ${side} isn’t in these results. Choose another.`
  })
  const plotPair = a && b && onPlotPair && [a, b].every(row =>
    row.card.cost.perTrial.kind !== 'unavailable' && row.card.detection[band][estimator].kind === 'available')
    ? () => onPlotPair(key(a), key(b)) : undefined
  const comparison = a && b ? pairwise(a.card, b.card, band) : null
  const gap = comparison && reading(comparison.full[estimator].delta, value => signed(value * 100))
  const pairProblems = comparison && referenceCoverage(dataset, { ...selection, taskIds: comparison.taskIds }).bands[band]
  const omissionRange = comparison ? measured(comparison.omissionRange[estimator]) : null
  const compared = [a, b].flatMap(side => side ? [side.configuration] : [])
  const differences = a && b ? conditionDifferences([a.configuration, b.configuration]) : []
  const advice = a && b ? recommend(dataset, a.card, b.card, selection) : null
  const scope = band === 'all' ? 'any' : bandLabels[band].toLowerCase()
  // A withheld recommendation is not a tie: the reasons say what is still missing.
  const recommendation = (label: string, result: NonNullable<typeof advice>['impact'], basis?: string) => <Text size="sm" key={label}><b>{label}:</b> {result.kind === 'none' ? 'no verdict yet'
    : `${result.kind}, ${result.prefer ? `prefers ${short(result.prefer)}` : 'no preference'}${basis ? `, from ${basis}` : ''}`}{result.reasons.length > 0 && `. ${result.reasons.join(' ')}`}</Text>
  const seriousPrs = a && b ? pairwise(a.card, b.card, 'serious').taskIds : []
  const seriousBasis = `${plural(referenceCoverage(dataset, { ...selection, taskIds: seriousPrs }).bands.serious, 'serious problem')} on ${plural(seriousPrs.length, 'shared PR')}`
  const adviceTable = <DataTable label="Supported advice benefit, sampled" rows={rows} rowKey={key} tint={tint} minWidth={900} columns={[setup,
    { label: 'Sampled: benefit supported', value: row => String(row.card.advice.supported) }, { label: 'Sampled: benefit unsupported', value: row => String(row.card.advice.unsupported) },
    { label: 'Sampled: unresolved', value: row => String(row.card.advice.unresolved) },
    { label: 'Reviews sampled / usable', value: row => `${row.card.advice.sampledReviews} / ${row.card.advice.admitted}` },
    { label: 'Generic advisory dossiers, benefit unmeasured', value: row => String(row.card.advice.generic) }]} />
  const primary: { value: ScorecardTab; label: string; icon: typeof ScanSearch }[] = [
    { value: 'detection', label: 'Detection', icon: ScanSearch },
    { value: 'reliability', label: 'Reliability', icon: CircleCheck },
    { value: 'usage', label: 'Cost and time', icon: ChartNoAxesCombined },
    { value: 'comparison', label: 'Compare setups', icon: ArrowLeftRight },
    { value: 'table', label: 'Full table', icon: TableProperties },
  ]
  const more: { value: ScorecardTab; label: string }[] = [
    { value: 'misses', label: 'Serious misses' }, { value: 'pre-existing', label: 'Pre-existing' },
    { value: 'remedies', label: 'Remedies' }, { value: 'advice', label: rows.some(row => row.card.advice.sampledReviews > 0) ? 'Advice benefit' : 'Advice benefit (no data yet)' },
    { value: 'controls', label: 'Controls' }, { value: 'delivery', label: 'Delivery' },
    { value: 'candidates', label: `Pending candidates (${novel.length + awaiting.length})` },
  ]
  const extra = more.find(item => item.value === tab)
  const changeTab = (value: string | null) => {
    const next = scorecardTabs.find(item => item === value)
    if (next) onTab(next)
  }
  return <Paper withBorder radius="lg" className="methodology-panel" id="dimensions" tabIndex={-1}>
    <div className="dimension-head"><Title order={3}>Full numbers</Title>
      {tab === 'comparison' && rows.length > 0 && <a className="measure-link" href="#measure-lead" onClick={event => {
        if (!event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey) plotPair?.()
      }}>{plotPair ? 'Plot A/B' : 'Charts'}<ArrowUp size={14} aria-hidden="true" /></a>}
      </div>
    <Tabs value={tab} onChange={changeTab} className="dimension-tabs">
      <Select className="dimension-select" aria-label="Measure" size="sm" maxDropdownHeight={316} allowDeselect={false} value={tab} onChange={changeTab}
        data={[{ group: 'Overview', items: primary.map(({ value, label }) => ({ value, label })) }, { group: 'More measures', items: more }]} />
      <div className="dimension-nav">
        <Tabs.List aria-label="Full numbers">
          {primary.map(({ value, label, icon: Icon }) => <Tabs.Tab key={value} value={value} leftSection={<Icon size={15} aria-hidden="true" />}>{label}</Tabs.Tab>)}
          {extra && <Tabs.Tab value={extra.value}>{extra.label}</Tabs.Tab>}
        </Tabs.List>
        <Menu position="bottom-end" width={228} returnFocus>
          <Menu.Target><button className="text-button dimension-more" type="button">More measures<ChevronDown size={15} aria-hidden="true" /></button></Menu.Target>
          <Menu.Dropdown className="dimension-menu">
            {more.map(item => <Menu.Item key={item.value} aria-current={item.value === tab || undefined} onClick={() => onTab(item.value)}>{item.label}</Menu.Item>)}
          </Menu.Dropdown>
        </Menu>
      </div>

      <Tabs.Panel value="table">{fullTable}</Tabs.Panel>
      <Tabs.Panel value="detection" ><Stack>
        <TabIntro lede="How many known problems each setup caught, averaged over its repeated runs on each PR.">Recovery of each reference problem is averaged over the PR's scheduled trials; a resolved trial without an admitted review counts as not caught. Unresolved recoveries also receive zero credit and stay in the denominator, with an annotation counting affected problems and detection decisions. Both averages are shown. Problems weighted equally is the primary average for the serious and other-material bands; the unknown and all-reference bands have no preferred average. A serious reference is one the implementer had to be made aware of before release. An other-material reference earns credit when a review raises it but did not have to be raised.</TabIntro>
        <Title order={4}>Detection by impact band and average</Title>
        <DataTable label="Detection by impact band and average" sortedBy={`${bandLabels[band]}, ${averages[estimator]}`} rows={rows} rowKey={key} tint={tint} minWidth={1120} columns={[setup,
          ...bands.flatMap(item => estimators.map((average): Column<Row> => ({ label: `${bandLabels[item]}, ${averages[average]}`, value: row => share(row.card.detection[item][average], row.card.detection[item].zeroCredit.reason) }))),
          { label: 'All labelled serious caught', value: row => share(row.card.seriousCaught.equalPr, row.card.detection.serious.zeroCredit.reason) },
          { label: 'Repeated serious misses', value: row => reading(row.card.seriousMisses.repeated, String) }]} />
        <Text size="sm" className="footnote">Approved references on the selected PRs: {bands.map(item => `${coverage.bands[item]} ${bandLabels[item].toLowerCase()}`).join(' · ')}.{coverage.pendingFamilies > 0 && ` ${coverage.pendingFamilies} more ${coverage.pendingFamilies === 1 ? 'awaits' : 'await'} an eligibility ruling.`}{novel.length > 0 && ` ${novel.length} new candidate${novel.length === 1 ? ' awaits' : 's await'} a ruling.`}</Text>
        <Text size="xs" c="dimmed" className="footnote">All labelled serious caught is the share of scheduled trials that caught every serious reference of a PR, averaged over PRs with one. A repeated serious miss is a serious reference not caught in two or more scheduled trials.</Text>
        {conflicts.length > 0 && <Disclosure title={`The two averages order ${conflicts.length === 1 ? 'one pair' : `${conflicts.length} pairs`} of setups differently`}>
          <Text size="sm" mb={8}>In the {bandLabels[band].toLowerCase()} band, which of these setups finds more depends on the average chosen.</Text>
          <ul className="pair-list">{conflicts.map(pair => <li key={`${pair.a}/${pair.b}`}>{short(pair.a)}<ArrowLeftRight size={14} aria-label="and" />{short(pair.b)}</li>)}</ul></Disclosure>}
        <Disclosure title={`Counts behind ${lowerFirst(foundLabels[band])}`}><DataTable label={`Counts behind ${lowerFirst(foundLabels[band])}`} rows={rows} rowKey={key} tint={tint} minWidth={1000} columns={[setup,
          { label: 'Problems / PRs with one', value: row => `${row.card.detection[band].problems} / ${row.card.detection[band].prs}` },
          { label: 'Observed caught / determined', value: row => `${row.card.detection[band].observed.caught} / ${row.card.detection[band].observed.determined}` },
          { label: 'Usable reviews / trials', value: row => `${row.card.detection[band].admittedOnly.admittedReviews} / ${row.card.detection[band].admittedOnly.scheduledTrials}` },
          { label: `Admitted reviews only, ${averages[estimator]}`, value: row => share(row.card.detection[band].admittedOnly[estimator], row.card.detection[band].zeroCredit.reason) },
          { label: 'Range with one PR left out', value: row => reading(row.card.detection[band].omissions[estimator], span) },
          { label: 'Each linked claim as its own unit', value: row => reading(row.card.detection[band].grouping, grouping => `${percent(grouping[estimator] * 100)} over ${grouping.units} units`) }]} />
        <Text size="xs" c="dimmed" className="footnote">Observed counts are outcomes determined so far and are not a final rate. The admitted-only figure excludes failed trials, so it describes delivered reviews rather than the setup. The left-out range shows sensitivity to these PRs, not a confidence interval.</Text></Disclosure>
      </Stack></Tabs.Panel>

      <Tabs.Panel value="misses" ><Stack>
        <TabIntro lede="Which serious known problems each setup did not catch, trial by trial." />
        <Title order={4} id="serious-misses" className="visually-hidden">Serious references not caught</Title>
        <SeriousMisses dataset={dataset} configurations={configurations} cards={cards} selection={selection} onInspect={inspection => onInspect(inspection, 'serious-misses')} />
      </Stack></Tabs.Panel>

      <Tabs.Panel value="delivery" ><Stack>
        <TabIntro ordered lede="Whether each planned run produced a usable review, and how many attempts that took.">A scheduled trial is one planned repetition on a PR. It is admitted when its last attempt delivered a usable review, failed when it resolved without one, and pending while a replacement is owed. Replaced attempts stay in the counts and in the cost.</TabIntro>
        <DataTable label="Delivery and completion" rows={rows} rowKey={key} tint={tint} minWidth={1150} columns={[setup,
          { label: 'PRs run / selected', value: row => `${row.card.coverage.ran} / ${row.card.coverage.selected}` },
          { label: 'Scheduled trials', value: row => String(row.card.delivery.scheduled) }, { label: 'Admitted', value: row => String(row.card.delivery.admitted) },
          { label: 'Reported complete', value: row => String(row.card.delivery.complete) }, { label: 'Failed', value: row => String(row.card.delivery.unadmitted) },
          { label: 'Pending', value: row => String(row.card.delivery.pending) }, { label: 'Attempts', value: row => String(row.card.delivery.attempts) },
          { label: 'Replacements', value: row => String(row.card.delivery.replacements) },
          { label: 'Failure reasons', value: row => failureSummary(row.card.delivery.failureReasons) }, { label: 'Pending reasons', value: row => reasons(row.card.delivery.pendingReasons) }]} />
      </Stack></Tabs.Panel>

      <Tabs.Panel value="reliability" ><Stack>
        <TabIntro ordered lede="How often a delivered review made a claim that was wrong or not shown to be right.">Rates divide distinct claims by admitted reviews, the denominator shown beside them. Unsupported claims are not proven false. A setup with no admitted review has no rate: silence from a failed trial is not reliability. Rates stay unavailable while a trial is pending or an admitted review awaits assessment.</TabIntro>
        <SectionJumps sections={[['claim-outcomes', 'Claim outcomes'], ['claim-labels', 'Claim labels'], ['matched-prs', 'Matched PRs']]} />
        <Title order={4} id="claim-outcomes" tabIndex={-1}>Claim outcomes per review</Title>
        <DataTable label="Claim outcomes per review" rows={rows} rowKey={key} tint={tint} minWidth={1300} columns={[setup,
          { label: 'Usable reviews / trials', value: row => `${row.card.delivery.admitted} / ${row.card.delivery.scheduled}` },
          { label: 'Graded / usable reviews', value: row => `${row.card.reliability.assessed} / ${row.card.reliability.admitted}` },
          { label: 'Per review, items', value: row => perReview(row.card.reliability.itemsPerAdmittedReview) },
          { label: 'Per review, refuted', value: row => perReview(row.card.reliability.outcomes.refuted.perAdmittedReview) },
          { label: 'Per review, unproven', value: row => perReview(row.card.reliability.outcomes.unsupported.perAdmittedReview) },
          { label: 'Per review, unresolved', value: row => perReview(row.card.reliability.outcomes.unresolved.perAdmittedReview) },
          { label: 'Reviews with a claim, refuted', value: row => share(row.card.reliability.outcomes.refuted.reviewFraction) },
          { label: 'Reviews with a claim, unproven', value: row => share(row.card.reliability.outcomes.unsupported.reviewFraction) },
          { label: 'Claims, out of scope', value: row => String(row.card.reliability.outcomes['scope-excluded'].distinct) },
          { label: 'Claims, repeated', value: row => String(row.card.reliability.duplicates) }, { label: 'Mixed-outcome items', value: row => String(row.card.reliability.mixedItems) }]} />
        <Text size="xs" c="dimmed" className="footnote">Claim counts are distinct claims in assessed admitted reviews. Repeated claims count extra occurrences; mixed items hold claims with different outcomes. Item counts measure volume, not reading time.</Text>
        <Title order={4} id="claim-labels" tabIndex={-1}>Claim labels per review</Title>
        <ClaimLabels rows={rows.map(row => ({ id: key(row), configuration: row.configuration, rates: row.card.reliability.labelsPerAdmittedReview }))} />
        <Title order={4} id="matched-prs" tabIndex={-1}>Matched on commonly admitted PRs</Title>
        <Group align="end"><Select label="Matched measure" aria-label="Matched measure" value={metric} w={360} allowDeselect={false}
          data={conditionalMetrics.map(item => ({ value: item, label: matchedLabels[item] }))} onChange={value => { const next = conditionalMetrics.find(item => item === value); if (next) setMetric(next) }} /></Group>
        <Text size="sm">{common.included.length} of {common.included.length + common.excluded.length} selected PRs are included: those where every selected setup has admitted reviews assessed well enough for this measure. Each included PR has equal weight.</Text>
        <DataTable label={`${matchedLabels[metric]} on matched PRs`} rows={common.rows} rowKey={row => row.configurationId} minWidth={760} columns={[
          { label: 'Setup', value: row => short(row.configurationId), render: row => {
            const found = configurations.find(configuration => configuration.id === row.configurationId)
            return found ? <SetupName configuration={found} /> : short(row.configurationId)
          } },
          { label: `${matchedLabels[metric]}, matched PRs`, value: row => metric === 'clean' ? share(row.equalPr) : perReview(row.equalPr) },
          { label: 'Usable reviews / trials, all selected PRs', value: row => `${row.delivery.admitted} / ${row.delivery.scheduled}` },
          { label: 'Matched PRs admitted only in part', value: row => String(row.selectivelyAdmitted) }]} />
        {common.excluded.length > 0 && <div><Text size="sm" fw={700}>Excluded PRs</Text><ul className="reason-list">{common.excluded.map(row => <li key={row.taskId}>{name(row.taskId)}: {row.reason}</li>)}</ul></div>}
        <Text size="xs" c="dimmed" className="footnote">Matching removes PRs a setup did not deliver on. A setup that admitted only some trials of a matched PR is still measured on the reviews it delivered, so that selection remains.</Text>
      </Stack></Tabs.Panel>

      <Tabs.Panel value="remedies" ><Stack>
        <TabIntro ordered lede="Whether proposed fixes would solve their problem, and whether applying them would do harm.">Sufficiency asks whether a recommendation resolves the problem it addresses; safety asks, independently, whether applying it does harm. New first-grader assessments check safety only for sufficient or partial fixes; the second grader omits safety. Historical assessments retain their original coverage. A recommendation without a safety assessment is unassessed, never safe. The assessed subset is selected for usefulness, so its unsafe share does not describe all advice. Only when admission is final and no trial is pending are unsafe recommendations per admitted review a lower bound, because unassessed ones could add to it. Pending cohorts show observed counts and assessed exposure without a final-cohort bound.</TabIntro>
        <DataTable label="Remedy sufficiency and safety" rows={rows} rowKey={key} tint={tint} minWidth={1250} columns={[setup,
          { label: 'Reviews listed / usable', value: row => `${row.card.remedies.inventoried} / ${row.card.remedies.admitted}` },
          { label: 'Recommendations', value: row => String(row.card.remedies.recommendations) }, { label: 'Safety, assessed safe', value: row => String(row.card.remedies.safe) },
          { label: 'Safety, assessed unsafe', value: row => String(row.card.remedies.unsafe) }, { label: 'Safety, unassessed', value: row => String(row.card.remedies.unassessed) },
          { label: 'Unsafe fixes per review', value: row => harm(row.card) },
          { label: 'Unsafe share of assessed remedies', value: row => share(row.card.remedies.unsafePerAssessedRemedy) },
          { label: 'Fix for a caught problem, sufficient', value: row => String(row.card.remedies.sufficiency.sufficient) },
          { label: 'Fix for a caught problem, partial', value: row => String(row.card.remedies.sufficiency.partial) },
          { label: 'Fix for a caught problem, ineffective', value: row => String(row.card.remedies.sufficiency.ineffective) }, { label: 'Fix for a caught problem, none offered', value: row => String(row.card.remedies.sufficiency.absent) },
          { label: 'Fix for a caught problem, unassessed', value: row => String(row.card.remedies.sufficiency.unassessed) }]} />
      </Stack></Tabs.Panel>

      <Tabs.Panel value="pre-existing" ><Stack>
        <TabIntro lede="How often reviews raised known problems that were already in the code before the PR.">An approved pre-existing problem counts as raised once for each admitted review that says what goes wrong. Silence creates no miss. Each count is given separately for serious and for other-material pre-existing problems. These counts do not change recall or recommendations.</TabIntro>
        {preExistingLabels.map(label => <Stack key={label}>
          <Title order={4}>{bandLabels[label]} pre-existing problems</Title>
          <DataTable label={`${bandLabels[label]} pre-existing problems raised`} rows={rows} rowKey={key} tint={tint} minWidth={1150} foldShared={false} columns={[setup,
            { label: 'Approved catalog', value: row => String(row.card.preExisting.labels[label].catalog) },
            { label: 'Times raised', value: row => reading(row.card.preExisting.labels[label].raised, String) },
            { label: 'Distinct problems raised', value: row => reading(row.card.preExisting.labels[label].problems, String) },
            { label: 'Reviews that raised one', value: row => reading(row.card.preExisting.labels[label].reviews, String) },
            { label: 'Observed raised', value: row => String(row.card.preExisting.labels[label].observed.raised) },
            { label: 'Reviews graded / usable', value: row => `${row.card.preExisting.labels[label].assessed} / ${row.card.preExisting.labels[label].admitted}` },
            { label: 'Unresolved', value: row => String(row.card.preExisting.labels[label].unresolved) },
            { label: 'Pending candidates', value: row => String(row.card.preExisting.candidates.length) }]} />
          <PreExistingMatrix label={label} rows={byName} name={name} />
        </Stack>)}
        <Text size="xs" c="dimmed">The catalog contains discovered cases, not every pre-existing fault. Assessment coverage does not establish historical audit coverage.</Text>
      </Stack></Tabs.Panel>

      <Tabs.Panel value="controls" ><Stack>
        <TabIntro lede="How often reviews stayed quiet on PRs audited to have no problems.">Only an independently audited clean control gets a correct-silence percentage, over the reviews that were delivered. An empty reference list is not an audit, and a failed trial is missing output, not silence.</TabIntro>
        <DataTable label="Audited controls" rows={rows} rowKey={key} tint={tint} minWidth={1150} columns={[setup,
          { label: 'Audited controls', value: row => String(row.card.controls.audited) }, { label: 'Usable control reviews', value: row => String(row.card.controls.admitted) },
          { label: 'Without a refuted or unproven claim', value: row => share(row.card.controls.cleanFraction) },
          { label: 'With a refuted or unproven claim', value: row => String(row.card.controls.alarmed) }, { label: 'With an unresolved claim', value: row => String(row.card.controls.unresolved) },
          { label: 'Awaiting assessment', value: row => String(row.card.controls.unassessed) }, { label: 'Missing output', value: row => String(row.card.controls.missingOutput) },
          { label: 'Pending trials', value: row => String(row.card.controls.pending) }, { label: 'Unaudited or provisional controls', value: row => String(row.card.controls.unaudited.length) }]} />
        {[...coverage.controls.unaudited, ...coverage.controls.provisional].length > 0 && <div><Title order={4} mb={8}>Controls without a clean percentage</Title>
          <ul className="reason-list">{[...coverage.controls.unaudited, ...coverage.controls.provisional].map(id => <li key={id}>
            <button className="text-button" onClick={() => onInspect({ kind: 'task', id })}>{name(id)}</button>: {task(id)?.control}. {task(id)?.controlReason}</li>)}</ul></div>}
      </Stack></Tabs.Panel>

      <Tabs.Panel value="advice" ><Stack>
        <TabIntro lede="What an audited sample found about the benefit of review advice. It earns no points.">Advice benefit is a description of an audited sample. It earns no points, and a count of advisory claims does not establish benefit. Read each figure with its sample.</TabIntro>
        {samples.length ? <>{adviceTable}
          <ul className="reason-list">{samples.map(sample => <li key={JSON.stringify(sample)}>Population: {sample.population}. Selection: {sample.selection}. Limits: {sample.limits}.</li>)}</ul></>
          : <><div className="empty-state" role="status">No advice sample has been assessed for the selected setups, so no benefit is reported.</div>
            <Disclosure title="Admitted reviews per setup">{adviceTable}</Disclosure></>}
      </Stack></Tabs.Panel>

      <Tabs.Panel value="usage" ><Stack>
        <TabIntro ordered lede="What each scheduled trial cost in money, output tokens and time.">Cost and output tokens add every attempt, retries included, and divide by scheduled trials. Time covers completed trials only and includes their replaced attempts; it excludes gaps between attempts, provisioning and grading.</TabIntro>
        <DataTable label="Cost and time" rows={rows} rowKey={key} tint={tint} minWidth={1250} columns={[setup,
          { label: 'Cost per scheduled trial', value: row => reading(row.card.cost.perTrial, costText(row.configuration, rows.map(item => item.configuration))) },
          { label: 'Output tokens per scheduled trial', value: row => reading(row.card.tokens.perTrial, compact) },
          { label: 'Attempts with usage / attempts', value: row => `${row.card.cost.measuredAttempts} / ${row.card.cost.attempts}` },
          { label: 'Completed-trial time, median', value: row => reading(row.card.time.summary, summary => duration(summary.median)) },
          { label: 'Completed-trial time, middle 50%', value: row => reading(row.card.time.summary, summary => `${duration(summary.q1)} to ${duration(summary.q3)}`.replace(/ /g, '\u00a0')) },
          { label: 'Completed / scheduled trials', value: row => `${row.card.time.completed} / ${row.card.time.scheduled}` },
          { label: 'Failed', value: row => String(row.card.time.failed) }, { label: 'Incomplete', value: row => String(row.card.time.incomplete) },
          { label: 'Pending', value: row => String(row.card.time.pending) }, { label: 'Completed without a duration', value: row => String(row.card.time.missing) }]} />
        <Text size="xs" c="dimmed" className="footnote">{costNote(rows.map(row => row.configuration))} Output tokens include reasoning and subagents.</Text>
      </Stack></Tabs.Panel>

      <Tabs.Panel value="candidates" ><Stack>
        <TabIntro lede="Problems reported in reviews that still need a ruling.">A candidate is a reported problem that is not yet a reference. Once the owner approves it directly or ratifies it as part of a round, every selected review of that PR is graded again. Until then it earns no credit, impact and reliability recommendations on its PR are withheld, and an audited control on its PR is provisional.</TabIntro>
        <Title order={4}>New problems awaiting a ruling</Title>
        {novel.length > 0 && <Text size="sm" c="dimmed">Graders wrote these records for the benchmark owner, who makes the ruling. Where a record says “the user”, it means the owner.</Text>}
        {novel.length ? <Table.ScrollContainer minWidth={900}><Table aria-label="New problems awaiting a ruling" className="data-table prose-table">
          <Table.Thead><Table.Tr><Table.Th scope="col">PR</Table.Th><Table.Th scope="col">Age</Table.Th><Table.Th scope="col">Claim</Table.Th><Table.Th scope="col">What is not known</Table.Th><Table.Th scope="col">What the ruling decides</Table.Th></Table.Tr></Table.Thead>
          <Table.Tbody>{novel.map(candidate => <Table.Tr key={candidate.id}><Table.Th scope="row"><button className="text-button" onClick={() => onInspect({ kind: 'task', id: candidate.taskId })}>{name(candidate.taskId)}</button></Table.Th>
            <Table.Td>{candidate.ageDays} {candidate.ageDays === 1 ? 'day' : 'days'}<Text size="xs" c="dimmed" className="nowrap">since {candidate.recordedAt.slice(0, 10)}</Text></Table.Td>
            <Table.Td title={`Record ${candidate.id}`}>{candidate.claim}</Table.Td><Table.Td><Referenced text={candidate.limits} task={task(candidate.taskId)} /></Table.Td><Table.Td><Referenced text={candidate.relevance} task={task(candidate.taskId)} /></Table.Td></Table.Tr>)}</Table.Tbody>
        </Table></Table.ScrollContainer> : <div className="empty-state" role="status">No new problem awaits a ruling on the selected PRs.</div>}
        <Title order={4}>Known problems awaiting a ruling</Title>
        {awaiting.length ? <Table.ScrollContainer minWidth={700}><Table aria-label="Known problems awaiting a ruling" className="data-table">
          <Table.Thead><Table.Tr><Table.Th scope="col">PR</Table.Th><Table.Th scope="col">Problem</Table.Th><Table.Th scope="col">Why it is pending</Table.Th></Table.Tr></Table.Thead>
          <Table.Tbody>{awaiting.map(({ taskId, family }) => <Table.Tr key={`${taskId}/${family.id}`}><Table.Th scope="row"><button className="text-button" onClick={() => onInspect({ kind: 'task', id: taskId })}>{name(taskId)}</button></Table.Th>
            <Table.Td title={`Known problem ${family.id}`}>{family.title}</Table.Td><Table.Td>{family.eligibilityReason}</Table.Td></Table.Tr>)}</Table.Tbody>
        </Table></Table.ScrollContainer> : <div className="empty-state" role="status">Every known problem on the selected PRs has a ruling.</div>}
      </Stack></Tabs.Panel>

      <Tabs.Panel value="comparison"><Stack className="pair-details">
        {rows.length < 2 ? <Text>Include at least two setups in Filters to compare them.</Text> : <>
          {comparison && a && b ? <div className="pair-actions">
            <span>{pairProblems} {band === 'all' ? 'known' : scope} problem{pairProblems === 1 ? '' : 's'} in {comparison.taskIds.length} of {selection.taskIds.length} PRs</span>
            <button type="button" className="text-button" onClick={() => onCompare(key(b), key(a))}>
              <ArrowLeftRight size={14} aria-hidden="true" />Swap A/B
            </button>
          </div> : <div className="pair-notice" data-lost={lost.length > 0 || undefined}>
            {lost.length ? lost.map(message => <p key={message}>{message}</p>) : <p>Choose setup {a ? 'B' : 'A'} to see the detection gap.</p>}
          </div>}
          <VisuallyHidden role="status" aria-atomic="true">{a && b && gap ? `A, ${setupLabel(a.configuration)}. B, ${setupLabel(b.configuration)}. Detection gap, A minus B, ${gap.text}. ${gap.reason ?? ''}` : lost.join(' ')}</VisuallyHidden>
          <Table className="comparison-summary" aria-label="Setup comparison">
            <Table.Thead id="comparison-pickers" tabIndex={-1}><Table.Tr><Table.Th scope="col">Measure</Table.Th>
              <Table.Th scope="col"><SetupPicker side="A" current={a?.configuration} other={pair.b.id} options={choices}
                onSelect={id => onCompare(id, pair.b.id)} /></Table.Th>
              <Table.Th scope="col"><SetupPicker side="B" current={b?.configuration} other={pair.a.id} options={choices}
                onSelect={id => onCompare(pair.a.id, id)} /></Table.Th>
            </Table.Tr></Table.Thead>
            <Table.Tbody>
              <Table.Tr><Table.Th scope="row">{foundLabels[band]}<small>{estimatorLabels[estimator]}</small></Table.Th>
                {[a, b].map((side, index) => <Table.Td key={index}>{side ? <Value cell={share(side.card.detection[band][estimator])} /> : <NoValue />}</Table.Td>)}
              </Table.Tr>
              <Table.Tr><Table.Th scope="row">Cost per trial</Table.Th>
                {[a, b].map((side, index) => {
                  if (!side) return <Table.Td key={index}><NoValue /></Table.Td>
                  const cost = side.card.cost.perTrial
                  const price = costText(side.configuration, compared)
                  return <Table.Td key={index}>{cost.kind === 'atLeast'
                    ? <span className="bounded" title={cost.reason}><span className="minimum">{minimum('')}</span>{price(cost.value)}</span>
                    : <Value cell={reading(cost, price)} />}</Table.Td>
                })}
              </Table.Tr>
              <Table.Tr><Table.Th scope="row">Refuted or unproven<small>Share of reviews with such a claim</small></Table.Th>
                {[a, b].map((side, index) => <Table.Td key={index}>{side ? <Value cell={share(side.card.reliability.reviewsWithDoubt.refutedOrUnproven)} /> : <NoValue />}</Table.Td>)}
              </Table.Tr>
              <Table.Tr><Table.Th scope="row">Median time<small>Completed trials</small></Table.Th>
                {[a, b].map((side, index) => <Table.Td key={index}>{side ? <Value cell={reading(side.card.time.summary, value => duration(value.median))} /> : <NoValue />}</Table.Td>)}
              </Table.Tr>
              <Table.Tr><Table.Th scope="row">Usable reviews<small>The rest count as catching nothing</small></Table.Th>
                {[a, b].map((side, index) => <Table.Td key={index}>{side ? `${side.card.delivery.admitted} of ${side.card.delivery.scheduled}` : <NoValue />}</Table.Td>)}
              </Table.Tr>
            </Table.Tbody>
          </Table>
          <Text size="xs" c="dimmed" className="footnote">{[a, b].some(side => side?.card.cost.perTrial.kind === 'atLeast') && 'Min means actual cost may be higher. '}{costNote(compared)}</Text>
          {comparison && gap && a && b && <>
          <div className="comparison-gap">
            <strong>Detection gap</strong>
            <span>A minus B</span>
            <b><Value cell={gap} /></b>
          </div>
          {advice && <div className="compare-verdict"><Text size="sm" fw={700}>What the evidence supports</Text>{advice.impact.kind === 'none' && advice.reliability.kind === 'none' && advice.impact.reasons.join() === advice.reliability.reasons.join()
            ? recommendation('Serious problems and claim reliability', advice.impact)
            : <>{recommendation('Serious problems', advice.impact, seriousBasis)}{recommendation('Claim reliability', advice.reliability)}</>}
            <Text size="xs" c="dimmed" className="footnote">A preference is limited to its own dimension. Nothing here names a best setup overall.</Text></div>}
          <DeltaPlot comparison={comparison} name={name} colorA={tint(a)} colorB={tint(b)} onInspect={id => onInspect({ kind: 'task', id })} />
          {comparison.pending > 0 && <Text size="sm">Pending comparisons on {comparison.pending} PRs.</Text>}
          {comparison.aggregationSensitive.kind === 'available' && comparison.aggregationSensitive.value && <Text size="sm">The two averages order these setups differently.</Text>}
          <Disclosure title="How weighting and individual PRs affect the gap">
            {estimators.map(average => <Text size="sm" key={average}>{detectionLabel({ band, estimator: average })} · <Value cell={reading(comparison.full[average].delta, value => signed(value * 100))} /></Text>)}
            {omissionRange && <Text size="sm" c="dimmed">Leaving one PR out at a time gives a range of {signed(omissionRange.low * 100)} to {signed(omissionRange.high * 100)}. This measures sensitivity to these PRs, not a confidence interval.</Text>}
          </Disclosure>
          {[a, b].map(side => side.card.detection[band].zeroCredit.reason && <Text size="sm" key={side.configuration.id}>{side.configuration.short}: {side.card.detection[band].zeroCredit.reason}</Text>)}
          <div className="compare-block"><Text size="sm" fw={700}>Comparison conditions</Text>
            {differences.length ? <ul className="reason-list">{differences.map(difference => <li key={difference.name}>{difference.name}: {difference.values.map(row => `${row.value} (${row.configuration.short})`).join(' against ')}</li>)}</ul>
              : <Text size="sm">The recorded client, effort, permissions and billing basis match.</Text>}
            <Text size="xs" c="dimmed" className="footnote">A difference between two setups includes these conditions; it does not isolate the review method or the model.</Text></div>
          <Group justify="space-between"><Text size="xs" c="dimmed" className="footnote">Per-PR differences weight that PR's problems equally. A tie means the two values are equal up to rounding; it is not a significance test.</Text>
            <Switch size="xs" checked={showTables} onChange={event => setShowTables(event.currentTarget.checked)} label="Show per-PR tables" className="nowrap-switch" /></Group>
          {showTables && <><Table.ScrollContainer minWidth={800}><Table aria-label="Per-PR detection and repetition variation">
            <Table.Thead><Table.Tr><Table.Th>PR</Table.Th><Table.Th>References</Table.Th><Table.Th>A mean</Table.Th><Table.Th>B mean</Table.Th><Table.Th>A minus B</Table.Th><Table.Th>Individual repetitions</Table.Th></Table.Tr></Table.Thead>
            <Table.Tbody>{comparison.rows.map(row => {
              const sides = [a, b].flatMap(side => side.card.tasks.find(item => item.taskId === row.taskId) ?? [])
              return <Table.Tr key={row.taskId}>
                <Table.Td>{name(row.taskId)}</Table.Td><Table.Td>{sides[0]?.bands[band].problems ?? 'Unavailable'}</Table.Td>
                {sides.map((side, index) => <Table.Td key={index}><Value cell={share(side.bands[band].recall)} />{side.bands[band].zeroCredit.reason && <Text size="xs" c="dimmed">{side.bands[band].zeroCredit.reason}</Text>}<Text size="xs" c="dimmed">Observed {percent(scaled(side.bands[band].low))} to {percent(scaled(side.bands[band].high))}</Text></Table.Td>)}
                <Table.Td><Value cell={reading(row.delta, value => signed(value * 100))} /></Table.Td><Table.Td>{sides.map((side, index) => <Text size="xs" key={index}>{index === 0 ? 'A' : 'B'}: {side.trials.map((trial, position) => {
                  const value = side.bands[band].repetitions[position] ?? null
                  return `#${trial.replicate} ${value === null ? 'undetermined' : percent(value * 100)}${trial.state === 'unadmitted' ? ' failed' : trial.state === 'admitted' && !trial.complete ? ' incomplete' : ''}`
                }).join(', ')}</Text>)}</Table.Td>
              </Table.Tr>
            })}</Table.Tbody>
          </Table></Table.ScrollContainer>
          <Table.ScrollContainer minWidth={700}><Table aria-label="Leave-one-PR-out detection comparison">
            <Table.Thead><Table.Tr><Table.Th>Omitted PR</Table.Th><Table.Th>Remaining PRs</Table.Th><Table.Th>A detection</Table.Th><Table.Th>B detection</Table.Th><Table.Th>A minus B, per PR</Table.Th><Table.Th>A minus B, per problem</Table.Th></Table.Tr></Table.Thead>
            <Table.Tbody>{comparison.omissions.map(row => <Table.Tr key={row.taskId}><Table.Td>{name(row.taskId)}</Table.Td><Table.Td>{row.remaining}</Table.Td>
              <Table.Td><Value cell={share(row[estimator].a)} /></Table.Td><Table.Td><Value cell={share(row[estimator].b)} /></Table.Td>
              <Table.Td><Value cell={reading(row.equalPr.delta, value => signed(value * 100))} /></Table.Td><Table.Td><Value cell={reading(row.equalProblem.delta, value => signed(value * 100))} /></Table.Td></Table.Tr>)}</Table.Tbody>
          </Table></Table.ScrollContainer></>}
          {!comparison.rows.length && <Text>No shared PR has {scope} references under these filters.</Text>}
            <Text size="xs" c="dimmed" className="footnote">Each omission removes the entire PR and all its repetitions. Repetition indices are not matched experimental seeds.</Text>
          </>}
        </>}
      </Stack></Tabs.Panel>
    </Tabs>
  </Paper>
}


const NoValue = () => <span className="no-value"><span aria-hidden="true">–</span><VisuallyHidden>No setup chosen</VisuallyHidden></span>

function SetupPicker({ side, current, other, options, onSelect }: {
  side: 'A' | 'B'; current?: Configuration; other?: string; options: { configuration: Configuration; found: string; cost: string; bounded: boolean }[]; onSelect: (id: string) => void
}) {
  const grouping = useContext(SeriesGrouping)
  const [search, setSearch] = useState('')
  const picker = useCombobox({
    onDropdownOpen: () => {
      picker.focusSearchInput()
      picker.updateSelectedOptionIndex('active', { scrollIntoView: true })
    },
    onDropdownClose: () => {
      picker.resetSelectedOption()
      setSearch('')
    },
  })
  useEffect(() => { if (search) picker.selectFirstOption() }, [search])
  const terms = search.trim().toLowerCase().split(/\s+/)
  const matches = options.filter(({ configuration }) => {
    const name = `${setupLabel(configuration)} ${compactSetupLabel(configuration)}`.toLowerCase()
    return terms.every(term => name.includes(term))
  })
  const groupName = (configuration: Configuration) => setupParts(configuration)[grouping] || configuration.short
  const groups = [...new Set(matches.map(option => groupName(option.configuration)))]
    .map(name => ({ name, setups: matches.filter(option => groupName(option.configuration) === name) }))
  return <Combobox store={picker} width="min(340px, calc(100vw - 24px))" returnFocus onOptionSubmit={id => {
    onSelect(id)
    picker.closeDropdown()
  }}>
    <Combobox.Target targetType="button" aria-expanded={picker.dropdownOpened}>
      <button type="button" className="setup-picker" data-empty={!current || undefined} onClick={() => picker.toggleDropdown()}>
        <span className="picker-heading">{current && <Mark configuration={current} color={seriesColor(current, grouping)} size={9} hollow={side === 'B'} />}Setup {side}<ChevronDown size={14} aria-hidden="true" /></span>
        {current ? <SetupName configuration={current} mark={false} /> : <span className="setup-name">Choose a setup</span>}
      </button>
    </Combobox.Target>
    <Combobox.Dropdown className="setup-options">
      <section aria-label={`Choose setup ${side}`}>
        <Combobox.Search aria-label={`Search for setup ${side}`} placeholder="Search methods and models" spellCheck={false}
          value={search} onChange={event => { setSearch(event.currentTarget.value); picker.updateSelectedOptionIndex() }}
          onKeyDown={event => {
            if (event.key === 'Tab') {
              picker.closeDropdown()
              picker.targetRef.current?.focus()
            }
          }} />
        <p className="option-columns" aria-hidden="true"><span>Found</span><span>Cost</span></p>
        {matches.length ? <Combobox.Options aria-label={`Setup ${side}`}>
          {groups.map(({ name, setups }) => <Combobox.Group key={name} label={name}>
            {setups.map(({ configuration, found, cost, bounded }) => {
              const { method, model, effort } = setupParts(configuration)
              const taken = configuration.id === other
              return <Combobox.Option key={configuration.id} value={configuration.id} active={configuration.id === current?.id} disabled={taken}>
                <Mark configuration={configuration} color={seriesColor(configuration, grouping)} />
                <span className="option-name"><VisuallyHidden>{name} </VisuallyHidden>{[grouping === 'model' ? method : model, effort].filter(Boolean).join(' · ')}</span>
                {taken ? <small>Already {side === 'A' ? 'B' : 'A'}</small> : <span className="option-found">{found}<VisuallyHidden> found</VisuallyHidden></span>}
                {!taken && <span className="option-cost">{bounded && <small>{minimum('')}</small>}{cost}<VisuallyHidden> per trial</VisuallyHidden></span>}
              </Combobox.Option>
            })}
          </Combobox.Group>)}
        </Combobox.Options> : <Combobox.Empty role="status">No matching setup</Combobox.Empty>}
      </section>
    </Combobox.Dropdown>
  </Combobox>
}

function DeltaPlot({ comparison, name, colorA, colorB, onInspect }: {
  comparison: Pairwise; name: (id: string) => string; colorA: string; colorB: string; onInspect: (id: string) => void
}) {
  const rows = comparison.rows.flatMap(row => {
    const delta = points(row.delta)
    return delta === null ? [] : [{ id: row.taskId, delta }]
  }).sort((left, right) => right.delta - left.delta)
  if (!rows.length) return null
  const limit = Math.max(25, ...rows.map(row => Math.abs(row.delta)))
  return <div className="delta-plot">
    <div className="delta-head"><span>Pull request</span><span className="delta-sides">
      <span><b style={{ color: `color-mix(in srgb, ${colorA} 45%, var(--ink))` }}>A higher</b> {comparison.wins} PR{comparison.wins === 1 ? '' : 's'}</span>
      <span>Tied {comparison.ties}</span>
      <span><b style={{ color: `color-mix(in srgb, ${colorB} 45%, var(--ink))` }}>B higher</b> {comparison.losses} PR{comparison.losses === 1 ? '' : 's'}</span>
    </span><span>Gap</span></div>
    <ul aria-label="A minus B detection difference per PR">
      {rows.map(({ id, delta }) => {
        const offset = -delta / limit * 50
        const color = delta > 0 ? colorA : colorB
        return <li key={id}>
          <button type="button" className="text-button delta-row" onClick={() => onInspect(id)} aria-description="Inspect pull request evidence">
            <span className="delta-label">{name(id)}<ChevronRight size={14} aria-hidden="true" /></span>
            <span className="delta-track" aria-hidden="true">
              <span className="delta-bar" style={{ left: `${50 + Math.min(0, offset)}%`, width: `${Math.abs(offset)}%`, background: color }} />
              <span className={delta < 0 ? 'delta-dot hollow' : 'delta-dot'} style={{ left: `${50 + offset}%`, ...delta ? { background: color, color } : {} }} />
            </span>
            <span className="delta-value">{delta ? signed(delta) : 'Tie'}</span>
          </button>
        </li>
      })}
    </ul>
  </div>
}

function TabIntro({ lede, ordered, children }: { lede: string; ordered?: boolean; children?: ReactNode }) {
  return <div className="tab-intro"><Text className="tab-lede">{lede}{ordered && ' Rows start with the setup that found the most known problems.'}</Text>
    {children && <Disclosure title="How this is measured"><Text size="sm" className="disclosure-body">{children}</Text></Disclosure>}</div>
}

/** Buttons rather than links: the page's hash already names the open section. */
function SectionJumps({ sections }: { sections: [id: string, label: string][] }) {
  return <nav className="section-jumps" aria-label="In this tab"><span>In this tab</span>{sections.map(([id, label]) => <button key={id} type="button" className="text-button" onClick={() => {
    const heading = document.getElementById(id)
    heading?.scrollIntoView()
    heading?.focus({ preventScroll: true })
  }}>{label}</button>)}</nav>
}

function PreExistingMatrix({ label, rows, name }: { label: PreExistingLabel; rows: { configuration: Configuration; card: Scorecard }[]; name: (taskId: string) => string }) {
  const problems = rows[0]?.card.preExisting.labels[label].rows ?? []
  if (!problems.length) return null
  const groups = rows.reduce<{ method: string; span: number }[]>((all, row) => {
    const { method } = setupParts(row.configuration)
    const last = all.at(-1)
    return last?.method === method ? [...all.slice(0, -1), { method, span: last.span + 1 }] : [...all, { method, span: 1 }]
  }, [])
  return <>
    <Text size="sm">Each cell is how many assessed admitted reviews raised the problem, out of those assessed.</Text>
    <Table.ScrollContainer className="matrix-scroll" scrollAreaProps={{ viewportProps: { tabIndex: 0, role: 'region', 'aria-label': `${bandLabels[label]} pre-existing problems raised, scroll for more setups` } }} minWidth={320 + rows.length * 104}><Table aria-label={`${bandLabels[label]} pre-existing problems raised, by setup`} className="data-table pre-matrix">
      <Table.Thead>
        <Table.Tr><Table.Th scope="col" rowSpan={2} className="pre-sticky">Problem</Table.Th>
          {groups.map((group, index) => <Table.Th key={`${group.method}-${index}`} scope="colgroup" colSpan={group.span} className="pre-method">{group.method}</Table.Th>)}</Table.Tr>
        <Table.Tr>{rows.map(row => <Table.Th key={row.configuration.id} scope="col" data-numeric><VendorMark configuration={row.configuration} />{[setupParts(row.configuration).model, setupParts(row.configuration).effort].filter(Boolean).join(' · ')}</Table.Th>)}</Table.Tr>
      </Table.Thead>
      <Table.Tbody>{problems.map(problem => <Table.Tr key={`${problem.taskId}/${problem.problemId}`}>
        <Table.Th scope="row" className="pre-sticky"><Rich text={problem.title} /><Text size="xs" c="dimmed">{name(problem.taskId)}</Text></Table.Th>
        {rows.map(row => {
          const cell = row.card.preExisting.labels[label].rows.find(item => item.problemId === problem.problemId && item.taskId === problem.taskId)
          return <Table.Td key={row.configuration.id} data-numeric data-raised={cell && cell.raised > 0 ? true : undefined}>
            {cell ? <>{cell.raised}<span className="pre-of"> / {cell.assessed}</span>{cell.unresolved > 0 && <span className="pre-open">{cell.unresolved} open</span>}</> : '—'}</Table.Td>
        })}
      </Table.Tr>)}</Table.Tbody>
    </Table></Table.ScrollContainer>
  </>
}
