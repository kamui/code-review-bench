import { createContext, Fragment, useContext, useId, useLayoutEffect, useRef, useState } from 'react'
import type { CSSProperties, DOMAttributes, FocusEvent, MouseEvent, ReactNode } from 'react'
import { Button, Menu, Modal, Popover } from '@mantine/core'
import { useElementSize } from '@mantine/hooks'
import { ArrowDown, ArrowLeftRight, ArrowUp, ArrowUpDown, ArrowUpLeft, ChevronDown, ChevronRight, Info, Search, X } from 'lucide-react'
import { groupPaths, joinedLabel, nearbyMarks, spacedTicks, logScale, overlaps, paretoFrontier, placeLabels, position, plotTip, sqrtScale, ticks, tipPlace } from '../lib/chart'
import type { Scale } from '../lib/chart'
import { compact, detectionLabel, duration, isMinimum, lowerFirst, minimum, money, percent, reasonCounts, share } from '../lib/metrics'
import type { Axis, DetectionView, Summary } from '../lib/metrics'
import { overviewFirstDirection, overviewOrder, type OverviewSort } from '../lib/scoring'
import type { Configuration } from '../lib/data'
import { skillReleaseLabel } from '../lib/data'
import { ChartGuide, costNote, costStarred, Disclosure, Glossed, GuideItem } from './Reading'
import { VendorMark } from './VendorMark'

type ChartView = 'setups' | 'tradeoff'
type Grouping = 'model' | 'method'
export type Highlight = 'minimums' | 'frontier'
export const SeriesGrouping = createContext<Grouping>('model')

const modelPalette = ['claude-fable-5-2', 'claude-opus-5-5', 'gemini-4-neon', 'gpt-6.3-astra', 'gpt-6.1-sol',
  'gpt-6-astra', 'gpt-6.1-terra', 'claude-sonnet-5-5', 'claude-fable-5-1', 'gpt-6-luna', 'claude-haiku-5-5']

const seriesId = (configuration: Configuration, grouping: Grouping) => grouping === 'model'
  ? configuration.models.join('/') || configuration.id : `${configuration.method}/${configuration.reviewEdition}`

export function seriesColor(configuration: Configuration, grouping: Grouping) {
  if (grouping === 'method') return reviewColor(configuration)
  const model = seriesId(configuration, grouping)
  const slot = modelPalette.indexOf(model)
  if (slot >= 0) return `var(--model-${slot})`
  const fallback = [...model].reduce((value, char) => (value * 31 + char.charCodeAt(0)) % modelPalette.length, 0)
  return `var(--model-${fallback})`
}
type Range = { low: number; high: number } | null
type Point = { summary: Summary; range: Range; metric: number | null; bounded: boolean; starred: boolean }

const seriesKeys: Record<string, string> = {
  'claude-builtin': 'claude', codex: 'codex', 'ce-code-review': 'ce', 'thermo-nuclear-review': 'thermo-nuclear',
  'review-code': 'review-code',
}

function reviewColor(configuration: Pick<Configuration, 'method' | 'reviewEdition'>) {
  return `var(--series-${seriesKeys[`${configuration.method}/${configuration.reviewEdition}`] ?? seriesKeys[configuration.method] ?? 'other'})`
}

export function Mark({ configuration, size = 10, color = reviewColor(configuration), hollow }: { hollow?: boolean; color?: string; configuration: Pick<Configuration, 'method' | 'reviewEdition'>; size?: number }) {
  return <span className="mark" data-hollow={hollow || undefined} aria-hidden="true"
    style={{ '--mark-color': color, '--mark-size': `${size}px` } as CSSProperties} />
}

export function SetupName({ configuration, mark = true }: { configuration: Configuration; mark?: boolean }) {
  const grouping = useContext(SeriesGrouping)
  const { method, model, effort } = setupParts(configuration)
  return <span className="setup-name">{mark && <Mark configuration={configuration} color={seriesColor(configuration, grouping)} />}
    <span className="setup-name-text"><span className="setup-method">{method}</span>{model && <><span className="setup-sep"> / </span><span className="setup-model"><VendorMark configuration={configuration} />{model}
      {effort && <><span className="setup-sep setup-dot"> / </span>{effort}</>}</span></>}</span></span>
}

const frontierWords: Record<Axis, string> = { cost: 'Nothing cheaper finds more', time: 'Nothing faster finds more', tokens: 'Nothing with fewer tokens finds more', doubt: 'Nothing with less doubt finds more', refuted: 'Nothing with fewer refuted claims finds more' }
const lowValueHeads: Record<Axis, string> = { cost: 'Cost', doubt: 'Share', refuted: 'Refuted/review', tokens: 'Tokens', time: 'Time' }
const shortAxis: Record<Axis, string> = { cost: 'Cost per trial', doubt: 'Refuted or unproven', refuted: 'Refuted claims per review', tokens: 'Output tokens', time: 'Median time' }
export const axisLabels: Record<Axis, string> = {
  cost: 'Cost per trial', tokens: 'Output tokens per trial', refuted: 'Refuted claims per review on matched PRs', doubt: 'Reviews with a refuted or unproven claim', time: 'Median time',
}
const setups = (count: number) => `${count} ${count === 1 ? 'setup' : 'setups'}`

export const setupParts = (configuration: Configuration) => {
  const [named = configuration.short, model = '', effort = ''] = configuration.short.split(' / ')
  const edition = ` ${configuration.reviewEdition}`
  const method = configuration.experimental && named.endsWith(edition) ? named.slice(0, -edition.length) : named
  return { method, model, effort }
}

export const setupLabel = (configuration: Configuration) => Object.values(setupParts(configuration)).filter(Boolean).join(' · ')

const metricOf = (summary: Summary, axis: Axis) => axis === 'time' ? summary.time ? summary.time.median / 60 : null : summary[axis]
const boundedOn = (summary: Summary, axis: Axis) => (axis === 'cost' || axis === 'tokens') && summary.card[axis].perTrial.kind === 'atLeast'

const stripValue = (text: string) => text === 'Unavailable' ? 'strip-value missing' : isMinimum(text) ? 'strip-value lower-bound' : 'strip-value'

