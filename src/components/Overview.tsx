import { useImperativeHandle, useState } from 'react'
import { VisuallyHidden } from '@mantine/core'
import { useMediaQuery } from '@mantine/hooks'
import type { CSSProperties, FocusEvent, MouseEvent, ReactNode, Ref } from 'react'
import { ArrowDown, ArrowRight, ArrowUp, ChevronDown, ChevronUp } from 'lucide-react'
import type { ScorecardTab } from '../lib/view'
import { linearScale, logScale, position, ticks, tipPlace } from '../lib/chart'
import type { Scale, TipPlace } from '../lib/chart'
import { bandLabels, duration, estimatorLabels, foundLabels, lowerFirst, measured, perReview, reading, share } from '../lib/metrics'
import type { Axis as ChartAxis, DetectionView, Reading, Summary } from '../lib/metrics'
import type { Configuration } from '../lib/data'
import { labelSegments, overviewFirstDirection, overviewOrder } from '../lib/scoring'
import type { LabelSegment, Measure, OverviewColumn, Scorecard } from '../lib/scoring'
import { Chart, EmptySelection, type Highlight, Mark, seriesColor, SetupName, setupParts } from './Chart'
import { segmentLabels, trueSegments } from './ClaimLabels'
import { VendorMark } from './VendorMark'
import { costScaleNote, costText, Glossed, GuideItem, KeyTerms, Notes, notesFor, PeerBadge, Value } from './Reading'

type Column = Exclude<OverviewColumn, 'setup'>
const columns: Column[] = ['detection', 'claims', 'doubt', 'cost', 'time']
const firstRows = { phone: 5, wide: 10 }

const money = (value: number) => value >= 1 ? `$${value}` : `$${value.toFixed(Math.max(2, -Math.floor(Math.log10(value))))}`
const timeMarks: [number, string][] = [[10, '10 s'], [30, '30 s'], [60, '1 min'], [300, '5 min'], [600, '10 min'], [1800, '30 min'], [3600, '1 h'], [7200, '2 h']]
function timeScale(values: number[]): { scale: Scale; marks: [number, string][] } {
  const low = Math.min(...values, 60), high = Math.max(...values, 300)
  const min = [...timeMarks].reverse().find(([seconds]) => seconds <= low)?.[0] ?? timeMarks[0]![0]
  const max = timeMarks.find(([seconds]) => seconds >= high)?.[0] ?? timeMarks.at(-1)![0]
  return { scale: { kind: 'log', min, max }, marks: timeMarks.filter(([seconds]) => seconds >= min && seconds <= max) }
}
const at = (scale: Scale, value: number) => position(scale, value, 0, 100)
const spaced = (axis: Axis, gap: number): Axis => axis.reduce<{ kept: Axis; last: number }>(({ kept, last }, tick) =>
  tick.label && tick.at - last >= gap ? { kept: [...kept, tick], last: tick.at } : { kept: [...kept, { at: tick.at }], last }, { kept: [], last: -Infinity }).kept

const problemBands: Partial<Record<LabelSegment, 'serious' | 'other-material' | 'unknown'>> = { 'problem:serious': 'serious', 'problem:other-material': 'other-material', 'problem:unknown': 'unknown' }
const problemSegments = trueSegments.filter(segment => segment in problemBands)
const sum = (rates: Record<LabelSegment, Measure>, segments: LabelSegment[]) => segments.reduce((total, segment) => total + (measured(rates[segment]) ?? 0), 0)

function segmentLines(card: Scorecard, segment: LabelSegment, value: number): TipLine[] {
  const lines = [{ label: segmentLabels[segment], value: `${value.toFixed(2)} per review` }]
  const band = problemBands[segment]
  if (!band) return lines
  const caught = card.problemsCaught[band], label = `${bandLabels[band]} known problems caught`
  return [...lines, caught.kind === 'available' ? { label, value: `${caught.value.caught} of ${caught.value.known}` } : { label, value: 'Unavailable', note: caught.reason }]
}

