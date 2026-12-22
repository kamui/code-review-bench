import { useId, useRef, useState } from 'react'
import type { CSSProperties, DOMAttributes, FocusEvent, MouseEvent, ReactNode } from 'react'
import { useElementSize } from '@mantine/hooks'
import { ArrowUpLeft } from 'lucide-react'
import { groupPaths, logScale, overlaps, paretoFrontier, placeLabels, position, sideTip, sqrtScale, ticks, tipPlace } from '../lib/chart'
import type { Scale, TipPlace } from '../lib/chart'
import { compact, detectionLabel, foundLabels, duration, lowerFirst, money, percent, reasonCounts, share } from '../lib/metrics'
import type { Axis, DetectionView, Summary } from '../lib/metrics'
import type { Configuration } from '../lib/data'
import { skillReleaseLabel } from '../lib/data'
import { ChartGuide, costNote, costStarred, Disclosure, Glossed, GuideItem } from './Reading'
import { VendorMark } from './VendorMark'

export type ChartView = 'skills' | 'setups' | 'models' | 'tradeoff'
type Range = { low: number; high: number } | null
type Point = { summary: Summary; range: Range; metric: number | null; bounded: boolean; starred: boolean }

const seriesKeys: Record<string, string> = {
  'claude-builtin': 'claude', codex: 'codex', 'ce-code-review': 'ce', 'thermo-nuclear-review': 'thermo-nuclear',
  'review-code/v5b-30-x382': 'review-a', 'review-code/9aeab17': 'review-b', 'review-code/0d8dd70': 'review-c',
}

export function reviewColor(configuration: Pick<Configuration, 'method' | 'reviewEdition'>) {
  return `var(--series-${seriesKeys[`${configuration.method}/${configuration.reviewEdition}`] ?? seriesKeys[configuration.method] ?? 'other'})`
}

export function Mark({ configuration, size = 10 }: { configuration: Pick<Configuration, 'method' | 'reviewEdition'>; size?: number }) {
  return <span className="mark" aria-hidden="true"
    style={{ '--mark-color': reviewColor(configuration), '--mark-size': `${size}px` } as CSSProperties} />
}

export function SetupName({ configuration, mark = true }: { configuration: Configuration; mark?: boolean }) {
  const { method, model, effort } = setupParts(configuration)
  return <span className="setup-name">{mark && <Mark configuration={configuration} size={10} />}
    <span className="setup-name-text"><span className="setup-method">{method}</span>{model && <><span className="setup-sep"> / </span><span className="setup-model"><VendorMark configuration={configuration} />{model}
      {effort && <><span className="setup-sep setup-dot"> / </span>{effort}</>}</span></>}</span></span>
}

const frontierWords: Record<Axis, string> = { cost: 'Nothing cheaper finds more', time: 'Nothing faster finds more', tokens: 'Nothing with fewer tokens finds more', doubt: 'Nothing with less doubt finds more', refuted: 'Nothing with fewer refuted claims finds more' }
const lowValueHeads: Record<Axis, string> = { cost: 'Cost', doubt: 'Share', refuted: 'Refuted', tokens: 'Tokens', time: 'Time' }
const shortAxis: Record<Axis, string> = { cost: 'Cost per trial', doubt: 'Refuted or unproven', refuted: 'Refuted claims per review', tokens: 'Output tokens', time: 'Median time' }
export const axisLabels: Record<Axis, string> = {
  cost: 'Cost per trial', tokens: 'Output tokens per trial', refuted: 'Refuted claims per review on matched PRs', doubt: 'Reviews with a refuted or unproven claim', time: 'Median time',
}
const setups = (count: number) => `${count} ${count === 1 ? 'setup' : 'setups'}`

export const setupParts = (configuration: Configuration) => {
  const [named = configuration.short, model = '', effort = ''] = configuration.short.split(' / ')
  const edition = ` ${configuration.reviewEdition}`
  return { method: configuration.experimental && named.endsWith(edition) ? named.slice(0, -edition.length) : named, model, effort }
}

export const setupLabel = (configuration: Configuration) => Object.values(setupParts(configuration)).filter(Boolean).join(' · ')

const metricOf = (summary: Summary, axis: Axis) => axis === 'time' ? summary.time ? summary.time.median / 60 : null : summary[axis]
const boundedOn = (summary: Summary, axis: Axis) => (axis === 'cost' || axis === 'tokens') && summary.card[axis].perTrial.kind === 'atLeast'

const stripValue = (text: string) => text === 'Unavailable' ? 'strip-value missing' : text.startsWith('≥') ? 'strip-value lower-bound' : 'strip-value'

function formatMetric(axis: Axis, value: number | null, starred: boolean, bounded = false, digits = 1) {
  if (value === null) return 'Unavailable'
  const text = `${bounded ? '≥ ' : ''}${axis === 'cost' ? money(value) : axis === 'tokens' ? compact(value) : axis === 'time' ? duration(value * 60) : axis === 'doubt' ? percent(value, digits) : value.toFixed(2)}`
  return axis === 'cost' && starred ? `${text}*` : text
}

function tickLabel(axis: Axis, value: number) {
  if (axis === 'cost') return value >= 1 ? `$${value}` : value >= 0.01 ? `$${value.toFixed(2)}` : `$${value}`
  if (axis === 'tokens') return compact(value)
  if (axis === 'doubt') return `${value}%`
  if (axis === 'time') return value < 1 ? `${Math.round(value * 60)} s` : `${value} min`
  return String(value)
}

const scaleNames: Record<Scale['kind'], string> = { log: 'log scale', sqrt: 'square-root scale', linear: 'linear scale' }
const scaleFor = (axis: Axis, values: number[]): Scale => axis === 'refuted' || axis === 'doubt' ? sqrtScale(values) : logScale(values)
const fraction = (scale: Scale, value: number) => position(scale, value, 0, 100)
const scoreTicks = [0, 25, 50, 75, 100]