function formatMetric(axis: Axis, value: number | null, starred: boolean, bounded = false) {
  if (value === null) return 'Unavailable'
  const plain = axis === 'cost' ? money(value) : axis === 'tokens' ? compact(value) : axis === 'time' ? duration(value * 60) : axis === 'doubt' ? percent(value) : value.toFixed(2)
  const text = bounded ? minimum(plain) : plain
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

export function EmptySelection({ onRestore }: { onRestore?: () => void }) {
  return <div className="plot-empty" role="status">
    <span>Select at least one review method and model.</span>
    {onRestore && <Button variant="default" size="sm" onClick={onRestore}>Restore all setups and models</Button>}
  </div>
}

export function Chart({ chosen = [], onPick, onCompare, onShowAll, highlight = null, publishedCount, onRestore, summaries, detection, matching, axis, beside, view, onSelect, guide, height, linked, comparison, paired, grouping = 'model', sharedKey = paired }: {
  chosen?: Configuration[]; onPick?: (ids: string[]) => void
  onShowAll?: () => void
  onCompare?: (first?: string, second?: string) => void
  highlight?: Highlight | null; publishedCount?: number; grouping?: Grouping; sharedKey?: boolean; onRestore?: () => void
  summaries: Summary[]; detection: DetectionView; matching: { included: number; excluded: number }; axis: Axis; beside?: Axis; view: ChartView; onSelect: (id: string) => void
  paired?: boolean; comparison?: ReactNode; guide?: ReactNode; height?: number; linked?: { id: string | null; point: (id: string | null) => void; pin: (id: string) => void }
}) {
  const measure = detectionLabel(detection)
  const keyRef = useRef<HTMLElement>(null)
  const menuRef = useRef<HTMLButtonElement>(null)
  const [keySort, setKeySort] = useState<OverviewSort>({ column: 'detection', direction: 'descending' })
  const [inlineKey, setInlineKey] = useState<'selected' | null>(null)
  const byModel = grouping === 'model'
  const other = byModel ? 'method' : 'model'
  const groupOf = (point: Point) => seriesId(point.summary.configuration, grouping)
  const [hovered, setHovered] = useState<{ id: string; element: Element } | null>(null)
  const [pinnedGroup, setPinnedGroup] = useState<string | null>(null)
  const [previewGroup, setPreviewGroup] = useState<string | null>(null)
  const shown = summaries.map(summary => summary.configuration)
  const points: Point[] = summaries.filter(summary => summary.detection !== null).map(summary => ({
    summary, range: summary.range, metric: metricOf(summary, axis), bounded: boundedOn(summary, axis), starred: costStarred(summary.configuration, shown),
  }))
  const measured = points.flatMap(point => point.metric === null ? [] : [{ ...point, x: point.metric, y: point.summary.detection ?? 0 }])
  const exact = measured.filter(point => !point.bounded)
  // A setup known only by its minimum could cost less than an exact one and find more, so it leaves that setup's place open.
  const rivals = new Map(paretoFrontier(exact).map(point => [point.summary.configuration.id, measured.filter(other => other.bounded
    && other.x <= point.x && other.y >= point.y && (other.x < point.x || other.y > point.y))]))
  const frontier = new Set([...rivals].filter(([, others]) => !others.length).map(([id]) => id))
  const undecided = new Set([...[...rivals].filter(([, others]) => others.length).map(([id]) => id),
    ...measured.filter(point => point.bounded && paretoFrontier([...exact, point]).includes(point)).map(point => point.summary.configuration.id)])
  const scale = scaleFor(axis, measured.map(point => point.x))
  const withheld = reasonCounts(summaries.map(summary => summary.reasons.detection))
  const hoveredPoint = points.find(point => point.summary.configuration.id === hovered?.id)
  const hover = (id: string, element: Element) => {
    setHovered({ id, element })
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
  const tops = new Map<string, (typeof measured)[number]>()
  // Setups that find the same share are listed by the one that costs least.
  const costOf = (point: Point) => metricOf(point.summary, 'cost') ?? Infinity
  for (const point of [...measured].sort((left, right) => right.y - left.y || costOf(left) - costOf(right) || 0)) {
    const group = groupOf(point)
    if (!tops.has(group)) tops.set(group, point)
  }
  const alternatives = new Map<string, Point[]>()
  for (const point of points) {
    const group = groupOf(point)
    if (point.summary !== tops.get(group)?.summary) alternatives.set(group, [...alternatives.get(group) ?? [], point])
  }
  const pinned = pinnedGroup && tops.has(pinnedGroup) ? pinnedGroup : null
  const pinnedSetup = pinned ? tops.get(pinned)?.summary.configuration : undefined
  const groupName = (setup: Configuration) => setupParts(setup)[grouping] || setup.short
  const pinnedName = pinnedSetup && groupName(pinnedSetup)
  const lows = new Map<string, (typeof measured)[number]>()
  for (const point of [...measured].sort((left, right) => left.x - right.x || right.y - left.y)) {
    const group = groupOf(point)
    if (!lows.has(group)) lows.set(group, point)
  }
  const minimumOnly = [...lows.values()].some(point => point.bounded)
  const lowest = minimumOnly ? 'Lowest recorded cost' : 'Lowest cost'
  const lowsAreTops = [...tops].every(([group, top]) => lows.get(group)?.summary.configuration.id === top.summary.configuration.id)
  const groupCount = byModel ? tops.size : new Set(measured.map(point => point.summary.configuration.method)).size
  const total = publishedCount && publishedCount > groupCount && (!byModel || shown.every(setup => setup.models.length === 1))
    ? publishedCount : null
  const topIds = new Set([...tops.values()].map(point => point.summary.configuration.id))
  const emphasized = measured.filter(({ bounded, summary: { configuration: { id } } }) => highlight === 'minimums' ? bounded : highlight === 'frontier' && (frontier.has(id) || undecided.has(id)))
    .sort((left, right) => left.x - right.x)
  const costLabels = emphasized.length ? new Set(emphasized.map(point => point.summary.configuration.id)) : topIds
  const pair = beside ?? 'doubt', shownAxes = [axis, pair]
  const plotted = (on: Axis): Plotted[] => points.flatMap(point => {
    const metric = metricOf(point.summary, on)
    return metric === null ? [] : [{ ...point, metric, bounded: boundedOn(point.summary, on), x: metric, y: point.summary.detection ?? 0 }]
  })
  const panels = view === 'tradeoff' ? shownAxes.map(on => { const panel = plotted(on); return { on, points: panel, scale: scaleFor(on, panel.map(point => point.x)) } }) : []
  const bounded = (view === 'tradeoff' ? panels.flatMap(panel => panel.points) : measured).some(point => point.bounded)
  const groupEvents = (group: string, id: string) => {
    const enter = () => { if (!pinned) { setPreviewGroup(group); linked?.point(id) } }
    const leave = () => { setPreviewGroup(null); linked?.point(null) }
    return {
      'aria-pressed': pinned === group,
      onMouseEnter: enter, onMouseLeave: leave, onFocus: enter, onBlur: leave,
      onClick: () => {
        leave()
        setInlineKey(null)
        setPinnedGroup(pinned === group ? null : group)
      },
    }
  }
  const pinAndSelect = (id: string) => { linked?.pin(id); onSelect(id) }
  const phoneKey = sharedKey && !paired
  const selectedOnly = phoneKey && inlineKey === 'selected' && !!pinned && !highlight
  const belowCost = phoneKey && !highlight
  const lineKey = measured.length > tops.size && <span className="line-key" role="img" aria-label={`Lines connect ${other}s tested with the same ${grouping}`}>
    <svg width="26" height="10" aria-hidden="true">
      <line x1="4" y1="5" x2="22" y2="5" stroke="currentColor" strokeWidth="1.5" opacity=".6" />
      <circle cx="4" cy="5" r="3.5" fill="currentColor" /><circle cx="22" cy="5" r="3.5" fill="currentColor" />
    </svg>
    {!phoneKey && (byModel || pinned ? <>Same {grouping}</> : 'Highlight a method to connect it')}
  </span>
  const letters = new Map(chosen.map((setup, index) => [setup.id, index ? 'B' : 'A']))
  const canCompare = onCompare && summaries.length > 1
  const nextPick = ['Pick A', 'Pick B', 'Swap B'][chosen.length]!
  // With A and B both set, the next pick takes B's place and A stays.
  const addPick = (id: string) => onPick?.([...chosen.slice(0, 1).map(setup => setup.id), id])
  const removePick = (id: string) => onPick?.(chosen.filter(setup => setup.id !== id).map(setup => setup.id))
  const compareLabel = ['Compare setups', 'Find setup B', 'Compare A/B'][chosen.length]
  const CompareIcon = chosen.length === 1 ? Search : ArrowLeftRight
  const compare = canCompare && <button type="button" className="text-button chart-compare" aria-label={phoneKey && chosen.length === 1 ? 'Find B in all setups' : compareLabel}
    onClick={() => {
      if (chosen.length) {
        onCompare(chosen[0]!.id, chosen[1]?.id)
        onPick?.([])
      } else onCompare(pinnedSetup?.id, pinned ? alternatives.get(pinned)?.[0]?.summary.configuration.id : undefined)
    }}>
    <CompareIcon size={14} aria-hidden="true" />{phoneKey ? ['Compare', 'Find B', 'Compare A/B'][chosen.length] : compareLabel}
  </button>
  const menuLabel = pinned ? `Pick B from another ${grouping}` : `Find ${grouping}`
  const groupMenu = phoneKey && <Menu position="top-start" width="min(358px, 100vw - 24px)" portalProps={{ target: '.main-content' }} withInitialFocusPlaceholder={false} returnFocus={false} middlewares={{ flip: true, shift: true, size: { padding: 12, apply: ({ availableHeight, elements }) => {
    elements.floating.style.maxHeight = `${Math.min(availableHeight, 500)}px`
  } } }} onClose={() => menuRef.current?.focus({ preventScroll: true })}>
    <Menu.Target><button ref={menuRef} type="button" className="find-group" aria-label={menuLabel}>
      {!pinned && lineKey}{menuLabel}<ChevronDown size={14} aria-hidden="true" />
    </button></Menu.Target>
    <Menu.Dropdown className="group-list" aria-description={`Highest detection per ${grouping} and cost per trial. Min means actual cost may be higher.`}>
      <Menu.Label aria-hidden="true">Most found per {grouping} · cost per trial</Menu.Label>
      {[...tops].filter(([group]) => group !== pinned).map(([group, top]) => {
        const { configuration } = top.summary
        const parts = setupParts(configuration)
        const detail = [parts[other], parts.effort].filter(Boolean).join(' · ')
        const price = formatMetric('cost', top.x, top.starred)
        return <Menu.Item key={group} aria-description={deliveryNote(top.summary)}
          leftSection={<Mark configuration={configuration} color={seriesColor(configuration, grouping)} />}
          onClick={() => {
            setPinnedGroup(group)
            setInlineKey('selected')
            requestAnimationFrame(() => {
              document.getElementById('measure-lead')?.scrollIntoView({ block: 'start' })
              keyRef.current?.focus({ preventScroll: true })
              keyRef.current?.querySelector('.key-entry')?.scrollIntoView({ block: 'nearest' })
            })
          }}>
          <span className="group-option"><span>{groupName(configuration)}</span><b>{percent(top.y)}</b>
            <span>{top.bounded && <small>{minimum('')}</small>}{price}</span>
            <span className="group-detail">{detail}<Undelivered summary={top.summary} /></span>
          </span>
        </Menu.Item>
      })}
    </Menu.Dropdown>
  </Menu>
  const choices = <div className="compare-choices" aria-live="polite">
    {chosen.map(setup => <button key={setup.id} type="button" className="filter-chip" onClick={() => removePick(setup.id)}
      aria-label={`Remove ${letters.get(setup.id)} ${compactSetupLabel(setup)} from comparison`}>
      <b>{letters.get(setup.id)}</b> {compactSetupLabel(setup)}<X size={13} aria-hidden="true" />
    </button>)}
    {chosen.length === 1 && (phoneKey && pinned && tops.size > 1 ? groupMenu
      : <span>{!canCompare ? 'Include another setup to compare.' : tops.size > 1 ? 'Pick B from any group.' : 'Pick a second setup for B.'}</span>)}
  </div>
  const keyFor = (axes: Axis[]) => {
    if (!tops.size) return null
    const bounds = panels.filter(panel => axes.includes(panel.on) && panel.points.some(point => point.bounded && (!selectedOnly || groupOf(point) === pinned)))
    const boundNote = bounds.length > 0 && <p className="bound-note">Min means actual {bounds.map(({ on }) => on === 'cost' ? 'cost' : 'token use').join(' or ')} may be higher.</p>
    const valuesFor = (point: Point) => axes.map(on => {
      const metric = metricOf(point.summary, on)
      const reason = metric === null ? point.summary.reasons[on] ?? undefined : undefined
      return { on, reason, bounded: metric !== null && boundedOn(point.summary, on), text: formatMetric(on, metric, point.starred) }
    })
    const valuesLabel = (point: Point) => valuesFor(point).map(({ on, text, reason, bounded }) => `${axisLabels[on]} ${bounded ? 'at least ' : ''}${text}${reason ? ' ' + reason : ''}`).join(', ')
    const cells = (point: Point) => <>
      <b><Score summary={point.summary} /></b>
      {valuesFor(point).map(({ on, text, reason, bounded }) => <span key={on} className="key-value" title={reason}>{bounded && <span className="minimum">{minimum('')}</span>}{text}</span>)}
    </>
    const groupLabel = <>{groupCount}{total && ` of ${total}`} {grouping}{(total ?? groupCount) !== 1 && 's'}{tops.size > groupCount ? ` · ${tops.size} editions` : ' plotted'}</>
    const rowGuide = <>Values are for each {grouping}’s highest-detection setup.{onShowAll && measured.length > tops.size && <> <button type="button" className="text-button key-all" onClick={onShowAll}>All {summaries.length} setups</button></>}</>
    const affected = 'This is the share of admitted reviews with at least one refuted or unproven claim. Unproven does not mean false.'
    const costKey = axes.includes('cost')
    const costDetails = costKey && !sharedKey
    const sortable = costKey && !selectedOnly && tops.size > 1
    const rows = sortable ? overviewOrder([...tops], ([, point]) => ({
      card: point.summary.card, name: groupName(point.summary.configuration),
    }), keySort, detection.band, detection.estimator) : [...tops]
    const setupsOf = (group: string, top: Point) => {
      const setups = [top, ...(alternatives.get(group) ?? [])]
      return sortable ? overviewOrder(setups, point => ({ card: point.summary.card, name: point.summary.configuration.short }), keySort, detection.band, detection.estimator) : setups
    }
    const sortHeading = (column: 'cost' | 'detection' | 'doubt', label: string) => {
      if (!sortable) return label
      const active = keySort.column === column
      const ascending = active ? keySort.direction === 'descending' : overviewFirstDirection[column] === 'ascending'
      const direction = ascending ? 'ascending' : 'descending'
      const Icon = active ? (ascending ? ArrowDown : ArrowUp) : ArrowUpDown
      return <button type="button" className="key-sort" aria-pressed={active}
        aria-label={`${label}, sort ${direction}`} aria-description={active ? `Sorted ${keySort.direction}` : undefined}
        onClick={() => setKeySort({ column, direction })}>{label}<Icon size={13} aria-hidden="true" /></button>
    }
    const jump = pinned && !sharedKey && !!comparison
    return <aside ref={sharedKey ? keyRef : undefined} tabIndex={sharedKey ? -1 : undefined} className="method-key" data-group={grouping} data-shared={sharedKey || undefined}
      data-cost-details={costDetails || undefined} data-selection={selectedOnly || undefined} aria-label={selectedOnly ? `Setups for ${pinnedName}` : `Most problems found by ${grouping}, ${axes.map(on => shortAxis[on]).join(' and ')}`}>
      {!selectedOnly && <div className="key-intro">
        {phoneKey ? <>
          <a href="#measure-lead" aria-label="Back to cost chart">Cost chart<ArrowUp size={14} aria-hidden="true" /></a>
          <details className="key-help">
            <summary>How to read values<Info size={14} aria-hidden="true" /></summary>
            One dot per setup. Select a {grouping} to see its setups.
            {pair === 'doubt' && <> {affected}</>}
            {boundNote}
          </details>
        </> : <div>
          <div className="key-links">
            {axes.length === 1 && (axes[0] === 'doubt' || axes[0] === 'refuted')
              ? <strong>Highlight a {grouping} to connect its setups</strong> : lineKey}
            {jump && <a className="chart-jump" href={costKey ? '#measure-comparison' : '#measure-lead'} aria-label={costKey ? `Second chart, ${lowerFirst(shortAxis[pair])}` : undefined}>
              {costKey ? <>Second chart<ArrowDown size={14} aria-hidden="true" /></> : <>Cost chart<ArrowUp size={14} aria-hidden="true" /></>}
            </a>}
            {costKey && !chosen.length && compare}
          </div>
          <span>One dot per setup. {rowGuide}</span>
        </div>}
      </div>}
      {phoneKey && !selectedOnly && <p className="key-scope">{rowGuide}</p>}
      {costKey && !phoneKey && chosen.length > 0 && <div className="compare-bar">{choices}{compare}</div>}
      {paired && boundNote}
      <div className="key-heading"><span>{groupLabel}</span>{sharedKey && <span className="key-secondary">{byModel ? 'Method' : 'Model'}</span>}<span>{sortHeading('detection', 'Found')}</span>
        {axes.map(on => <span key={on} title={axisLabels[on]}>{on === 'cost' ? sortHeading('cost', paired ? shortAxis.cost : lowValueHeads.cost)
          : on === 'doubt' && (selectedOnly || costDetails)
          ? <>{sortHeading('doubt', 'Refuted or unproven')}<Popover width={240} position="top-end" withArrow trapFocus returnFocus>
            <Popover.Target><button type="button" className="affected-info" aria-label="What does refuted or unproven mean?"><Info size={14} aria-hidden="true" /></button></Popover.Target>
            <Popover.Dropdown>{affected}
              {costDetails && pair === 'doubt' && comparison && <a className="chart-jump" href="#measure-comparison">See this chart<ArrowDown size={14} aria-hidden="true" /></a>}
            </Popover.Dropdown>
          </Popover></>
          : on === 'doubt' ? sortHeading('doubt', 'Refuted or unproven') : paired || (!phoneKey && on === 'refuted') ? shortAxis[on] : lowValueHeads[on]}</span>)}</div>
      {rows.map(([group, top]) => {
        if (selectedOnly && group !== pinned) return null
        const { configuration } = top.summary
        const { method, model, effort } = setupParts(configuration)
        const methodName = <span>{method}{configuration.experimental && <span className="row-tag">Experiment</span>}</span>
        const expanded = pinned === group
        const others = alternatives.get(group)
        const action = expanded ? 'Clear highlight' : others ? `Compare ${setups(others.length + 1)}` : `Highlight ${grouping}`
        return <Fragment key={group}>
          {!selectedOnly && <button className="key-group" type="button" {...groupEvents(group, configuration.id)} aria-expanded={expanded}
            aria-description={expanded ? action : `${percent(top.y)} found, ${valuesLabel(top)}. ${action}`}>
            <span className="key-identity">
              <span className="key-method"><Mark configuration={configuration} color={seriesColor(configuration, grouping)} />{byModel ? model || configuration.short : methodName}
                <ChevronDown size={14} aria-hidden="true" /></span>
              {!expanded && <span className="key-model">{byModel ? methodName : <><VendorMark configuration={configuration} />{model}</>}{effort && ` · ${effort}`}<Undelivered summary={top.summary} /></span>}
            </span>
            {!expanded && cells(top)}
          </button>}
          {expanded && setupsOf(group, top).map(point => {
            const setup = point.summary.configuration
            const parts = setupParts(setup)
            const highlight = () => linked?.point(setup.id)
            const clear = () => linked?.point(null)
            const choice = letters.get(setup.id)
            return <div className="key-entry" key={setup.id}>
              {costKey && onPick && canCompare && <button type="button" className="pick-setup" aria-pressed={!!choice}
                aria-label={`${choice ? 'Remove ' + choice : nextPick} · ${setupLabel(setup)}`} title={choice ? 'Remove from comparison' : chosen.length === 2 ? 'Use as setup B instead' : 'Add to comparison'}
                onClick={event => {
                  if (choice) removePick(setup.id)
                  else addPick(setup.id)
                  // The comparison tray opens over the bottom of a phone screen.
                  const row = event.currentTarget
                  if (phoneKey) requestAnimationFrame(() => row.scrollIntoView({ block: 'nearest' }))
                }}>
                {choice ? <>{choice}<X size={12} aria-hidden="true" /></> : nextPick}
              </button>}
              <button type="button" className="key-alternative"
                onMouseEnter={highlight} onMouseLeave={clear} onFocus={highlight} onBlur={clear}
                onClick={() => pinAndSelect(setup.id)}
                aria-description={`${setupLabel(setup)}, ${percent(point.summary.detection)} found, ${valuesLabel(point)}. Inspect evidence`}>
                <span className="key-alternative-name"><span>{parts[other]}{parts.effort && ` · ${parts.effort}`}<Undelivered summary={point.summary} /></span><ChevronRight size={13} aria-hidden="true" /></span>
                {cells(point)}
              </button>
            </div>
          })}
        </Fragment>
      })}
      {selectedOnly && boundNote && <div className="selection-notes">{boundNote}</div>}
      {!sharedKey && boundNote}
    </aside>
  }
  return <div className="plot-shell" onMouseLeave={() => setHovered(null)}>
    {!summaries.length ? <EmptySelection onRestore={onRestore} /> : !points.length ? <div className="plot-empty" role="status"><strong>{measure} is unavailable</strong>
      <ul className="reason-list">{withheld.map(row => <li key={row.reason}>{row.reason} ({setups(row.count)})</li>)}</ul>
      <span>No other impact band or average is substituted. Choose them above.</span></div>
      : view === 'setups' ? <SetupRows grouping={grouping} points={points} measure={measure} axis={axis} scale={scale} frontier={frontier} undecided={undecided} onSelect={onSelect} interactions={rowEvents} />
        : <div className="twin">{panels.map((panel, index) => <div className="scatter-panel" key={panel.on} data-highlight={panel.on === 'cost' && highlight || undefined}>
          {index === 1 && comparison}
          <div className="chart-comparison">
            <Scatter pick={onPick && canCompare ? { label: nextPick, add: addPick } : undefined} emphasis={panel.on === 'cost' && highlight ? { kind: highlight, ids: costLabels, open: undecided } : undefined} letters={highlight ? undefined : letters} paired={paired} grouping={grouping} points={panel.points} dimensions={`${lowerFirst(measure)} against ${lowerFirst(axisLabels[panel.on])}`}
              onClearGroup={pinned && !(highlight && panel.on === 'cost') ? () => setPinnedGroup(null) : undefined}
              found={measure} axis={panel.on} scale={panel.scale} spotlight={panel.on === 'cost' && highlight ? null : pinned ?? previewGroup} marked={hovered?.id ?? linked?.id ?? null} labelIds={panel.on === 'cost' ? costLabels : topIds} onSelect={pinAndSelect} interactions={interactions} height={height} />
            {panel.on === 'cost' && highlight && emphasized.length > 0
              ? <HighlightedSetups kind={highlight} open={undecided} rivals={rivals} points={emphasized} grouping={grouping} onFocus={linked?.point} onSelect={pinAndSelect} />
              : !sharedKey && keyFor(panel.on === 'cost' ? ['cost', 'doubt'] : [panel.on])}
            {index === 0 && phoneKey && !highlight && tops.size > 0 && <div className="key-jump">
              {pinnedSetup ? <button type="button" className="filter-chip" aria-label={`Clear ${pinnedName} highlight`} onClick={() => setPinnedGroup(null)}>
                <Mark configuration={pinnedSetup} color={seriesColor(pinnedSetup, grouping)} size={8} />{pinnedName}<X size={13} aria-hidden="true" />
              </button> : groupMenu}
              <button className="text-button" type="button" onClick={() => {
                setInlineKey(null)
                requestAnimationFrame(() => {
                  keyRef.current?.focus({ preventScroll: true })
                  keyRef.current?.scrollIntoView({ block: 'start' })
                })
              }}>{selectedOnly ? 'All values' : 'Values'}<ArrowDown size={14} aria-hidden="true" /></button>
              {!chosen.length && compare}
              {!pinnedSetup && <span className="phone-label-note">One dot per setup. Labels appear where they fit.{lineKey && <> {byModel ? 'Lines connect the same model.' : 'Highlight a method to connect its setups.'}</>}</span>}
            </div>}
            {index === 0 && belowCost && keyFor(shownAxes)}
          </div>
        </div>)}{sharedKey && !belowCost && keyFor(shownAxes)}</div>}
    {phoneKey && view === 'tradeoff' && chosen.length > 0 && <div className="compare-bar compare-tray">{choices}{compare}</div>}
    {hoveredPoint && hovered && <Tooltip pinned={!!pinned && !highlight} point={hoveredPoint} measure={view === 'tradeoff' ? 'Found' : measure} axes={view === 'tradeoff' ? shownAxes : [axis]} element={hovered.element} />}
    {view === 'tradeoff' && tops.size > 0 && <Disclosure title={`Most found and ${lowerFirst(lowest)} for each ${grouping}`}><div className={lowsAreTops ? 'method-strip lows-are-tops' : 'method-strip'}>
      {minimumOnly && <p className="strip-note">A cost marked Min is the minimum known. The actual cost may be higher than another setup’s in the same group.</p>}
      <p className="dots-key-item"><span className="dots-key" aria-hidden="true"><span /><span /><span /></span>Found by each {other} · large dot marks the top setup</p>
      <div className="strip-row strip-head"><span>{byModel ? 'Model' : 'Review method'}</span><span>Top setup (most found)</span>
        <span className="strip-found"><span className="strip-scale" aria-label={`Found by each ${other}`}>{[0, 50, 100].map(tick => <span key={tick}>{tick}%</span>)}</span>Found</span>{shownAxes.map(on => <span key={on}><Glossed text={shortAxis[on]} /></span>)}<span className="strip-low strip-low-head"><span className="strip-low-title">{lowest} for this {grouping}</span>
        <span className="strip-low-model">{byModel ? 'Method' : 'Model'}</span><span className="strip-low-value">{lowValueHeads[axis]}</span><span className="strip-low-found">Found</span></span></div>
      <ul aria-label={`Most found by ${grouping}`}>{[...tops].map(([id, top]) => {
        const { configuration } = top.summary, parts = setupParts(configuration)
        const group = parts[grouping], secondary = parts[other], color = seriesColor(configuration, grouping)
        const values = shownAxes.map(on => ({ on, text: formatMetric(on, metricOf(top.summary, on), top.starred, boundedOn(top.summary, on)) }))
        const low = lows.get(id), lowText = low ? formatMetric(axis, low.x, low.starred, low.bounded) : null
        const lowName = low ? setupParts(low.summary.configuration)[other] : null
        return <li key={id}><button type="button" className="strip-row" {...groupEvents(id, configuration.id)}
          aria-description={`${group}: top setup ${secondary}${parts.effort ? ` ${parts.effort}` : ''}, ${percent(top.y)} found, ${values.map(value => `${axisLabels[value.on]} ${value.text}`).join(', ')}${low ? `, ${lowerFirst(lowest)} ${lowText} with ${lowName}, ${percent(low.y)} found` : ''}. Highlight ${grouping}`}>
          <span className="strip-method"><Mark configuration={configuration} color={color} size={11} />{group}</span>
          <span className="strip-model">{!byModel && <VendorMark configuration={configuration} />}{secondary}{parts.effort && <span className="measure-effort"> · {parts.effort}</span>}{configuration.experimental && <span className="row-tag">Experiment</span>}</span>
          <span className="strip-value strip-found" data-label="Found"><span className="strip-dots" aria-hidden="true" style={{ '--mark-color': color } as CSSProperties}>
            {[0, 50, 100].map(tick => <span key={tick} className="strip-tick" style={{ left: `${tick}%` }} />)}
            {measured.filter(point => groupOf(point) === id).map(point =>
              <span key={point.summary.configuration.id} className={point === top ? 'strip-dot top' : 'strip-dot'} title={`${setupParts(point.summary.configuration)[other]}: ${percent(point.y)}`} style={{ left: `${point.y}%` }} />)}</span><Score summary={top.summary} /></span>{values.map(value => <span key={value.on} className={stripValue(value.text)} data-label={shortAxis[value.on]}><Marked text={value.text} /></span>)}
          <span className="strip-low" data-label={lowest}>{low && low.summary.configuration.id === configuration.id ? !lowsAreTops && <span className="strip-low-same">Same as the top setup</span> : low && <><span className="strip-low-model">{lowName}</span><span className="strip-low-value">{lowText && <Marked text={lowText} />}</span><span className="strip-low-found">{percent(low.y)}<span className="found-word"> found</span></span></>}</span></button></li>
      })}</ul>{lowsAreTops && <p className="strip-note">Each top setup also has the {lowerFirst(lowest)} in its group.</p>}</div></Disclosure>}
    {points.length > 0 && view === 'setups' && <ul className="chart-keys" aria-label="Chart key">
      <li><span className="whisker-key" aria-hidden="true" />Range with any one PR left out</li>
      {frontier.size > 0 && <li><span className="frontier-tag">{frontierWords[axis]}</span>No other setup finds more at a lower {lowerFirst(axisLabels[axis])}</li>}
      {undecided.size > 0 && <li><span className="frontier-tag unknown">{frontierWords[axis]}</span>Depends on a {lowerFirst(axisLabels[axis])} known only as a minimum</li>}
      {bounded && <li>Min means actual {axis === 'cost' ? 'cost' : 'token use'} may be higher.</li>}
    </ul>}
    {points.length > 0 && <ChartGuide title={guide ? 'How to read these charts' : undefined}><div className="plot-caption">
      {view === 'setups' && <span><span className="whisker-key" aria-hidden="true" />Rows are ordered by {lowerFirst(measure)}. The whisker spans this average with any one whole PR left out: sensitivity to these PRs, not a confidence interval.</span>}
      {view === 'tradeoff' && <GuideItem label="Table">Each {grouping} shows its setup with the highest detection among those with cost data. Select a {grouping} to compare its setups in the key and on the plot. Select it again to clear.</GuideItem>}
      {view === 'tradeoff' && <GuideItem label="Panels">Both charts use the same detection scale. Point at a setup to highlight the same {grouping}. Arrow keys move between setups. When a group is selected, arrows stay in that group. Press Escape to clear the group. Select a dot or its label, or press Enter to inspect evidence. If a tap could mean two setups, choose one from the list.</GuideItem>}
      {view === 'tradeoff' && <GuideItem label="Lines">Lines connect tested {other}s for the same {grouping}. Values between dots were not tested.{!byModel ? ' Both charts draw lines only on highlight.' : (pair === 'refuted' || pair === 'doubt') && ' The claims chart draws lines only on highlight. The shaded band spreads out setups with a value of zero.'}{!byModel && summaries.some(summary => summary.configuration.experimental) && ' A dashed line joins a skill experiment.'}</GuideItem>}
      {(view === 'tradeoff' || axis === 'doubt') && <GuideItem label="Unproven">An unproven claim is not shown to be false.</GuideItem>}
      {withheld.length > 0 && <span>Not plotted, {lowerFirst(measure)} unavailable: {withheld.map(row => `${row.reason} (${setups(row.count)})`).join(' ')}</span>}
      {bounded && <GuideItem label="Lower bounds">Where only part of the usage was recorded, the chart plots the minimum known value. {view === 'setups' ? 'The numbers show Min. These setups are left out of the frontier.' : 'The key marks these values with Min. When some costs are exact, “Show minimums” highlights the minimum prices.'}</GuideItem>}
      {view === 'tradeoff' && <GuideItem label="Nothing cheaper finds more">Rings the setups that found more problems than every cheaper one. It uses only cost and detection. A dashed ring rests on a minimum cost.</GuideItem>}
      {view === 'tradeoff' && unplotted.map(point => <span key={point.summary.configuration.id}>{setupLabel(point.summary.configuration)} · {percent(point.summary.detection)} found</span>)}
      {unplotted.length > 0 && <span>No {lowerFirst(axisLabels[axis])} for {unplotted.map(point => `${setupLabel(point.summary.configuration)} (${point.summary.reasons[axis]})`).join('; ')}.</span>}
      {(axis === 'refuted' || (view === 'tradeoff' && pair === 'refuted')) && <span>Refuted claims are compared on the {matching.included} of {matching.included + matching.excluded} selected PRs where every selected setup has admitted, assessed reviews, with PRs weighted equally. A setup that admitted only some trials of a matched PR is measured on the reviews it delivered; the tooltip gives its admitted trials.</span>}
      {axis === 'time' && <span>Completed trials only. Includes replacement attempts; excludes gaps between attempts, provisioning, and grading.</span>}
      {(axis === 'cost' || view === 'tradeoff') && costNote(shown) && <GuideItem label="Cost">{costNote(shown)}</GuideItem>}
      {points.some(point => point.summary.detectionNote) && <GuideItem label="Dotted underline">The value counts unresolved detection decisions as zero credit; point at it for the count.</GuideItem>}
      {guide}
    </div></ChartGuide>}
  </div>
}

/** A trial without an admitted review counts as catching nothing, so a gap changes how to read the rate. */
function deliveryNote({ admitted, trials }: Summary) {
  if (admitted < trials) return `${trials - admitted} of ${trials} trials delivered no usable review and count as catching nothing.`
}

function Undelivered({ summary }: { summary: Summary }) {
  const note = deliveryNote(summary)
  return note && <span className="undelivered" title={note}>{summary.admitted}/{summary.trials} reviews</span>
}

const Marked = ({ text }: { text: string }) => isMinimum(text) ? <><span className="minimum">{minimum('')}</span>{text.slice(minimum('').length)}</> : text

const noted = (summary: Summary) => summary.detectionNote ? ` (${summary.detectionNote.replace(/\.$/, '')})` : ''
const Score = ({ summary }: { summary: Summary }) => <span className={summary.detectionNote ? 'annotated' : undefined}>{percent(summary.detection)}</span>

function HighlightedSetups({ kind, open, rivals, points, grouping, onFocus, onSelect }: {
  kind: Highlight; open: Set<string>; rivals: Map<string, Plotted[]>; points: Plotted[]; grouping: Grouping; onFocus?: (id: string | null) => void; onSelect: (id: string) => void
}) {
  return <aside className="minimum-costs" aria-label={kind === 'minimums' ? 'Setups with minimum costs' : 'Setups where nothing cheaper finds more'}>
    <strong className="highlight-title">{kind === 'minimums' ? 'Minimum costs' : 'Nothing cheaper finds more'}</strong>
    <div className="minimum-row"><span>Setup</span><span>Found</span><span>{kind === 'minimums' ? 'Min cost' : 'Cost'}</span></div>
    {points.map(({ summary, x, starred, bounded }) => {
      const { configuration } = summary
      const { method, model, effort } = setupParts(configuration)
      const name = shortMethods[configuration.method] ?? method
      const byModel = grouping === 'model' && model
      const focus = () => onFocus?.(configuration.id)
      const clear = () => onFocus?.(null)
      const price = formatMetric('cost', x, starred)
      const others = kind === 'frontier' ? rivals.get(configuration.id) ?? [] : []
      const doubt = kind === 'minimums' ? summary.card.cost.perTrial.kind === 'atLeast' && `Full usage on ${summary.card.cost.measuredAttempts} of ${summary.card.cost.attempts} attempts`
        : others.length === 1 ? `Only if ${compactSetupLabel(others[0]!.summary.configuration)} costs over ${price}` : others.length > 1 && `Only if ${others.length} Min setups cost over ${price}`
      return <button type="button" className="minimum-row" key={configuration.id}
        aria-description={`${setupLabel(configuration)}, ${percent(summary.detection)} found${noted(summary)}, ${bounded ? 'at least ' : ''}${price} per trial. ${doubt ? doubt.replace(/\.?$/, '. ') : ''}Inspect evidence`}
        onMouseEnter={focus} onMouseLeave={clear} onFocus={focus} onBlur={clear} onClick={() => onSelect(configuration.id)}>
        <span><Mark configuration={configuration} color={seriesColor(configuration, grouping)} />
          <span>{byModel ? model : name}<span className="minimum-detail">{byModel ? name : model}{effort && ` · ${effort}`}</span>{doubt && <span className="minimum-detail">{doubt}</span>}</span>
        </span>
        <Score summary={summary} /><span>{kind === 'frontier' && bounded ? <Marked text={minimum(price)} /> : price}</span><ChevronRight size={14} aria-hidden="true" />
      </button>
    })}
    <p>{kind === 'minimums' ? 'Partial usage records give a minimum cost per trial. Actual costs may be higher.'
      : <>{open.size ? 'A solid ring marks a setup that found more problems than every cheaper one. A dashed ring depends on a cost known only as a minimum.' : 'Each found more problems than every cheaper setup.'} This looks only at cost and detection, not wrong claims or time.</>}</p>
  </aside>
}

type Interactions = { hover: (id: string, element: Element) => void; unhover: () => void }
type RowEvents = (id: string) => Pick<DOMAttributes<Element>, 'onMouseEnter' | 'onFocus' | 'onMouseLeave' | 'onBlur'>

function RankTicks({ values, at, label }: {
  values: number[]; at: (value: number) => number; label: (value: number) => string
}) {
  const { ref, width } = useElementSize()
  const visible = width ? spacedTicks(values, value => at(value) * width / 100, value => {
    const edge = value === values[0] || value === values.at(-1)
    return textWidth(label(value)) * (edge ? 2 : 1)
  }) : values.filter((_, index) => index === 0 || index === values.length - 1)
  return <span ref={ref} className="rank-ticks">{visible.map(value =>
    <span key={value} style={{ left: `${at(value)}%` }}>{label(value)}</span>)}</span>
}

function SetupRows({ grouping, points, measure, axis, scale, frontier, undecided, onSelect, interactions }: {
  grouping: Grouping
  points: Point[]; measure: string; axis: Axis; scale: Scale; frontier: Set<string>; undecided: Set<string>; onSelect: (id: string) => void; interactions: RowEvents
}) {
  const metricTicks = ticks(scale)
  return <div role="list" aria-label={`Setups ordered by ${lowerFirst(measure)}, with ${lowerFirst(axisLabels[axis])}`}>
    <p className="rank-context">{measure}{scale.kind !== 'linear' && <> · {axisLabels[axis]} on a {scaleNames[scale.kind]}</>}</p>
    <div className="rank-head" aria-hidden="true">
      <span>Review setup</span>
      <span className="rank-axis"><span className="rank-axis-title">Found</span>
        <RankTicks values={scoreTicks} at={value => value} label={value => `${value}%`} /></span>
      <span className="rank-axis"><span className="rank-axis-title">{shortAxis[axis]}</span>
        <RankTicks values={metricTicks} at={value => fraction(scale, value)} label={value => tickLabel(axis, value)} /></span>
    </div>
    {points.map(({ summary, range, metric, bounded, starred }) => {
      const { configuration } = summary
      const { method, model, effort } = setupParts(configuration)
      const score = summary.detection ?? 0, color = seriesColor(configuration, grouping)
      const missing = metric === null ? summary.reasons[axis] : null
      return <div role="listitem" key={configuration.id}>
        <button type="button" className="rank-row" onClick={() => onSelect(configuration.id)} {...interactions(configuration.id)}
          aria-description={`${configuration.short}: ${measure} ${percent(score)}${noted(summary)}${range ? `, ${percent(range.low)} to ${percent(range.high)} leaving one PR out` : ''}; ${axisLabels[axis]} ${formatMetric(axis, metric, starred, bounded)}${missing ? '. ' + missing : ''}${frontier.has(configuration.id) ? '; on the frontier of these two measures' : ''}. Inspect evidence`}>
          <span className="rank-name"><Mark configuration={configuration} color={color} />
            <span><strong>{method}</strong><span className="rank-model"><VendorMark configuration={configuration} />{model}{effort && ` · ${effort}`}
              {frontier.has(configuration.id) ? <span className="frontier-tag" title={`No other setup finds more at a lower ${lowerFirst(axisLabels[axis])}`}>{frontierWords[axis]}</span>
                : undecided.has(configuration.id) && <span className="frontier-tag unknown" title={`Depends on a ${lowerFirst(axisLabels[axis])} known only as a minimum`}>{frontierWords[axis]}</span>}</span></span></span>
          <span className="rank-cell"><span className="rank-value"><Score summary={summary} /></span>
            <span className="rank-track">{scoreTicks.map(tick => <span key={tick} className="rank-grid" style={{ left: `${tick}%` }} />)}
              {range && <span className="rank-whisker" style={{ left: `${range.low}%`, width: `${range.high - range.low}%` }} />}
              <span className="rank-dot" style={{ left: `${score}%` }}><Mark configuration={configuration} color={color} size={9} /></span></span></span>
          {metric === null ? <span className="rank-missing">Unavailable{missing && <span>{missing}</span>}</span>
            : <span className="rank-cell"><span className="rank-value"><Marked text={formatMetric(axis, metric, starred, bounded)} /></span>
              <span className="rank-track">{metricTicks.map(tick => <span key={tick} className="rank-grid" style={{ left: `${fraction(scale, tick)}%` }} />)}
                <span className="rank-dot" style={{ left: `${fraction(scale, metric)}%` }}><Mark configuration={configuration} color={color} size={9} /></span></span></span>}
        </button>
      </div>
    })}
  </div>
}

let measureContext: CanvasRenderingContext2D | null = null
function textWidth(text: string, size = 13) {
  measureContext ??= document.createElement('canvas').getContext('2d')
  if (!measureContext) return text.length * size / 2
  measureContext.font = `560 ${size}px 'Geist Variable', system-ui, sans-serif`
  return measureContext.measureText(text).width
}

const shortMethods: Record<string, string> = {
  'claude-builtin': 'Claude', codex: 'Codex', 'ce-code-review': 'CE', 'thermo-nuclear-review': 'Thermo', 'code-review-plugin': 'Plugin',
}

export function compactSetupLabel(configuration: Configuration) {
  const { method, model, effort } = setupParts(configuration)
  return [shortMethods[configuration.method] ?? method, model, effort].filter(Boolean).join(' · ')
}

const labelOf = (points: Point[], style: Grouping | 'short') => {
  const models = new Map<string, number>()
  for (const point of points) {
    const { method, model } = setupParts(point.summary.configuration)
    models.set(`${method}/${model}`, (models.get(`${method}/${model}`) ?? 0) + 1)
  }
  return (configuration: Configuration) => {
    const { method, model, effort } = setupParts(configuration)
    const label = effort && (models.get(`${method}/${model}`) ?? 0) > 1 ? `${model} · ${effort}` : model
    if (style === 'model') return label
    if (style === 'method') return effort ? `${method} · ${effort}` : method
    const name = shortMethods[configuration.method] ?? method
    return `${name} · ${label}`
  }
}

const pointRadius = 4.5
type Plotted = Point & { x: number; y: number }

function Scatter({ emphasis, pick, letters, paired, onClearGroup, grouping, points, found, dimensions, axis, scale, spotlight, marked, labelIds, onSelect, interactions, height = 400 }: {
  emphasis?: { kind: Highlight; ids: Set<string>; open?: Set<string> }; pick?: { label: string; add: (id: string) => void }; letters?: Map<string, string>; paired?: boolean; onClearGroup?: () => void; grouping: Grouping; found: string; dimensions: string; points: Plotted[]; axis: Axis; scale: Scale; spotlight: string | null; marked: string | null; labelIds: Set<string>; onSelect: (id: string) => void; interactions: Interactions; height?: number
}) {
  const { ref, width } = useElementSize()
  const corner = useId()
  const [choices, setChoices] = useState<Plotted[]>([])
  const svg = useRef<SVGSVGElement>(null)
  const [previewSide, setPreviewSide] = useState<'flex-start' | 'flex-end'>()
  // A tapped dot stays in view: its preview opens in the other half of the screen.
  const openChoices = (next: Plotted[]) => {
    const only = next.length === 1 ? next[0] : undefined
    setPreviewSide(only && svg.current ? svg.current.getBoundingClientRect().top + py(only.y) > window.innerHeight / 2 ? 'flex-start' : 'flex-end' : undefined)
    setChoices(next)
  }
  const zeros = points.filter(point => point.x === 0).length
  const zeroBand = scale.kind === 'sqrt' && zeros > 2 ? Math.min(80, Math.max(60, width * .16)) : 0
  const labelSize = width >= 760 ? 14 : 13
  const margin = { top: paired || zeroBand ? 26 : 18, right: 22, bottom: 50, left: labelSize === 14 ? 44 : 40 }
  const plot = { left: margin.left, right: Math.max(margin.left + 1, width - margin.right), top: margin.top, bottom: height - margin.bottom }
  const px = (value: number) => value === 0 && zeroBand ? plot.left + zeroBand / 2 : position(scale, value, plot.left + zeroBand, plot.right)
  const py = (value: number) => plot.bottom - value / 100 * (plot.bottom - plot.top)
  const groupOf = (point: Point) => seriesId(point.summary.configuration, grouping)
  const color = (point: Point) => seriesColor(point.summary.configuration, grouping)
  const selected = points.find(point => groupOf(point) === spotlight)
  const outside = (point: Point) => !!selected && groupOf(point) !== spotlight
  const letter = (point: Point) => letters?.get(point.summary.configuration.id)
  const focusLabel = grouping === 'model' ? 'method' : 'model'
  const restingText = labelOf(points, selected ? focusLabel : 'short')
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
  const previewed = choices.length === 1 ? choices[0]?.summary.configuration.id : undefined
  const markedId = previewed ?? marked
  const markedPoint = points.find(point => point.summary.configuration.id === markedId)
  const active = selected ? groupOf(selected) : markedPoint ? groupOf(markedPoint) : null
  // Methods run on unrelated models, so a resting line would draw a trend that nothing tested.
  const isolate = scale.kind === 'sqrt' || grouping === 'method'
  const lines = groupPaths(points, groupOf).filter(group => group.points.length > 1 && (!isolate || group.key === active))
  const along = (from: Plotted, to: Plotted) => {
    const steps = Math.ceil(Math.hypot(sx(to) - sx(from), py(to.y) - py(from.y)) / 6)
    return Array.from({ length: steps }, (_, index) => {
      const x = sx(from) + (sx(to) - sx(from)) * index / steps, y = py(from.y) + (py(to.y) - py(from.y)) * index / steps
      return { left: x - 2, top: y - 2, right: x + 2, bottom: y + 2 }
    })
  }
  const selectedName = selected && setupParts(selected.summary.configuration)[grouping]
  const hint = selectedName || (axis === 'doubt' ? width < 350 ? 'Fewer is better' : 'Fewer refuted or unproven' : axis === 'refuted' ? 'Fewer refuted claims' : axis === 'time' ? 'More found faster' : 'More found for less')
  const clearance = width < 600 ? 8 : 10
  const marks = [
    ...scoreTicks.map(tick => ({ left: 0, right: plot.left - 4, top: py(tick) - 9, bottom: py(tick) + 9 })),
    ...ordered.filter(point => letter(point) || !outside(point)).map(point => ({ left: sx(point) - clearance, top: py(point.y) - clearance, right: sx(point) + clearance, bottom: py(point.y) + clearance })),
    ...(width ? [{ left: plot.left, top: plot.top, right: plot.left + zeroBand + 30 + textWidth(hint, 14), bottom: plot.top + 30 }] : []),
  ]
  const obstacles = [...marks, ...lines.filter(group => !outside(group.points[0]!)).flatMap(group => group.points.slice(1).flatMap((point, index) => along(group.points[index]!, point)))]
  const clusters = new Map<Plotted, Plotted[]>()
  const shown = ordered.filter(point => letter(point) || (selected ? !outside(point) : labelIds.has(point.summary.configuration.id)))
  if (letters?.size) shown.sort((a, b) => Number(!!letter(b)) - Number(!!letter(a)))
  for (const point of shown) {
    const near = (selected || letter(point)) && [...clusters.keys()].find(other => Math.hypot(sx(point) - sx(other), py(point.y) - py(other.y)) < 2 * pointRadius)
    if (near) clusters.get(near)!.push(point)
    else clusters.set(point, [point])
  }
  const shortLabelIds = new Set<string>()
  const labelText = (point: Plotted) => {
    const group = clusters.get(point)
    if (group && group.length > 1) return joinedLabel(group.map(member => letter(member) ?? restingText(member.summary.configuration)))
    const { configuration } = point.summary
    const choice = letter(point)
    if (choice) {
      const { model, method, effort } = setupParts(configuration)
      const other = points.find(peer => peer !== point && letter(peer))?.summary.configuration
      const sameModel = other && seriesId(other, 'model') === seriesId(configuration, 'model')
      const variant = other?.method === configuration.method && effort ? effort : shortMethods[configuration.method] ?? method
      const full = `${choice} · ${compactSetupLabel(configuration)}`
      if (!shortLabelIds.has(configuration.id) && textWidth(full, labelSize) <= width * .68) return full
      const name = sameModel ? variant : model
      return name && textWidth(name, labelSize) < width * .4 ? `${choice} · ${name}` : choice
    }
    const text = restingText(configuration)
    return selected && focusLabel === 'method' && width < 350 && textWidth(text, labelSize) > width * .45
      ? shortMethods[configuration.method] ?? text : text
  }
  const minimumLabel = (point: Plotted) => axis === 'cost' && point.bounded && (clusters.get(point)?.every(member => member.bounded) ?? true)
  const request = (point: Plotted) => ({ id: point.summary.configuration.id, x: sx(point), y: py(point.y), width: textWidth(labelText(point), labelSize) + (minimumLabel(point) ? textWidth(' Min', 12) : 0), height: labelSize + 3 })
  const bounds = { left: plot.left + 2, right: plot.right - 2, top: zeroBand ? plot.top : 2, bottom: plot.bottom - 2 }
  const targets = [...clusters.keys()]
  const distances = width < 600 ? [12, 18, 22, 32, 42, 52, 62] : [12, 24, 36, 48, 60]
  const first = width && targets[0] ? placeLabels([request(targets[0])], marks, bounds, distances) : []
  const clear = width ? [...first, ...placeLabels(targets.slice(first.length).map(request), obstacles, bounds, distances, first)] : []
  const remaining = targets.filter(point => !clear.some(label => label.id === point.summary.configuration.id))
  const fallback = { ...bounds, left: plot.left - 6, right: width - 3 }
  const forced = width ? placeLabels(remaining.map(request), marks, fallback, distances, clear) : []
  const placed = [...clear, ...forced]
  for (const point of remaining) {
    const id = point.summary.configuration.id
    if (!width || !letter(point) || forced.some(label => label.id === id)) continue
    shortLabelIds.add(id)
    placed.push(...placeLabels([request(point)], marks, fallback, distances, placed))
  }
  const markedRequest = markedPoint && request(markedPoint)
  const lifted = markedPoint && markedRequest && width && !spotlight && !placed.some(label => label.id === markedId)
    ? placeLabels([markedRequest], marks, bounds, distances)[0] : undefined
  const labels = lifted ? [lifted, ...placed.filter(label => label.id !== markedId && !overlaps(label.box, lifted.box))] : placed
  const xTicks = width ? spacedTicks(ticks(scale), px, tick => textWidth(tickLabel(axis, tick), labelSize)) : []
  return <div ref={ref} className="tradeoff" data-group={grouping} style={{ minHeight: height }}>
    {width > 0 && <svg ref={svg} width={width} height={height} role="group" aria-label={`Plot of ${dimensions}. Lines connect tested setups for each ${grouping}${isolate ? ' on highlight' : ''}.`}>
      <defs><linearGradient id={corner} x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stopColor="var(--brand-accent)" stopOpacity="0.09" /><stop offset="0.45" stopColor="var(--brand-accent)" stopOpacity="0" />
      </linearGradient></defs>
      <rect className="plot-corner" x={plot.left} y={plot.top} width={plot.right - plot.left} height={plot.bottom - plot.top} fill={`url(#${corner})`} />
      {zeroBand > 0 && <rect className="zero-band" x={plot.left} y={plot.top} width={zeroBand} height={plot.bottom - plot.top} rx={6} />}
      <Axes plot={plot} axis={axis} scale={scale} xTicks={xTicks} px={px} py={py} height={height} fullTitle={width > 480} size={labelSize} />
      {zeroBand > 0 && <text x={plot.left} y={plot.top - 10} className="zero-count">{setups(zeros)} at exactly {tickLabel(axis, 0)}</text>}
      {lines.map(group => <polyline key={group.key} points={group.points.map(point => `${sx(point)},${py(point.y)}`).join(' ')}
        className={[group.key === active ? 'method-line active' : active ? 'method-line muted' : 'method-line', grouping === 'method' && group.points[0]!.summary.configuration.experimental ? 'experiment' : ''].join(' ').trim()} style={{ stroke: color(group.points[0]!) }} />)}
      {labels.filter(label => label.leader || selected).map(label => {
        const point = points.find(item => item.summary.configuration.id === label.id)
        if (!point) return null
        const end = label.anchor === 'middle' ? Math.max(label.box.left + 6, Math.min(sx(point), label.box.right - 6))
          : label.x + (label.anchor === 'start' ? -3 : 3)
        return <line key={`leader-${label.id}`} x1={sx(point)} y1={py(point.y)} x2={end} y2={label.y} className="leader-line" style={{ stroke: color(point) }} />
      })}
      {labels.map(({ id, box }) => <rect key={`backing-${id}`} x={box.left} y={box.top} width={box.right - box.left} height={box.bottom - box.top}
        fill="var(--panel)" pointerEvents="none" />)}
      {zeroBand > 0 && labels.filter(({ box }) => box.left < plot.left + zeroBand && box.right > plot.left).map(({ id, box }) => { const left = Math.max(box.left, plot.left)
        return <rect key={`band-${id}`} x={left} y={box.top} width={Math.min(box.right, plot.left + zeroBand) - left} height={box.bottom - box.top} fill="var(--brand-tint)" pointerEvents="none" /> })}
      {ordered.filter(point => point !== markedPoint && !spotlight && groupOf(point) === active).map(point => <circle key={point.summary.configuration.id} cx={sx(point)} cy={py(point.y)} r={8} className="mark-ring peer-ring" />)}
      {ordered.filter(point => letter(point) && point !== markedPoint).map(point =>
        <circle key={point.summary.configuration.id} cx={sx(point)} cy={py(point.y)} r={8} className="mark-ring" style={{ stroke: color(point) }} />)}
      {emphasis?.kind === 'frontier' && ordered.filter(point => emphasis.ids.has(point.summary.configuration.id) && point !== markedPoint).map(point =>
        <circle key={point.summary.configuration.id} cx={sx(point)} cy={py(point.y)} r={8} className="mark-ring frontier-ring" data-bounded={emphasis.open?.has(point.summary.configuration.id) || undefined} />)}
      {markedPoint && <circle cx={sx(markedPoint)} cy={py(markedPoint.y)} r={9} className="mark-ring" style={{ stroke: color(markedPoint) }} />}
      <ChartPoints emphasized={emphasis?.ids} letters={letters} onClearGroup={selected ? onClearGroup : undefined} found={found} onOverlap={openChoices} color={color} points={ordered} axis={axis} x={sx} y={py} muted={outside} onSelect={onSelect} interactions={interactions} />
      {labels.map(label => {
        const point = points.find(item => item.summary.configuration.id === label.id)
        if (!point) return null
        const cluster = clusters.get(point)
        const combined = cluster && cluster.length > 1
        return <text key={`label-${label.id}`} x={label.x} y={label.y} textAnchor={label.anchor} dominantBaseline="middle"
          aria-hidden="true" fontSize={labelSize} onMouseEnter={event => { if (!combined) interactions.hover(label.id, event.currentTarget) }} onMouseLeave={interactions.unhover}
          onClick={() => { interactions.unhover(); if (combined) openChoices(cluster); else onSelect(label.id) }}
          data-emphasized={emphasis?.ids.has(label.id) || undefined} className={label.id === markedId ? 'point-label marked' : markedId && !spotlight ? 'point-label dimmed' : 'point-label'} style={{ fill: `color-mix(in srgb, ${color(point)} 45%, var(--ink))` }}>{labelText(point)}{minimumLabel(point) && <tspan fontSize="12" fill="var(--muted)"> Min</tspan>}</text>
      })}
    </svg>}
    {choices.length > 0 && <Modal opened onClose={() => setChoices([])} attributes={{ header: { role: 'presentation' } }} centered size="sm" title={choices.length > 1 || !choices[0] ? 'Choose a setup' : setupLabel(choices[0].summary.configuration)} overlayProps={{ backgroundOpacity: choices.length > 1 ? .6 : .3 }}
      styles={previewSide ? { inner: { alignItems: previewSide } } : undefined}
      classNames={{ title: 'nearby-title', content: 'nearby-setups' }} closeButtonProps={{ 'aria-label': 'Close setup choices' }}>
      {choices.map(point => {
        const { configuration } = point.summary
        return <div key={configuration.id} className="nearby-choice"><button type="button" aria-description="Open evidence" className="nearby-setup" onClick={() => {
          setChoices([])
          onSelect(configuration.id)
        }}>
          <Mark configuration={configuration} color={color(point)} />
          <span><strong>{choices.length > 1 ? setupLabel(configuration) : 'Open evidence'}</strong>
            <span>{percent(point.y)} found · {point.bounded && axis === 'cost' ? 'Minimum cost' : shortAxis[axis]} {formatMetric(axis, point.x, point.starred, point.bounded && axis !== 'cost')}{axis === 'cost' && point.summary.doubt !== null && ` · ${percent(point.summary.doubt)} refuted or unproven`}</span></span>
          <ChevronRight size={16} aria-hidden="true" />
        </button>
          {pick && !letter(point) && <button type="button" className="nearby-pick" aria-label={`${pick.label} · ${setupLabel(configuration)}`} onClick={() => { setChoices([]); pick.add(configuration.id) }}>{pick.label}</button>}
        </div>
      })}
    </Modal>}
    <span className="better-hint" style={{ left: plot.left + zeroBand + 10, top: plot.top + 8 }}>
      {selected && selectedName ? <Mark configuration={selected.summary.configuration} color={color(selected)} size={8} /> : <ArrowUpLeft size={13} aria-hidden="true" />}
      {hint}
    </span>
  </div>
}

function Axes({ plot, axis, scale, xTicks, px, py, height, fullTitle = true, size }: {
  plot: { left: number; right: number; top: number; bottom: number }; axis: Axis; scale: Scale; xTicks: number[]
  px: (value: number) => number; py: (value: number) => number; height: number; fullTitle?: boolean; size: number
}) {
  const title = fullTitle ? axisLabels[axis] : shortAxis[axis]
  return <g fontSize={size}>
    {scoreTicks.map(tick => <g key={tick}><line x1={plot.left} x2={plot.right} y1={py(tick)} y2={py(tick)} className="grid-line" />
      <text x={plot.left - 8} y={py(tick)} className="tick-label" textAnchor="end" dominantBaseline="middle">{tick}%</text></g>)}
    {xTicks.map(tick => <g key={tick}><line x1={px(tick)} x2={px(tick)} y1={plot.top} y2={plot.bottom} className="grid-line" />
      <text x={px(tick)} y={plot.bottom + 21} className="tick-label" textAnchor="middle">{tickLabel(axis, tick)}</text></g>)}
    <text x={(plot.left + plot.right) / 2} y={height - 8} className="axis-title" textAnchor="middle">{title}{scale.kind === 'linear' ? '' : ` (${scaleNames[scale.kind]})`}</text>
  </g>
}

function ChartPoints({ emphasized, letters, onClearGroup, found, color, points, axis, x, y, muted, onSelect, onOverlap, interactions }: {
  emphasized?: Set<string>; letters?: Map<string, string>; found: string; onOverlap: (points: Plotted[]) => void
  color: (point: Point) => string; points: Plotted[]; axis: Axis; x: (point: Plotted) => number; y: (value: number) => number; muted?: (point: Plotted) => boolean
  onSelect: (id: string) => void; interactions: Interactions; onClearGroup?: () => void
}) {
  const [focused, setFocused] = useState<string | null>(null)
  const marks = points.map((point, index) => {
    const { id, short } = point.summary.configuration
    return { point, index, id, short, cx: x(point), cy: y(point.y) }
  })
  const targetRadius = 14
  const navigable = onClearGroup ? marks.filter(mark => letters?.has(mark.id) || !muted?.(mark.point)) : marks
  const tabStop = navigable.find(mark => mark.id === focused) ?? navigable[0]
  const hovered = useRef<string | null>(null)
  // Mobile Chrome can snap a synthesized click to a nearby circle, even between two dots.
  type Position = Pick<MouseEvent, 'clientX' | 'clientY'>
  const touch = useRef<Position | null>(null)
  const hit = (event: MouseEvent<SVGGElement>, { clientX, clientY }: Position = event) => {
    const { left, top } = event.currentTarget.ownerSVGElement!.getBoundingClientRect()
    const distance = (mark: typeof marks[number]) => Math.hypot(clientX - left - mark.cx, clientY - top - mark.cy)
    return { selected: marks.reduce((best, mark) => distance(mark) < distance(best) ? mark : best), distance }
  }
  return <g role="group" aria-label="Use arrow keys to move between setups and Enter to inspect evidence"
    onPointerDown={event => { touch.current = event.pointerType === 'touch' ? { clientX: event.clientX, clientY: event.clientY } : null }}
    onPointerCancel={() => { touch.current = null }}
    onMouseMove={event => {
      const mark = hit(event).selected
      if (hovered.current === mark.id) return
      hovered.current = mark.id
      interactions.hover(mark.id, event.currentTarget.querySelectorAll('.chart-point')[mark.index]!)
    }}
    onMouseLeave={() => { hovered.current = null; interactions.unhover() }}
    onClick={event => {
      if (!event.detail) return
      const { selected, distance } = hit(event, touch.current ?? event)
      const touched = touch.current !== null
      touch.current = null
      const nearby = nearbyMarks(marks, selected, distance, pointRadius, targetRadius)
      // A finger cannot hover, so a tap names the setup before opening its evidence.
      if (!nearby.length && !touched) { onSelect(selected.id); return }
      hovered.current = null
      interactions.unhover()
      onOverlap([selected.point, ...nearby.map(mark => mark.point)])
    }}>
    {marks.map(({ id, cx, cy }) => <circle key={id} aria-hidden="true" className="point-target" cx={cx} cy={cy} r={targetRadius} fill="transparent" />)}
    {marks.map(mark => {
      const { point, id, short, cx, cy } = mark
      return <g key={id} role="button" data-emphasized={emphasized?.has(id) || undefined} tabIndex={mark === tabStop ? 0 : -1} className={!letters?.has(id) && muted?.(point) ? 'chart-point muted' : 'chart-point'}
        aria-label={`${letters?.has(id) ? letters.get(id) + ' · ' : ''}${short}: ${found} ${percent(point.y)}${noted(point.summary)}, ${axisLabels[axis]} ${formatMetric(axis, point.x, point.starred, point.bounded)}. Inspect evidence`}
        onFocus={event => { setFocused(id); interactions.hover(id, event.currentTarget) }} onBlur={interactions.unhover}
        onClick={event => { if (!event.detail) onSelect(id) }}
        onKeyDown={event => {
          const { key, currentTarget } = event
          if (key === 'Escape') {
            event.preventDefault()
            if (onClearGroup) onClearGroup()
            else interactions.unhover()
            return
          }
          if (key === 'Enter' || key === ' ') { event.preventDefault(); onSelect(id); return }
          if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(key)) return
          event.preventDefault()
          const horizontal = key === 'ArrowLeft' || key === 'ArrowRight'
          const sorted = [...navigable].sort((a, b) => horizontal ? a.cx - b.cx : a.cy - b.cy)
          const step = key === 'ArrowLeft' || key === 'ArrowUp' ? -1 : 1
          const next = sorted[(sorted.indexOf(mark) + step + sorted.length) % sorted.length]!
          currentTarget.parentElement?.querySelectorAll<SVGGElement>('.chart-point')[next.index]?.focus()
        }}>
        <circle cx={cx} cy={cy} r={pointRadius} className="point-mark" fill={color(point)} />
      </g>
    })}
  </g>
}

function Tooltip({ pinned, point, measure, axes, element }: { pinned: boolean; point: Point; measure: string; axes: Axis[]; element: Element }) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const tip = ref.current
    const shell = element.closest('.plot-shell')?.getBoundingClientRect()
    if (!tip || !shell) return
    const box = element.getBoundingClientRect()
    const chart = element.closest('.tradeoff')
    const size = tip.getBoundingClientRect()
    const boxes = (selector: string) => Array.from(chart?.querySelectorAll(selector) ?? [], item => item.getBoundingClientRect())
    const placed = chart && shell.width >= 720 && plotTip(shell, box, size, window.innerHeight, {
      plot: chart.getBoundingClientRect(), labels: boxes('.point-label'),
      peers: boxes('.peer-ring'), dots: boxes('.chart-point:not(.muted), .better-hint, .zero-count, .axis-title'),
    })
    const place = placed || tipPlace(shell, box, 160, 320, window.innerHeight,
      element.closest('.leaderboard-paper, .measure-card')?.getBoundingClientRect().top ?? shell.top, size.height)
    tip.style.left = `${place.left}px`
    tip.style.top = `${place.top}px`
    tip.classList.toggle('positioned', !!placed)
    tip.classList.toggle('below', 'below' in place && place.below === true)
  })
  const { summary, range } = point
  const row = (key: string, label: string, value: ReactNode, note?: ReactNode) =>
    <span key={key} className="tip-row"><span className="tip-label">{label}</span><b>{value}</b>{note && <span className="tip-note">{note}</span>}</span>
  const cost = summary.card.cost.perTrial
  const showMetrics = axes[0] === 'cost' && axes[1] === 'doubt' && summary.cost !== null && summary.doubt !== null
  const spread = range && `${percent(range.low)}–${percent(range.high)} leaving one PR out`
  const lines: ReactNode[] = [
    showMetrics ? <span key="metrics" className="tip-metrics">
      <span>{measure}<b>{percent(summary.detection)}</b></span>
      <span>Cost per trial<b>{cost.kind === 'atLeast' && 'Min '}{formatMetric('cost', summary.cost, point.starred)}</b></span>
      <span>Refuted or unproven<b>{percent(summary.doubt)}</b></span>
    </span> : row('score', measure, percent(summary.detection), spread),
    showMetrics && spread && <span className="tip-note" key="spread">Found {spread}</span>,
    showMetrics && cost.kind === 'atLeast' && <span className="tip-note" key="reason">{cost.reason}</span>,
    summary.detectionNote && <span key="zero-credit" className="tip-note">{summary.detectionNote}</span>,
    ...(showMetrics ? [] : axes).map(axis => {
      const metric = metricOf(summary, axis), bounded = boundedOn(summary, axis)
      const note = axis === 'cost' && cost.kind === 'atLeast' ? cost.reason
        : metric === null || bounded ? summary.reasons[axis]
        : axis === 'doubt' ? 'At least one refuted or unproven claim' : undefined
      const label = bounded && axis === 'cost' ? 'Minimum cost per trial' : shortAxis[axis]
      return row(axis, label, formatMetric(axis, metric, point.starred, bounded && axis !== 'cost'), note)
    }),
    axes.includes('time') && summary.time && <span key="time-distribution" className="tip-note">Mean {duration(summary.time.mean)} · middle 50% {duration(summary.time.q1)} to {duration(summary.time.q3)} · {summary.time.reviews} timed trials</span>,
    row('count', `Trials admitted, ${summary.tasks} PRs`, `${summary.admitted} of ${summary.trials}`, summary.admitted < summary.trials ? `The other ${summary.trials - summary.admitted} count as catching nothing.` : summary.completed < summary.trials && `${summary.completed} complete`),
    !summary.configuration.builtin && row('skill', 'Skill', skillReleaseLabel([summary.configuration])),
    <span className="tip-keys" key="keys">{pinned ? 'Arrows move within the group. Esc clears it. Enter opens evidence.' : 'Arrows · Enter for evidence · Esc to hide'}</span>,
  ]
  return <div ref={ref} className="chart-tip" data-compact={showMetrics || undefined} role="presentation"><strong><SetupName configuration={summary.configuration} /></strong>{lines}</div>
}