type TipLine = { label: string; value: string; note?: string }
type Tip = { configuration: Configuration; lines: TipLine[] } & TipPlace
type Key = { label: string; className: string }
type Axis = { at: number; label?: string }[]
type Panel = { title: string; about: string; order: string; keys?: Key[]; axis: Axis }

const KeyList = ({ items }: { items: Key[] }) => <span className="column-keys">{items.map(item =>
  <span key={item.label}><span className={`column-key ${item.className}`} aria-hidden="true" />{item.label}</span>)}</span>

type Basis = { problems: number; withProblems: number; known: number; prs: number; awaiting: number }
const weight = ({ band, estimator }: DetectionView, { problems, prs }: Basis) => !problems || !prs ? ''
  : estimator === 'equalProblem' ? `The ${problems} ${band === 'all' ? 'known' : lowerFirst(bandLabels[band])} problems weigh the same, so one problem caught in every review is ${(100 / problems).toFixed(1)} points.`
    : `The ${prs} PRs weigh the same, so each PR is ${(100 / prs).toFixed(0)} points, shared among its problems.`

const tables: Record<Column, ScorecardTab> = { detection: 'detection', claims: 'reliability', doubt: 'reliability', cost: 'usage', time: 'usage' }
const orderText: Record<Column, string> = { detection: 'Most first', claims: 'Most first', doubt: 'Fewest first', cost: 'Lowest first', time: 'Shortest first' }

export type OverviewHandle = { plotPair: (a: string, b: string) => void }