export function Chart({ summaries, detection, matching, axis, beside, view, onSelect, guide, height, linked, comparison, paired }: {
  summaries: Summary[]; detection: DetectionView; matching: { included: number; excluded: number }; axis: Axis; beside?: Axis; view: ChartView; onSelect: (id: string) => void
  paired?: boolean; comparison?: ReactNode; guide?: ReactNode; height?: number; linked?: { id: string | null; point: (id: string | null) => void; pin: (id: string) => void }
}) {
  const measure = detectionLabel(detection)
  const [hovered, setHovered] = useState<({ id: string } & TipPlace) | null>(null)
  const [pinnedMethod, setPinnedMethod] = useState<string | null>(null)
  const [previewMethod, setPreviewMethod] = useState<string | null>(null)
  const shown = summaries.map(summary => summary.configuration)
  const points: Point[] = summaries.filter(summary => summary.detection !== null).map(summary => ({
    summary, range: summary.range, metric: metricOf(summary, axis), bounded: boundedOn(summary, axis), starred: costStarred(summary.configuration, shown),
  }))
  const measured = points.flatMap(point => point.metric === null ? [] : [{ ...point, x: point.metric, y: point.summary.detection ?? 0 }])
  const exact = measured.filter(point => !point.bounded)
  const frontier = new Set(paretoFrontier(exact).map(point => point.summary.configuration.id))
  const undecided = new Set(measured.filter(point => point.bounded && paretoFrontier([...exact, point]).includes(point)).map(point => point.summary.configuration.id))
  const scale = scaleFor(axis, measured.map(point => point.x))
  const withheld = reasonCounts(summaries.map(summary => summary.reasons.detection))
  const hoveredPoint = points.find(point => point.summary.configuration.id === hovered?.id)
  const hover = (id: string, element: Element) => {
    const shell = element.closest('.plot-shell')?.getBoundingClientRect()
    const box = element.getBoundingClientRect()
    const frame = element.closest('.leaderboard-paper, .measure-card')?.getBoundingClientRect()
    if (shell) setHovered({ id, ...view === 'tradeoff' && shell.width >= 720 ? sideTip(shell, box, window.innerHeight, 175, element.closest('.tradeoff')?.getBoundingClientRect().top) : tipPlace(shell, box, 160, 320, window.innerHeight, frame?.top ?? shell.top) })
    linked?.point(id)
  }
  const unhover = () => { setHovered(null); linked?.point(null) }
  const interactions = { hover, unhover }
  const rowEvents = (id: string) => ({
    onMouseEnter: (event: MouseEvent<Element>) => hover(id, event.currentTarget),
    onFocus: (event: FocusEvent<Element>) => hover(id, event.currentTarget),
    onMouseLeave: unhover, onBlur: unhover,
  })
  const unplotted = points.filter(point => point.metric === null)
  const methodTops = new Map<string, (typeof measured)[number]>()
  for (const point of [...measured].sort((left, right) => right.y - left.y)) {
    const { method } = setupParts(point.summary.configuration)
    if (!methodTops.has(method)) methodTops.set(method, point)
  }
  const pinned = pinnedMethod && methodTops.has(pinnedMethod) ? pinnedMethod : null
  const methodLows = new Map<string, (typeof measured)[number]>()
  for (const point of [...measured].sort((left, right) => left.x - right.x || right.y - left.y)) {
    const { method } = setupParts(point.summary.configuration)
    if (!methodLows.has(method)) methodLows.set(method, point)
  }
  const lowsAreTops = [...methodTops].every(([method, top]) => methodLows.get(method)?.summary.configuration.id === top.summary.configuration.id)
  const topIds = new Set([...methodTops.values()].map(point => point.summary.configuration.id))
  const pair = beside ?? 'doubt', shownAxes = [axis, pair]
  const plotted = (on: Axis): Plotted[] => points.flatMap(point => {
    const metric = metricOf(point.summary, on)
    return metric === null ? [] : [{ ...point, metric, bounded: boundedOn(point.summary, on), x: metric, y: point.summary.detection ?? 0 }]
  })
  const panels = view === 'tradeoff' ? shownAxes.map(on => { const panel = plotted(on); return { on, points: panel, scale: scaleFor(on, panel.map(point => point.x)) } }) : []
  const bounded = (view === 'tradeoff' ? panels.flatMap(panel => panel.points) : measured).some(point => point.bounded)
  const methodEvents = (method: string, id: string) => {
    const enter = () => { if (!pinned) { setPreviewMethod(method); linked?.point(id) } }
    const leave = () => { setPreviewMethod(null); linked?.point(null) }
    return {
      'aria-pressed': pinned === method,
      onMouseEnter: enter, onMouseLeave: leave, onFocus: enter, onBlur: leave,
      onClick: () => { leave(); setPinnedMethod(pinned === method ? null : method) },
    }
  }
  const methodKeyFor = (axes: Axis[]) => {
    if (!methodTops.size) return null
    const bounds = panels.filter(panel => axes.includes(panel.on) && panel.points.some(point => point.bounded))
    return <aside className="method-key" aria-label="Most problems found by method">
      <div className="key-heading"><span>{paired ? 'Method' : 'Most found by method'}</span>{paired && <span>Model</span>}<span>Found</span>
        {axes.map(on => <span key={on} title={axisLabels[on]}>{paired ? shortAxis[on] : lowValueHeads[on]}</span>)}</div>
      {[...methodTops].map(([method, top]) => {
        const { configuration } = top.summary
        const { model, effort } = setupParts(configuration)
        const values = axes.map(on => {
          const metric = metricOf(top.summary, on)
          return { on, text: formatMetric(on, metric, top.starred, boundedOn(top.summary, on), 0),
            reason: metric === null ? top.summary.reasons[on] ?? undefined : undefined }
        })
        return <button type="button" key={method} {...methodEvents(method, configuration.id)}
          aria-label={`${setupLabel(configuration)}, ${percent(top.y, 0)} found, ${values.map(({ on, text }) => axisLabels[on] + ' ' + text).join(', ')}. Highlight method`}>
          <span className="key-method"><Mark configuration={configuration} size={10} />{method}{configuration.experimental && <span className="row-tag">Experiment</span>}</span>
          <span className="key-model"><VendorMark configuration={configuration} />{model}{effort && ` · ${effort}`}</span>
          <b><Score summary={top.summary} /></b>
          {values.map(({ on, text, reason }) => <span key={on} className="key-value" title={reason}>{text}</span>)}
        </button>
      })}
      {bounds.length > 0 && <p className="bound-note">≥ means actual {bounds.map(({ on }) => on === 'cost' ? 'cost' : 'token use').join(' or ')} may be higher.</p>}
    </aside>
  }
  const pinAndSelect = (id: string) => { linked?.pin(id); onSelect(id) }
  return <div className="plot-shell" onMouseLeave={() => setHovered(null)}>
    {!points.length ? <div className="plot-empty" role="status"><strong>{measure} is unavailable</strong>
      {summaries.length ? <ul className="reason-list">{withheld.map(row => <li key={row.reason}>{row.reason} ({setups(row.count)})</li>)}</ul>
        : <span>Select at least one review method and model.</span>}
      <span>No other impact band or average is substituted. Choose them above.</span></div>
      : view === 'setups' ? <SetupRows points={points} measure={measure} axis={axis} scale={scale} frontier={frontier} undecided={undecided} onSelect={onSelect} interactions={rowEvents} />
        : view === 'tradeoff' ? <div className="twin">{panels.map((panel, index) => <div className="scatter-panel" key={panel.on}>
          {index === 1 && comparison}
          <div className="chart-comparison">
            <Scatter points={panel.points} dimensions={`${lowerFirst(measure)} against ${lowerFirst(axisLabels[panel.on])}`}
              axis={panel.on} scale={panel.scale} spotlight={pinned ?? previewMethod} marked={hovered?.id ?? linked?.id ?? null} tops={topIds} onSelect={pinAndSelect} interactions={interactions} height={height} />
            {!paired && methodKeyFor([panel.on])}
          </div>
        </div>)}{paired && methodKeyFor(shownAxes)}</div>
        : view === 'skills' ? <MethodPanels points={measured} axis={axis} scale={scale} yTitle={foundLabels[detection.band]} onSelect={onSelect} interactions={interactions} />
          : <Models points={points} measure={measure} onSelect={onSelect} interactions={rowEvents} />}
    {hoveredPoint && hovered && <Tooltip point={hoveredPoint} measure={view === 'tradeoff' ? 'Found' : measure} axes={view === 'models' ? [] : view === 'tradeoff' ? shownAxes : [axis]} place={hovered} />}
    {view === 'tradeoff' && methodTops.size > 0 && <Disclosure title="Compare top and lowest-cost setups"><div className={lowsAreTops ? 'method-strip lows-are-tops' : 'method-strip'}>
      <p className="dots-key-item"><span className="dots-key" aria-hidden="true"><span /><span /><span /></span>Found by each model · large dot marks the top setup</p>
      <div className="strip-row strip-head"><span>Review method</span><span>Top setup (most found)</span>
        <span className="strip-found"><span className="strip-scale" aria-label="Found by each model">{[0, 50, 100].map(tick => <span key={tick}>{tick}%</span>)}</span>Found</span>{shownAxes.map(on => <span key={on}><Glossed text={shortAxis[on]} /></span>)}<span className="strip-low strip-low-head"><span className="strip-low-title">Lowest {lowerFirst(shortAxis[axis])} in the method</span>
        <span className="strip-low-model">Model</span><span className="strip-low-value">{lowValueHeads[axis]}</span><span className="strip-low-found">Found</span></span></div>
      <ul aria-label="Each review method's top setup, from the method that finds the most">{[...methodTops].map(([method, top]) => {
        const { configuration } = top.summary, { model, effort } = setupParts(configuration)
        const values = shownAxes.map(on => ({ on, text: formatMetric(on, metricOf(top.summary, on), top.starred, boundedOn(top.summary, on), 0) }))
        const low = methodLows.get(method), lowText = low ? formatMetric(axis, low.x, low.starred, low.bounded, 0) : null
        const lowModel = low ? setupParts(low.summary.configuration).model : null
        return <li key={method}><button type="button" className="strip-row" {...methodEvents(method, configuration.id)}
          aria-label={`${method}: top setup ${model}${effort ? ` ${effort}` : ''}, ${percent(top.y, 0)} found, ${values.map(value => `${axisLabels[value.on]} ${value.text}`).join(', ')}${low ? `, lowest ${lowerFirst(axisLabels[axis])} ${lowText} with ${lowModel}, ${percent(low.y, 0)} found` : ''}. Select to keep this method picked out`}>
          <span className="strip-method"><Mark configuration={configuration} size={11} />{method}{configuration.experimental && <span className="row-tag" title={`Edition ${configuration.reviewEdition}`}>Experiment</span>}</span>
          <span className="strip-model"><VendorMark configuration={configuration} />{model}{effort && <span className="measure-effort"> · {effort}</span>}</span>
          <span className="strip-value strip-found" data-label="Found"><span className="strip-dots" aria-hidden="true" style={{ '--mark-color': reviewColor(configuration) } as CSSProperties}>
            {[0, 50, 100].map(tick => <span key={tick} className="strip-tick" style={{ left: `${tick}%` }} />)}
            {measured.filter(point => setupParts(point.summary.configuration).method === method).map(point =>
              <span key={point.summary.configuration.id} className={point === top ? 'strip-dot top' : 'strip-dot'} title={`${setupParts(point.summary.configuration).model}: ${percent(point.y, 0)}`} style={{ left: `${point.y}%` }} />)}</span><Score summary={top.summary} /></span>{values.map(value => <span key={value.on} className={stripValue(value.text)} data-label={shortAxis[value.on]}>{value.text}</span>)}
          <span className="strip-low" data-label={axis === 'cost' ? 'Lowest cost' : `Lowest ${lowerFirst(shortAxis[axis])}`}>{low && low.summary.configuration.id === configuration.id ? !lowsAreTops && <span className="strip-low-same">Same as the top setup</span> : low && <><span className="strip-low-model">{lowModel}</span><span className="strip-low-value">{lowText}</span><span className="strip-low-found">{percent(low.y, 0)}<span className="found-word"> found</span></span></>}</span></button></li>
      })}</ul>{lowsAreTops && <p className="strip-note">Each top setup also has its method's lowest {lowerFirst(shortAxis[axis])}.</p>}</div></Disclosure>}
    {points.length > 0 && view !== 'models' && view !== 'tradeoff' && <ul className="chart-keys" aria-label="Chart key">
      {view === 'setups' && <li><span className="whisker-key" aria-hidden="true" />Range with any one PR left out</li>}
      {view === 'setups' && frontier.size > 0 && <li><span className="frontier-tag">{frontierWords[axis]}</span>No other setup finds more at a lower {lowerFirst(axisLabels[axis])}</li>}
      {view === 'setups' && undecided.size > 0 && <li><span className="frontier-tag unknown">{frontierWords[axis]}</span>Its {lowerFirst(axisLabels[axis])} is a lower bound that no other setup beats</li>}
      {view === 'skills' && <li><span className="context-key" aria-hidden="true" />Other selected setups</li>}
      {bounded && <li>≥ means actual {axis === 'cost' ? 'cost' : 'token use'} may be higher.</li>}
    </ul>}
    {points.length > 0 && <ChartGuide title={guide ? 'How to read these charts' : undefined}><div className="plot-caption">
      {view === 'setups' && <span><span className="whisker-key" aria-hidden="true" />Rows are ordered by {lowerFirst(measure)}. The whisker spans this average with any one whole PR left out: sensitivity to these PRs, not a confidence interval.</span>}
      {view === 'skills' && <span>Each panel shows one review method on every model it ran on, with detection against {lowerFirst(axisLabels[axis])} on shared axes. Gray dots are the other selected setups, for context.</span>}
      {view === 'tradeoff' && <GuideItem label="Table">Each method shows its setup with the highest detection. Select a method to isolate its models, then select it again to clear.</GuideItem>}
      {view === 'tradeoff' && <GuideItem label="Panels">Both charts use the same detection scale. Point at a setup to ring that model across methods. Use the arrow keys to move between setups. Select a point or press Enter to inspect its evidence.</GuideItem>}
      {view === 'tradeoff' && <GuideItem label="Lines">Lines connect models reviewed with the same method. They show no measurements between points. The claims chart draws them only when a method is highlighted.{summaries.some(summary => summary.configuration.experimental) && ' A dashed line joins a skill experiment.'}</GuideItem>}
      {(view === 'tradeoff' || axis === 'doubt') && <GuideItem label="Unproven">An unproven claim is not shown to be false.</GuideItem>}
      {view === 'models' && <span>Each row is one model; rows start with the model whose setup finds the most. Marks show {lowerFirst(measure)} for each review method that ran on it, listed from most found to least.</span>}
      {withheld.length > 0 && <span>Not plotted, {lowerFirst(measure)} unavailable: {withheld.map(row => `${row.reason} (${setups(row.count)})`).join(' ')}</span>}
      {view !== 'models' && bounded && <GuideItem label="Lower bounds">Where only part of the usage was recorded, the chart plots the minimum known value. The numbers show ≥.{view === 'setups' && ' These setups are left out of the frontier.'}</GuideItem>}
      {unplotted.length > 0 && <span>No {lowerFirst(axisLabels[axis])} for {unplotted.map(point => `${setupLabel(point.summary.configuration)} (${point.summary.reasons[axis]})`).join('; ')}.</span>}
      {(axis === 'refuted' || (view === 'tradeoff' && pair === 'refuted')) && <span>Refuted claims are compared on the {matching.included} of {matching.included + matching.excluded} selected PRs where every selected setup has admitted, assessed reviews, with PRs weighted equally. A setup that admitted only some trials of a matched PR is measured on the reviews it delivered; the tooltip gives its admitted trials.</span>}
      {axis === 'time' && <span>Completed trials only. Includes replacement attempts; excludes gaps between attempts, provisioning, and grading.</span>}
      {(axis === 'cost' || view === 'tradeoff') && costNote(shown) && <GuideItem label="Cost">{costNote(shown)}</GuideItem>}
      {points.some(point => point.summary.detectionNote) && <GuideItem label="Dotted underline">The value counts unresolved detection decisions as zero credit; point at it for the count.</GuideItem>}
      {guide}
    </div></ChartGuide>}
  </div>
}

const noted = (summary: Summary) => summary.detectionNote ? ` (${summary.detectionNote.replace(/\.$/, '')})` : ''
const Score = ({ summary }: { summary: Summary }) => <span className={summary.detectionNote ? 'annotated' : undefined}>{percent(summary.detection, 0)}</span>

type Interactions = { hover: (id: string, element: Element) => void; unhover: () => void }
type RowEvents = (id: string) => Pick<DOMAttributes<Element>, 'onMouseEnter' | 'onFocus' | 'onMouseLeave' | 'onBlur'>

function SetupRows({ points, measure, axis, scale, frontier, undecided, onSelect, interactions }: {
  points: Point[]; measure: string; axis: Axis; scale: Scale; frontier: Set<string>; undecided: Set<string>; onSelect: (id: string) => void; interactions: RowEvents
}) {
  const metricTicks = ticks(scale)
  return <div role="list" aria-label={`Setups ordered by ${lowerFirst(measure)}, with ${lowerFirst(axisLabels[axis])}`}>
    <div className="rank-head" aria-hidden="true">
      <span>Review setup</span>
      <span className="rank-axis"><span className="rank-axis-title">{measure}</span>
        <span className="rank-ticks score-ticks">{scoreTicks.map(tick => <span key={tick} style={{ left: `${tick}%` }}>{tick}%</span>)}</span></span>
      <span className="rank-axis"><span className="rank-axis-title">{axisLabels[axis]}{scale.kind !== 'linear' && <em>{scaleNames[scale.kind]}</em>}</span>
        <span className={metricTicks.length > 4 ? 'rank-ticks sparse' : 'rank-ticks'}>{metricTicks.map(tick => <span key={tick} style={{ left: `${fraction(scale, tick)}%` }}>{tickLabel(axis, tick)}</span>)}</span></span>
    </div>
    {points.map(({ summary, range, metric, bounded, starred }) => {
      const { configuration } = summary
      const { method, model, effort } = setupParts(configuration)
      const score = summary.detection ?? 0
      return <div role="listitem" key={configuration.id}>
        <button type="button" className="rank-row" onClick={() => onSelect(configuration.id)} {...interactions(configuration.id)}
          aria-label={`${configuration.short}: ${measure} ${percent(score)}${noted(summary)}${range ? `, ${percent(range.low)} to ${percent(range.high)} leaving one PR out` : ''}; ${axisLabels[axis]} ${formatMetric(axis, metric, starred, bounded)}${frontier.has(configuration.id) ? '; on the frontier of these two measures' : ''}. Inspect evidence`}>
          <span className="rank-name"><Mark configuration={configuration} />
            <span><strong>{method}</strong><span className="rank-model"><VendorMark configuration={configuration} />{model}{effort && ` · ${effort}`}
              {frontier.has(configuration.id) ? <span className="frontier-tag" title={`No other setup finds more at a lower ${lowerFirst(axisLabels[axis])}`}>{frontierWords[axis]}</span>
                : undecided.has(configuration.id) && <span className="frontier-tag unknown" title={`Its ${lowerFirst(axisLabels[axis])} is a lower bound that no other setup beats`}>{frontierWords[axis]}</span>}</span></span></span>
          <span className="rank-cell"><span className="rank-value"><Score summary={summary} /></span>
            <span className="rank-track">{scoreTicks.map(tick => <span key={tick} className="rank-grid" style={{ left: `${tick}%` }} />)}
              {range && <span className="rank-whisker" style={{ left: `${range.low}%`, width: `${range.high - range.low}%` }} />}
              <span className="rank-dot" style={{ left: `${score}%` }}><Mark configuration={configuration} size={9} /></span></span></span>
          <span className="rank-cell"><span className="rank-value">{formatMetric(axis, metric, starred, bounded)}</span>
            <span className="rank-track">{metricTicks.map(tick => <span key={tick} className="rank-grid" style={{ left: `${fraction(scale, tick)}%` }} />)}
              {metric === null ? <span className="rank-missing">unavailable</span>
                : <span className="rank-dot" style={{ left: `${fraction(scale, metric)}%` }}><Mark configuration={configuration} size={9} /></span>}</span></span>
        </button>
      </div>
    })}
  </div>
}

let measureContext: CanvasRenderingContext2D | null = null
function textWidth(text: string) {
  measureContext ??= document.createElement('canvas').getContext('2d')
  if (!measureContext) return text.length * 6.5
  measureContext.font = `560 13px 'Geist Variable', system-ui, sans-serif`
  return measureContext.measureText(text).width
}

const methodKey = (configuration: Configuration) => `${configuration.method}/${configuration.reviewEdition}`

const shortMethods: Record<string, string> = {
  'claude-builtin': 'Claude', codex: 'Codex', 'ce-code-review': 'CE', 'thermo-nuclear-review': 'Thermo', 'code-review-plugin': 'Plugin',
}

const labelOf = (points: Point[], style: 'model' | 'short' | 'full' = 'model') => {
  const models = new Map<string, number>()
  for (const point of points) {
    const { method, model } = setupParts(point.summary.configuration)
    models.set(`${method}/${model}`, (models.get(`${method}/${model}`) ?? 0) + 1)
  }
  return (configuration: Configuration) => {
    const { method, model, effort } = setupParts(configuration)
    const label = (models.get(`${method}/${model}`) ?? 0) > 1 ? `${model} · ${effort}` : model
    if (style === 'model') return label
    const name = style === 'short' ? shortMethods[configuration.method] ?? method : method
    return `${name} · ${label}`
  }
}

type Plotted = Point & { x: number; y: number }

function Scatter({ points, dimensions, axis, scale, spotlight, marked, tops, onSelect, interactions, height = 400 }: {
  dimensions: string; points: Plotted[]; axis: Axis; scale: Scale; spotlight: string | null; marked: string | null; tops: Set<string>; onSelect: (id: string) => void; interactions: Interactions; height?: number
}) {
  const { ref, width } = useElementSize()
  const corner = useId()
  const zeros = points.filter(point => point.x === 0).length
  const zeroBand = scale.kind === 'sqrt' && zeros > 2 ? Math.min(80, Math.max(60, width * .16)) : 0
  const margin = { top: 18, right: 22, bottom: zeroBand && width < 470 ? 66 : 50, left: 40 }
  const plot = { left: margin.left, right: Math.max(margin.left + 1, width - margin.right), top: margin.top, bottom: height - margin.bottom }
  const px = (value: number) => value === 0 && zeroBand ? plot.left + zeroBand / 2 : position(scale, value, plot.left + zeroBand, plot.right)
  const py = (value: number) => plot.bottom - value / 100 * (plot.bottom - plot.top)
  const restingText = labelOf(points, spotlight ? 'model' : width < 540 ? 'short' : 'full')
  const ordered = [...points].sort((left, right) => right.y - left.y)
  const zeroPositions = new Map<Plotted, number>()
  if (zeroBand) {
    const slots = Math.floor(zeroBand / 12)
    const candidates = Array.from({ length: slots }, (_, i) => plot.left + zeroBand * (i + 0.5) / slots)
    for (const point of ordered.filter(point => point.x === 0)) {
      const clearance = (x: number) => Math.min(12, ...[...zeroPositions].map(([other, at]) => Math.hypot(at - x, py(other.y) - py(point.y))))
      candidates.sort((a, b) => clearance(b) - clearance(a) || Math.abs(a - px(0)) - Math.abs(b - px(0)))
      zeroPositions.set(point, candidates[0]!)
    }
  }
  const sx = (point: Plotted) => zeroPositions.get(point) ?? px(point.x)
  const outside = (point: Point) => spotlight !== null && setupParts(point.summary.configuration).method !== spotlight
  const markedPoint = points.find(point => point.summary.configuration.id === marked)
  const active = spotlight ?? (markedPoint ? setupParts(markedPoint.summary.configuration).method : null)
  const model = !spotlight && markedPoint?.summary.configuration.models[0]
  const sameModel = (point: Point) => model && point.summary.configuration.models[0] === model
  const lines = groupPaths(points, point => methodKey(point.summary.configuration)).filter(group => group.points.length > 1 &&
    (scale.kind !== 'sqrt' || setupParts(group.points[0]!.summary.configuration).method === active))
  const along = (from: Plotted, to: Plotted) => {
    const steps = Math.ceil(Math.hypot(sx(to) - sx(from), py(to.y) - py(from.y)) / 6)
    return Array.from({ length: steps }, (_, index) => {
      const x = sx(from) + (sx(to) - sx(from)) * index / steps, y = py(from.y) + (py(to.y) - py(from.y)) * index / steps
      return { left: x - 2, top: y - 2, right: x + 2, bottom: y + 2 }
    })
  }
  const hint = axis === 'doubt' ? 'Lower share' : axis === 'refuted' ? 'Fewer refuted claims' : axis === 'time' ? 'More found faster' : 'More found for less'
  const marks = [
    ...ordered.map(point => ({ left: sx(point) - 10, top: py(point.y) - 10, right: sx(point) + 10, bottom: py(point.y) + 10 })),
    ...(width ? [{ left: plot.left, top: plot.top, right: plot.left + zeroBand + 30 + textWidth(hint), bottom: plot.top + 30 }] : []),
  ]
  const obstacles = [...marks, ...lines.flatMap(group => group.points.slice(1).flatMap((point, index) => along(group.points[index]!, point)))]
  const request = (point: Plotted) => ({ id: point.summary.configuration.id, x: sx(point), y: py(point.y), width: textWidth(restingText(point.summary.configuration)), height: 16 })
  const bounds = { left: plot.left + 2, right: plot.right, top: 2, bottom: plot.bottom - 2 }
  const shown = ordered.filter(point => spotlight ? !outside(point) : tops.has(point.summary.configuration.id))
  const clear = width ? placeLabels(shown.map(request), obstacles, bounds, width < 600 ? [12, 22, 32, 42] : [12, 24, 36, 48, 60]) : []
  const forced = width ? placeLabels(shown.filter(point => tops.has(point.summary.configuration.id) && !clear.some(label => label.id === point.summary.configuration.id)).map(request), marks, bounds, [12, 24, 36, 48, 60], clear) : []
  const placed = [...clear, ...forced]
  const markedRequest = markedPoint && request(markedPoint)
  const lifted = markedPoint && markedRequest && width && !spotlight && !placed.some(label => label.id === marked)
    ? placeLabels([markedRequest], marks, bounds, [12, 24])[0] ?? placeLabels([markedRequest], [], bounds, [12])[0] : undefined
  const labels = lifted ? [lifted, ...placed.filter(label => label.id !== marked && !overlaps(label.box, lifted.box))] : placed
  const xTicks = ticks(scale)
  return <div ref={ref} className="tradeoff">
    {width > 0 && <svg width={width} height={height} role="group" aria-label={`Plot of ${dimensions}. A line joins the setups of each review method.`}>
      <defs><linearGradient id={corner} x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stopColor="var(--brand-accent)" stopOpacity="0.09" /><stop offset="0.45" stopColor="var(--brand-accent)" stopOpacity="0" />
      </linearGradient></defs>
      <rect className="plot-corner" x={plot.left} y={plot.top} width={plot.right - plot.left} height={plot.bottom - plot.top} fill={`url(#${corner})`} />
      {zeroBand > 0 && <rect className="zero-band" x={plot.left} y={plot.top} width={zeroBand} height={plot.bottom - plot.top} rx={6} />}
      <Axes plot={plot} axis={axis} scale={scale} xTicks={xTicks} px={px} py={py} height={height} fullTitle={width > 480} />
      {zeroBand > 0 && <text x={px(0) + 6} y={plot.bottom + 33} className="tick-label zero-count" textAnchor="middle">{setups(zeros)} at {tickLabel(axis, 0)}</text>}
      {lines.map(group => <polyline key={group.key} points={group.points.map(point => `${sx(point)},${py(point.y)}`).join(' ')}
        className={[outside(group.points[0]!) ? 'method-line muted' : setupParts(group.points[0]!.summary.configuration).method === active ? 'method-line active' : 'method-line', group.points[0]!.summary.configuration.experimental ? 'experiment' : ''].join(' ').trim()} style={{ stroke: reviewColor(group.points[0]!.summary.configuration) }} />)}
      {labels.filter(label => label.leader).map(label => {
        const point = points.find(item => item.summary.configuration.id === label.id)
        return point && <line key={`leader-${label.id}`} x1={sx(point)} y1={py(point.y)} x2={label.anchor === 'middle' ? label.x : label.x + (label.anchor === 'start' ? -3 : 3)} y2={label.y} className="leader-line" style={{ stroke: reviewColor(point.summary.configuration) }} />
      })}
      {ordered.filter(point => point !== markedPoint && sameModel(point)).map(point => <circle key={point.summary.configuration.id} cx={sx(point)} cy={py(point.y)} r={8} className="mark-ring peer-ring" />)}
      {markedPoint && <circle cx={sx(markedPoint)} cy={py(markedPoint.y)} r={9} className="mark-ring" style={{ stroke: reviewColor(markedPoint.summary.configuration) }} />}
      <ChartPoints points={ordered} axis={axis} x={sx} y={py} muted={outside} onSelect={onSelect} interactions={interactions} />
      {labels.map(label => {
        const point = points.find(item => item.summary.configuration.id === label.id)
        return point && <text key={`label-${label.id}`} x={label.x} y={label.y} textAnchor={label.anchor} dominantBaseline="middle"
          className={label.id === marked ? 'point-label marked' : marked && !spotlight ? 'point-label dimmed' : 'point-label'} style={{ fill: `color-mix(in srgb, ${reviewColor(point.summary.configuration)} 45%, var(--ink))` }}>{restingText(point.summary.configuration)}</text>
      })}
    </svg>}
    <span className="better-hint" style={{ left: plot.left + zeroBand + 10, top: plot.top + 8 }}><ArrowUpLeft size={13} aria-hidden="true" />{hint}</span>
  </div>
}

function Axes({ plot, axis, scale, xTicks, px, py, height, compact = false, yTitle, fullTitle = true }: {
  plot: { left: number; right: number; top: number; bottom: number }; axis: Axis; scale: Scale; xTicks: number[]
  px: (value: number) => number; py: (value: number) => number; height: number; compact?: boolean; yTitle?: string; fullTitle?: boolean
}) {
  const yTicks = compact ? [0, 50, 100] : scoreTicks
  return <>
    {yTicks.map(tick => <g key={tick}><line x1={plot.left} x2={plot.right} y1={py(tick)} y2={py(tick)} className="grid-line" />
      <text x={plot.left - 8} y={py(tick)} className="tick-label" textAnchor="end" dominantBaseline="middle">{tick}%</text></g>)}
    {xTicks.map(tick => <g key={tick}><line x1={px(tick)} x2={px(tick)} y1={plot.top} y2={plot.bottom} className="grid-line" />
      <text x={px(tick)} y={plot.bottom + 17} className="tick-label" textAnchor="middle">{tickLabel(axis, tick)}</text></g>)}
    {yTitle && <text x={14} y={(plot.top + plot.bottom) / 2} className="axis-title" textAnchor="middle" transform={`rotate(-90 14 ${(plot.top + plot.bottom) / 2})`}>{yTitle}</text>}
    <text x={(plot.left + plot.right) / 2} y={height - 8} className="axis-title" textAnchor="middle">{fullTitle ? axisLabels[axis] : shortAxis[axis]}{scale.kind === 'linear' ? '' : ` (${scaleNames[scale.kind]})`}</text>
  </>
}

function ChartPoints({ points, axis, x, y, muted, onSelect, interactions }: {
  points: Plotted[]; axis: Axis; x: (point: Plotted) => number; y: (value: number) => number; muted?: (point: Plotted) => boolean
  onSelect: (id: string) => void; interactions: Interactions
}) {
  const [focused, setFocused] = useState<string | null>(null)
  const marks = points.map((point, index) => {
    const { id, short } = point.summary.configuration
    return { point, index, id, short, cx: x(point), cy: y(point.y) }
  })
  const tabStop = marks.find(mark => mark.id === focused) ?? marks[0]
  const hovered = useRef<string | null>(null)
  const nearest = (event: MouseEvent<SVGGElement>) => {
    const { left, top } = event.currentTarget.ownerSVGElement!.getBoundingClientRect()
    const distance = (mark: typeof marks[number]) => Math.hypot(event.clientX - left - mark.cx, event.clientY - top - mark.cy)
    return marks.reduce((best, mark) => distance(mark) < distance(best) ? mark : best)
  }
  return <g role="group" aria-label="Use arrow keys to move between setups and Enter to inspect evidence"
    onMouseMove={event => {
      const mark = nearest(event)
      if (hovered.current === mark.id) return
      hovered.current = mark.id
      interactions.hover(mark.id, event.currentTarget.querySelectorAll('.chart-point')[mark.index]!)
    }}
    onMouseLeave={() => { hovered.current = null; interactions.unhover() }}
    onClick={event => { if (event.detail) onSelect(nearest(event).id) }}>
    {marks.map(({ id, cx, cy }) => <circle key={id} aria-hidden="true" className="point-target" cx={cx} cy={cy} r={14} fill="transparent" />)}
    {marks.map(mark => {
      const { point, id, short, cx, cy } = mark
      return <g key={id} role="button" tabIndex={mark === tabStop ? 0 : -1} className={muted?.(point) ? 'chart-point muted' : 'chart-point'}
        aria-label={`${short}: ${percent(point.y)}${noted(point.summary)}, ${formatMetric(axis, point.x, point.starred, point.bounded)}. Inspect evidence`}
        onFocus={event => { setFocused(id); interactions.hover(id, event.currentTarget) }} onBlur={interactions.unhover}
        onClick={event => { if (!event.detail) onSelect(id) }}
        onKeyDown={event => {
          const { key, currentTarget } = event
          if (key === 'Enter' || key === ' ') { event.preventDefault(); onSelect(id); return }
          if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(key)) return
          event.preventDefault()
          const horizontal = key === 'ArrowLeft' || key === 'ArrowRight'
          const sorted = [...marks].sort((a, b) => horizontal ? a.cx - b.cx : a.cy - b.cy)
          const step = key === 'ArrowLeft' || key === 'ArrowUp' ? -1 : 1
          const next = sorted[(sorted.indexOf(mark) + step + marks.length) % marks.length]!
          currentTarget.parentElement?.querySelectorAll<SVGGElement>('.chart-point')[next.index]?.focus()
        }}>
        <circle cx={cx} cy={cy} r={4.5} className="point-mark" fill={reviewColor(point.summary.configuration)} />
      </g>
    })}
  </g>
}

function MethodPanels({ points, axis, scale, yTitle, onSelect, interactions }: {
  points: Plotted[]; axis: Axis; scale: Scale; yTitle: string; onSelect: (id: string) => void; interactions: Interactions
}) {
  const order = ['claude-builtin', 'codex']
  const rank = (key: string) => { const found = order.findIndex(method => key.startsWith(`${method}/`)); return found < 0 ? order.length : found }
  const groups = groupPaths(points, point => methodKey(point.summary.configuration)).sort((left, right) => rank(left.key) - rank(right.key) || left.key.localeCompare(right.key))
  const labelText = labelOf(points)
  return <div className="multiples" role="list" aria-label={`${yTitle} against ${lowerFirst(axisLabels[axis])}, one panel per review method`}>
    {groups.map(group => <MethodPanel key={group.key} members={group.points} context={points.filter(point => !group.points.includes(point))}
      axis={axis} scale={scale} yTitle={yTitle} labelText={labelText} onSelect={onSelect} interactions={interactions} />)}
  </div>
}

function MethodPanel({ members, context, axis, scale, yTitle, labelText, onSelect, interactions }: {
  members: Plotted[]; context: Plotted[]; axis: Axis; scale: Scale; yTitle: string; labelText: (configuration: Configuration) => string; onSelect: (id: string) => void; interactions: Interactions
}) {
  const { ref, width } = useElementSize()
  const height = 262, plot = { left: 60, right: Math.max(61, width - 16), top: 12, bottom: height - 46 }
  const px = (value: number) => position(scale, value, plot.left, plot.right)
  const py = (value: number) => plot.bottom - value / 100 * (plot.bottom - plot.top)
  const first = members[0]!.summary.configuration
  const labels = width ? placeLabels([...members].sort((left, right) => right.y - left.y).map(point => ({
    id: point.summary.configuration.id, x: px(point.x), y: py(point.y), width: textWidth(labelText(point.summary.configuration)), height: 16,
  })), [...members, ...context].map(point => ({ left: px(point.x) - 10, top: py(point.y) - 10, right: px(point.x) + 10, bottom: py(point.y) + 10 })),
  { left: plot.left + 2, right: plot.right, top: 2, bottom: plot.bottom - 2 }) : []
  return <div role="listitem" className="method-panel">
    <div className="panel-head"><span className="configuration-name"><Mark configuration={first} size={10} />{setupParts(first).method}</span>
      <span className="panel-meta">{members.length} {members.length === 1 ? 'model' : 'models'}</span></div>
    <div ref={ref} className="panel-plot">{width > 0 && <svg width={width} height={height} role="group" aria-label={`${setupParts(first).method}: ${members.map(point => `${labelText(point.summary.configuration)} ${percent(point.y)}`).join(', ')}`}>
      <Axes plot={plot} axis={axis} scale={scale} xTicks={ticks(scale)} px={px} py={py} height={height} compact yTitle={yTitle} />
      {context.map(point => <circle key={point.summary.configuration.id} cx={px(point.x)} cy={py(point.y)} r={2.5} className="context-dot" />)}
      {labels.filter(label => label.leader).map(label => {
        const point = members.find(item => item.summary.configuration.id === label.id)
        return point && <line key={`leader-${label.id}`} x1={px(point.x)} y1={py(point.y)} x2={label.anchor === 'middle' ? label.x : label.x + (label.anchor === 'start' ? -3 : 3)} y2={label.y} className="leader-line" />
      })}
      <ChartPoints points={members} axis={axis} x={point => px(point.x)} y={py} onSelect={onSelect} interactions={interactions} />
      {labels.map(label => {
        const point = members.find(item => item.summary.configuration.id === label.id)
        return point && <text key={`label-${label.id}`} x={label.x} y={label.y} textAnchor={label.anchor} dominantBaseline="middle" className="point-label">{labelText(point.summary.configuration)}</text>
      })}
    </svg>}</div>
  </div>
}

/** Neighbours closer than `near` points, chained, so each mark belongs to one group. */
const clusters = (members: Point[], near: number) => {
  const groups: Point[][] = []
  for (const point of [...members].sort((left, right) => (right.summary.detection ?? 0) - (left.summary.detection ?? 0))) {
    const last = groups.at(-1)
    if (last && (last.at(-1)!.summary.detection ?? 0) - (point.summary.detection ?? 0) < near) last.push(point)
    else groups.push([point])
  }
  return groups
}

function Models({ points, measure, onSelect, interactions }: { points: Point[]; measure: string; onSelect: (id: string) => void; interactions: RowEvents }) {
  const groups = new Map<string, Point[]>()
  for (const point of points) {
    const { model, effort } = setupParts(point.summary.configuration)
    const key = `${model}${effort ? ` · ${effort}` : ''}`
    groups.set(key, [...groups.get(key) ?? [], point])
  }
  const rows = Array.from(groups, ([model, members]) => ({ model, members: [...members].sort((a, b) => (b.summary.detection ?? 0) - (a.summary.detection ?? 0)) }))
    .sort((left, right) => (right.members[0]!.summary.detection ?? 0) - (left.members[0]!.summary.detection ?? 0) || left.model.localeCompare(right.model))
  const { ref, width } = useElementSize()
  const track = width > 700 ? width - 200 : width
  const near = track ? 15 / track * 100 : 1.5
  return <div ref={ref} className="models" role="list" aria-label={`${measure} by model and review method`}>
    <div className="model-head" aria-hidden="true"><span>Model</span>
      <span className="rank-ticks">{scoreTicks.map(tick => <span key={tick} style={{ left: `${tick}%` }}>{tick}%</span>)}</span></div>
    {rows.map(({ model, members }) => {
      const scores = members.map(point => point.summary.detection ?? 0)
      const low = Math.min(...scores), high = Math.max(...scores)
      return <div role="listitem" key={model} className="model-row">
        <span className="model-name"><VendorMark configuration={members[0]!.summary.configuration} />{model}</span>
        <span className="rank-track">{scoreTicks.map(tick => <span key={tick} className="rank-grid" style={{ left: `${tick}%` }} />)}
          {members.length > 1 && <span className="model-span" style={{ left: `${low}%`, width: `${high - low}%` }} />}
          {members.map(point => {
            const score = point.summary.detection ?? 0
            const cluster = clusters(members, near).find(group => group.includes(point))!
            const offset = (cluster.indexOf(point) - (cluster.length - 1) / 2) * 14
            return <span key={point.summary.configuration.id} className="rank-dot" style={{ left: `${score}%`, marginTop: offset }}>
              <Mark configuration={point.summary.configuration} size={9} /></span>
          })}</span>
        <span className="model-entries">{[...members].sort((left, right) => (right.summary.detection ?? -1) - (left.summary.detection ?? -1) || left.summary.configuration.short.localeCompare(right.summary.configuration.short)).map(point => {
          const { configuration } = point.summary
          return <button type="button" key={configuration.id} className="model-entry" onClick={() => onSelect(configuration.id)} {...interactions(configuration.id)}
            aria-label={`${configuration.short}: ${percent(point.summary.detection)}${noted(point.summary)}. Inspect evidence`}>
            <Mark configuration={configuration} size={10} /><span>{setupParts(configuration).method}</span>
            <strong><Score summary={point.summary} /></strong>
          </button>
        })}</span>
      </div>
    })}
  </div>
}

function Tooltip({ point, measure, axes, place }: { point: Point; measure: string; axes: Axis[]; place: TipPlace }) {
  const { summary, range } = point
  const row = (key: string, label: string, value: ReactNode, note?: ReactNode) =>
    <span key={key} className="tip-row"><span className="tip-label">{label}</span><b>{value}</b>{note && <span className="tip-note">{note}</span>}</span>
  const lines: ReactNode[] = [
    row('score', measure, percent(summary.detection), range && `${percent(range.low)} to ${percent(range.high)} leaving one PR out`),
    summary.detectionNote && <span key="zero-credit" className="tip-note">{summary.detectionNote}</span>,
    ...axes.map(axis => {
      const metric = metricOf(summary, axis), bounded = boundedOn(summary, axis)
      return row(axis, shortAxis[axis], formatMetric(axis, metric, point.starred, bounded), (metric === null || bounded) && summary.reasons[axis])
    }),
    axes.includes('time') && summary.time && <span key="time" className="tip-note">Mean {duration(summary.time.mean)} · middle 50% {duration(summary.time.q1)} to {duration(summary.time.q3)} · {summary.time.reviews} timed trials</span>,
    row('count', `Trials admitted, ${summary.tasks} PRs`, `${summary.admitted} of ${summary.trials}`, summary.completed < summary.trials && `${summary.completed} complete`),
    summary.configuration.builtin ? row('method', 'Method', 'Built-in reviewer') : row('skill', 'Skill', skillReleaseLabel([summary.configuration])),
  ]
  return <div className={place.side ? `chart-tip side-${place.side}` : place.below ? 'chart-tip below' : 'chart-tip'} role="presentation" style={{ left: place.left, top: place.top }}><strong><SetupName configuration={summary.configuration} mark={false} /></strong>{lines}</div>
}