export function Overview({ ref, onCompare, publishedCount, onRestore, summaries, detection, axis, matching, basis, onSelect, onTable, grouping = 'model', paired, comparison }: {
  ref?: Ref<OverviewHandle>
  onCompare?: (first?: string, second?: string) => void
  publishedCount?: number; onRestore?: () => void; grouping?: 'model' | 'method'; paired?: boolean; comparison?: ReactNode
  summaries: Summary[]; detection: DetectionView; axis: ChartAxis; matching: { included: number; excluded: number }; basis: Basis; onSelect: (id: string) => void; onTable?: (tab: ScorecardTab) => void
}) {
  const [tipState, setTip] = useState<Tip | null>(null)
  const [picks, setPicks] = useState<string[]>([])
  const [highlight, setHighlight] = useState<Highlight | null>(null)
  const [focus, setFocus] = useState<string | null>(null)
  const [pinned, setPinned] = useState<string | null>(null)
  const [opened, setOpened] = useState<Column[]>([])
  const [plotRevision, setPlotRevision] = useState(0)
  useImperativeHandle(ref, () => ({
    plotPair(a, b) {
      setPicks([a, b])
      setHighlight(null)
      setPinned(null)
      setFocus(null)
      setPlotRevision(revision => revision + 1)
    },
  }), [])
  const phone = useMediaQuery('(max-width: 700px)')
  const wide = useMediaQuery('(min-width: 1001px)')
  const tall = useMediaQuery('(min-height: 840px)')
  const sideBySide = paired && wide
  const chartHeight = phone ? (tall ? 426 : 374) : sideBySide ? 380 : wide && tall ? 552 : 480
  const second = axis === 'cost' ? 'doubt' : axis
  const secondLabel = { doubt: 'Refuted or unproven', refuted: 'Refuted claims per review', time: 'Time', tokens: 'Output tokens' }[second]
  const reviewShare = second === 'doubt' && <p>Share of admitted reviews with at least one refuted or unproven claim.</p>
  const limit = phone ? firstRows.phone : firstRows.wide
  const active = focus ?? pinned
  const pin = (id: string) => setPinned(current => current === id ? null : id)
  const chosen = picks.flatMap(id => summaries.find(summary => summary.configuration.id === id && summary.detection !== null)?.configuration ?? [])
  if (chosen.length !== picks.length) setPicks(chosen.map(setup => setup.id))
  if (!summaries.length) return <EmptySelection onRestore={onRestore} />
  const shown = summaries.map(summary => summary.configuration)
  const ordered = (column: Column) => overviewOrder(summaries, summary => ({ name: summary.configuration.short, card: summary.card }),
    { column, direction: overviewFirstDirection[column] }, detection.band, detection.estimator)
  const claimScale = linearScale(summaries.map(summary => sum(summary.card.reliability.labelsPerAdmittedReview, trueSegments)))
  const scope = <span className="lead-scope">{basis.problems} {!phone && `${detection.band === 'all' ? 'known' : lowerFirst(bandLabels[detection.band])} `}problem{basis.problems !== 1 && 's'} in {basis.withProblems < basis.prs && `${basis.withProblems} of `}{basis.prs} shared PR{basis.prs !== 1 && 's'} · {detection.estimator === 'equalPr' && 'PRs '}weighted equally</span>
  const costs = summaries.flatMap(summary => summary.card.cost.perTrial.kind === 'unavailable' ? [] : [summary.card.cost.perTrial.value])
  const plottedCosts = summaries.filter(summary => summary.detection !== null && summary.cost !== null)
  const minimums = plottedCosts.filter(summary => summary.card.cost.perTrial.kind === 'atLeast').length
  const canHighlight = minimums > 0 && minimums < plottedCosts.length
  const highlightButton = (kind: Highlight, label: string) => <button type="button" className="text-button" aria-pressed={highlight === kind}
    onClick={() => setHighlight(highlight === kind ? null : kind)}>{highlight === kind ? 'Clear highlight' : label}</button>
  const frontierToggle = plottedCosts.length > 2 && <span className="cost-caveat lead-note">{highlightButton('frontier', 'Nothing cheaper finds more')}</span>
  const costNote = minimums > 0 && <span className="cost-caveat">
    {plottedCosts.length === 1 ? 'Actual cost' : `${minimums} of ${plottedCosts.length} costs`} may be higher.{' '}
    {canHighlight && highlightButton('minimums', 'Show minimums')}
  </span>
  const costScale = logScale(costs.length ? costs : [0.1, 1])
  const times = summaries.flatMap(summary => { const time = measured(summary.card.time.summary); return time ? [time.q1, time.q3] : [] })
  const time = timeScale(times)
  const shareAxis: Axis = [0, 25, 50, 75, 100].map(value => ({ at: value, label: `${value}%` }))
  const halfAxis: Axis = shareAxis.map(tick => tick.at % 50 ? { at: tick.at } : tick)
  const panels: Record<Column, Panel> = {
    detection: { title: foundLabels[detection.band], about: `Share of the band’s known problems that reviews caught, ${estimatorLabels[detection.estimator]}.`, order: orderText.detection, axis: phone ? halfAxis : shareAxis },
    claims: { title: 'Problem claims per review', about: 'True claims that name a problem. The bar continues with the review’s other true claims.', order: orderText.claims,
      keys: [{ label: 'Problem', className: 'key-solid' }, { label: 'Other true', className: 'key-rest' }], axis: ticks(claimScale).map(value => ({ at: at(claimScale, value), label: String(value) })) },
    doubt: { title: 'Refuted or unproven', about: 'Share of admitted reviews with at least one refuted or unproven claim. An unproven claim is not shown to be false.', order: orderText.doubt,
      keys: [{ label: 'Refuted or unproven', className: 'key-solid' }, { label: 'Only doubt unresolved', className: 'key-hatched' }], axis: halfAxis },
    cost: { title: 'Cost per trial', about: `Every attempt, retries included, per scheduled trial; ${costScaleNote(shown)}. Min marks the minimum known value.`, order: orderText.cost,
      axis: spaced(ticks(costScale).map(value => ({ at: at(costScale, value), ...Number.isInteger(Math.log10(value)) ? { label: money(value) } : {} })), 26) },
    time: { title: 'Median time', about: 'Completed trials only; the band spans the middle half of trials. Log scale.', order: orderText.time,
      axis: spaced(time.marks.map(([seconds, label]) => ({ at: at(time.scale, seconds), label })), 22) },
  }
  const readings = new Map(summaries.map(summary => {
    const { card, configuration } = summary
    const labels = labelSegments.map(segment => card.reliability.labelsPerAdmittedReview[segment]).find(rate => rate.kind === 'unavailable')
    const cells: Record<Column, Reading> & { unresolved: Reading } = {
      detection: share(card.detection[detection.band][detection.estimator], summary.detectionNote),
      claims: labels?.kind === 'unavailable' ? reading(labels, String) : perReview(card.reliability.problemClaimsPerReview),
      doubt: share(card.reliability.reviewsWithDoubt.refutedOrUnproven), unresolved: share(card.reliability.reviewsWithDoubt.onlyUnresolved),
      cost: reading(card.cost.perTrial, costText(configuration, shown)),
      time: reading(card.time.summary, value => duration(value.median)),
    }
    return [configuration.id, cells]
  }))
  const notes = notesFor(columns.flatMap(column => ordered(column).map(summary => readings.get(summary.configuration.id)![column])).filter(cell => cell.reason))
  const show = (configuration: Configuration, lines: TipLine[]) => (event: MouseEvent<Element> | FocusEvent<Element>) => {
    const shell = event.currentTarget.closest('.overview')?.getBoundingClientRect(), box = event.currentTarget.getBoundingClientRect()
    if (shell) setTip({ configuration, lines, ...tipPlace(shell, box, 160, Infinity) })
  }

  function marks(column: Column, summary: Summary): { draw: ReactNode; more: TipLine[]; description?: string } {
    const { card } = summary
    const cells = readings.get(summary.configuration.id)!
    switch (column) {
      case 'detection': return { draw: summary.detection !== null && <span className="measure-bar" style={{ width: `${summary.detection}%` }} />, more: [] }
      case 'claims': {
        if (cells.claims.reason) return { draw: null, more: [] }
        const rates = card.reliability.labelsPerAdmittedReview, problems = sum(rates, problemSegments), others = sum(rates, trueSegments) - problems
        const more = trueSegments.flatMap(segment => { const value = measured(rates[segment]) ?? 0; return value > 0 ? segmentLines(card, segment, value) : [] })
        return { more, description: more.length ? `. By label: ${more.map(line => `${line.label} ${line.value}`).join(', ')}` : undefined,
          draw: <><span className="measure-bar" style={{ width: `${at(claimScale, problems)}%` }} />
            {others > 0 && <span className="measure-bar measure-rest" style={{ left: `${at(claimScale, problems)}%`, width: `${at(claimScale, others)}%` }} />}</> }
      }
      case 'doubt': {
        const doubt = measured(card.reliability.reviewsWithDoubt.refutedOrUnproven), unresolved = measured(card.reliability.reviewsWithDoubt.onlyUnresolved)
        return { more: unresolved ? [{ label: 'Only doubt unresolved', value: cells.unresolved.text }] : [], description: unresolved ? `, and ${cells.unresolved.text} whose only doubt is unresolved` : undefined,
          draw: doubt !== null && <><span className="measure-bar" style={{ width: `${doubt * 100}%` }} />
            {unresolved !== null && unresolved > 0 && <span className="measure-bar measure-unresolved" style={{ left: `${doubt * 100}%`, width: `${unresolved * 100}%` }} />}</> }
      }
      case 'cost': {
        const cost = card.cost.perTrial
        return { more: [], draw: cost.kind !== 'unavailable' && <Stem left={at(costScale, cost.value)} /> }
      }
      case 'time': {
        const spread = measured(card.time.summary)
        return { more: spread ? [{ label: 'Middle half', value: `${duration(spread.q1)} to ${duration(spread.q3)}` }] : [],
          draw: spread && <><span className="measure-spread" style={{ left: `${at(time.scale, spread.q1)}%`, width: `${at(time.scale, spread.q3) - at(time.scale, spread.q1)}%` }} />
            <Stem left={at(time.scale, spread.median)} /></> }
      }
    }
  }

  return <div className="overview" data-focusing={active ? '' : undefined} onMouseLeave={() => { setTip(null); setFocus(null) }}>
    <div className="measure-grid">
      <section className="measure-card lead-card" data-paired={sideBySide || undefined} data-lead {...sideBySide ? { 'aria-label': `Cost and ${lowerFirst(secondLabel)} against ${lowerFirst(foundLabels[detection.band])}` } : { 'aria-labelledby': 'measure-lead' }}>
        <header className="measure-head">
          <div className="lead-title">
            <h3 id="measure-lead" tabIndex={-1}>{!sideBySide && 'Cost vs '}{foundLabels[detection.band]}</h3>
            <p className="lead-about">{scope}{!sideBySide && costNote && <span className="lead-note">{costNote}</span>}{!sideBySide && frontierToggle}</p>
          </div>
          {sideBySide && <>
            <div className="panel-title"><h4>Cost per trial</h4>{costNote && <p>{costNote}</p>}{frontierToggle && <p>{frontierToggle}</p>}</div>
            <div className="panel-title"><div className="panel-measure"><h4>{secondLabel}</h4>{comparison}</div>{reviewShare}</div>
          </>}
        </header>
        <Chart key={`${grouping}-${plotRevision}`} onCompare={onCompare} onShowAll={onTable && (() => onTable('table'))} chosen={chosen} onPick={setPicks} highlight={highlight === 'minimums' && !canHighlight ? null : highlight} publishedCount={publishedCount} grouping={grouping} sharedKey={wide === false || sideBySide} summaries={summaries} detection={detection} matching={matching} axis="cost" beside={second} paired={sideBySide} view="tradeoff"
          comparison={!sideBySide && <header className="comparison-head"><div><h3 id="measure-comparison" tabIndex={-1}>{secondLabel} vs {foundLabels[detection.band]}</h3>{reviewShare}</div>{comparison}</header>} height={chartHeight} onSelect={onSelect} linked={{ id: active, point: setFocus, pin }}
          guide={<><GuideItem label="Terms"><KeyTerms terms={['Review setup', 'Known problem', 'Impact band', 'Problems or PRs weighted equally', 'Refuted or unproven', 'Admitted review']} /></GuideItem>
            <GuideItem label="Comparison">{basis.known} known problems across the shared PRs.{basis.awaiting > 0 && ` ${basis.awaiting} pending candidate${basis.awaiting === 1 ? '' : 's'}.`}</GuideItem>
            {weight(detection, basis) && <GuideItem label="Weight">{weight(detection, basis)}</GuideItem>}
            <GuideItem label="Charts below">Each ranks the setups by one measure, on its own scale; a setup without a value comes last. No single number ranks the setups. Select a setup to open its evidence.</GuideItem></>} />
      </section>
    </div>
    <details className="glance">
      <summary><span><h3>At a glance</h3><span className="glance-about">Five charts, each sorting the setups by one measure: problems found, problem claims, refuted or unproven, cost and time.</span></span>
        <span className="glance-toggle"><span className="glance-show">Show charts</span><span className="glance-hide">Hide charts</span><ChevronDown size={15} aria-hidden="true" /></span></summary>
      <div className="measure-grid">
      {columns.map(column => {
        const panel = panels[column], id = `measure-${column}`
        const clear = column === 'doubt' ? summaries.filter(summary => summary.doubt === 0) : []
        const folded = clear.length > 2 && clear.length < summaries.length && !opened.includes(column) ? new Set(clear) : null
        return <section key={column} className="measure-card" data-lead={column === 'detection' || undefined} aria-labelledby={id}>
          <header className="measure-head">
            <div><h3 id={id}>{panel.title}</h3><p><Glossed text={panel.about} /></p></div>
            <span className="measure-aside"><span className="measure-order">{overviewFirstDirection[column] === 'ascending' ? <ArrowUp size={13} aria-hidden="true" /> : <ArrowDown size={13} aria-hidden="true" />}{panel.order}</span>
              {onTable && <button type="button" className="text-button measure-link" onClick={() => onTable(tables[column])}>Full numbers<ArrowRight size={13} aria-hidden="true" /></button>}</span>
          </header>
          {panel.keys && <KeyList items={panel.keys} />}
          {folded && <p className="folded-rows">{folded.size} setups are at 0.0%. These are the others:</p>}
          <div role="table" aria-label={`${panel.title}, ${panel.order.toLowerCase()}`} className="measure-rows">
            <div role="row" className="measure-axis">
              <VisuallyHidden role="columnheader">Setup</VisuallyHidden><VisuallyHidden role="columnheader">{panel.title}</VisuallyHidden>
              <span className="measure-ticks" aria-hidden="true">{panel.axis.map(tick => tick.label && <span key={tick.at} data-edge={tick.at <= 0 ? 'start' : tick.at >= 100 ? 'end' : undefined} style={{ left: `${tick.at}%` }}>{tick.label}</span>)}</span>
            </div>
            {ordered(column).filter(summary => !folded?.has(summary) || summary.configuration.id === pinned).filter((summary, index) => opened.includes(column) || index < limit || summary.configuration.id === pinned).map(summary => {
              const { configuration } = summary
              const cell = readings.get(configuration.id)![column]
              const { draw, more, description } = marks(column, summary)
              const lines = [{ label: panel.title, value: cell.text, note: cell.reason ?? cell.annotation }, ...more]
              return <div role="row" key={configuration.id} className="measure-row" data-focus={active === configuration.id || undefined}
                style={{ '--mark-color': seriesColor(configuration, grouping) } as CSSProperties} onMouseEnter={() => setFocus(configuration.id)} onClick={() => { pin(configuration.id); onSelect(configuration.id) }}>
                <div role="rowheader" className="measure-name"><SetupButton grouping={grouping} configuration={configuration} badges={column === 'detection'} onSelect={id => { pin(id); onSelect(id) }} onFocus={() => setFocus(configuration.id)} /></div>
                <div role="cell" className={cell.text === 'Unavailable' ? 'measure-value missing' : 'measure-value'}><Value cell={cell} notes={notes} />{description && <VisuallyHidden>{description}</VisuallyHidden>}</div>
                <span className="measure-track" aria-hidden="true" onMouseEnter={show(configuration, lines)} onMouseLeave={() => setTip(null)}>
                  {panel.axis.map(tick => <span key={tick.at} className="rank-grid" style={{ left: `${tick.at}%` }} />)}{draw}</span>
              </div>
            })}
          </div>
          {summaries.length > limit && <button type="button" className="text-button show-rows" aria-expanded={opened.includes(column)}
            onClick={() => setOpened(current => current.includes(column) ? current.filter(item => item !== column) : [...current, column])}>
            {opened.includes(column) ? <><ChevronUp size={14} aria-hidden="true" />Show fewer</> : <><ChevronDown size={14} aria-hidden="true" />Show all {summaries.length} setups</>}</button>}
        </section>
      })}
      </div>
      <Notes notes={notes} />
    </details>
    {tipState && <div className={tipState.below ? 'chart-tip below' : 'chart-tip'} role="presentation" style={{ left: tipState.left, top: tipState.top }}>
      <strong><SetupName configuration={tipState.configuration} mark={false} /></strong>
      {tipState.lines.map(line => <span key={line.label} className="tip-row"><span className="tip-label">{line.label}</span><b>{line.value}</b>{line.note && <span className="tip-note">{line.note}</span>}</span>)}</div>}
  </div>
}

function SetupButton({ grouping, configuration, badges, onSelect, onFocus }: { grouping: 'model' | 'method'; configuration: Configuration; badges: boolean; onSelect: (id: string) => void; onFocus: () => void }) {
  const { method, model, effort } = setupParts(configuration)
  return <button type="button" className="text-button measure-setup" onFocus={onFocus} onClick={event => { event.stopPropagation(); onSelect(configuration.id) }}
    aria-description="Inspect evidence">
    <Mark configuration={configuration} color={seriesColor(configuration, grouping)} size={10} /><strong>{method}</strong>
    <span className="measure-model"><VendorMark configuration={configuration} />{model}{effort && <span className="measure-effort">&nbsp;· {effort}</span>}</span>
    {badges && <PeerBadge configuration={configuration} />}{configuration.experimental && <span className="row-tag">Experiment</span>}
  </button>
}

function Stem({ left }: { left: number }) {
  return <><span className="measure-stem" style={{ width: `${left}%` }} /><span className="measure-dot" style={{ left: `${left}%` }} /></>
}
