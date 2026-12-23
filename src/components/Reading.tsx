import { Table, Text, Tooltip, VisuallyHidden } from '@mantine/core'
import { useEffect, useRef, useState } from 'react'
import type { CSSProperties, ReactNode } from 'react'
import { ArrowDown, ArrowUp, ArrowUpDown, ChevronRight } from 'lucide-react'
import ReactMarkdown from 'react-markdown'
import type { Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { isMinimum, lowerFirst, minimum, money, peerLabel, reasonCounts, shownNumber } from '../lib/metrics'
import type { Configuration, Task } from '../lib/data'
import type { Reading } from '../lib/metrics'

export type Cell = string | Reading
export type Note = { reason: string; count: number; covers?: string[] }
export type Column<Row> = { label: string; value: (row: Row) => Cell; render?: (row: Row) => ReactNode }

export function PeerNote({ configurations, className }: { configurations: Configuration[]; className: string }) {
  const label = peerLabel(configurations)
  return label && <span className={className}><Glossed text={label} /></span>
}

const peerBadgeText = (label: string) => {
  const plain = label.match(/\(([^)]+)\)$/)?.[1]
  return plain ? plain.replace(/^./, letter => letter.toUpperCase()) : label.replace(/^Cross-model peer /, 'Peer ')
}

export function PeerBadge({ configuration }: { configuration: Configuration }) {
  const label = peerLabel([configuration])
  const entry = glossary.find(item => item.term === 'Cross-model peer')!
  return label && <Tooltip multiline w={300} label={<>{label}. {entry.definition}</>} withArrow><span className="peer-badge"><span aria-hidden="true">{peerBadgeText(label)}</span><VisuallyHidden>{label}</VisuallyHidden></span></Tooltip>
}

const listPriced = (configuration: Configuration) => configuration.billing === 'list-price-equivalent'
const listPriceMeaning = 'subscription usage valued at token list prices, not a bill or quota measurement'

// When every shown setup is list-priced, one note covers them all instead of an asterisk on each cost.
export const costStarred = (configuration: Configuration, shown: Configuration[]) => listPriced(configuration) && !shown.every(listPriced)
export const costText = (configuration: Configuration, shown: Configuration[]) => (value: number) => `${money(value)}${costStarred(configuration, shown) ? '*' : ''}`
export const costNote = (shown: Configuration[]) => !shown.some(listPriced) ? null
  : shown.every(listPriced) ? `Every cost is ${listPriceMeaning}.` : `* ${listPriceMeaning.replace(/^./, letter => letter.toUpperCase())}.`
export const costScaleNote = (shown: Configuration[]) => shown.length && shown.every(listPriced) ? 'list prices, log scale' : 'log scale'

const lowerBound = (cell: Cell) => typeof cell !== 'string' && isMinimum(cell.text)

// A lower bound already says what it is; its reason stays on the value instead of adding a numbered note.
export const notesFor = (cells: Cell[]): Note[] => {
  const groups = new Map<string, Note[]>()
  for (const note of reasonCounts(cells.map(cell => typeof cell === 'string' || lowerBound(cell) ? null : cell.reason ?? cell.annotation ?? null))) {
    const key = unresolvedDetection.test(note.reason) ? unresolvedSummary : note.reason
    groups.set(key, [...groups.get(key) ?? [], note])
  }
  return Array.from(groups, ([reason, members]) => members.length === 1 ? members[0]!
    : { reason, count: members.reduce((total, member) => total + member.count, 0), covers: members.map(member => member.reason) })
}

// Each value's own count stays in its hover text; the shared note says the rest once.
const unresolvedDetection = /^\d+ unresolved detection decisions? across \d+ reference problems? counts? as zero credit\./
const unresolvedSummary = 'Unresolved detection decisions count as zero credit; point at or tap a marked value for its count. They remain in the denominator; confirmed detections still count.'

export function Value({ cell, notes = [] }: { cell: Cell; notes?: Note[] }) {
  if (typeof cell === 'string') return cell
  const note = cell.reason ?? cell.annotation
  if (!note) return cell.text
  const index = notes.findIndex(item => item.reason === note || item.covers?.includes(note))
  if (index < 0 && !cell.reason && !lowerBound(cell))
    return <Tooltip multiline w={300} withArrow label={note}><span className="annotated" tabIndex={0}>{cell.text}</span></Tooltip>
  return <span className={lowerBound(cell) ? 'bounded' : cell.reason ? 'unavailable' : undefined} title={note}>{lowerBound(cell) ? <><span className="minimum">{minimum('')}</span>{cell.text.slice(minimum('').length)}</> : cell.text}{index >= 0 && <sup aria-hidden="true">{index + 1}</sup>}<VisuallyHidden>: {note}</VisuallyHidden></span>
}

export function Notes({ notes }: { notes: Note[] }) {
  if (!notes.length) return null
  return <div className="table-notes"><p className="notes-title">Notes on marked values</p>
    <ol aria-label="Notes on these values">
      {notes.map(note => <li key={note.reason}>{note.reason} <span className="note-count">({note.count} {note.count === 1 ? 'value' : 'values'})</span></li>)}
    </ol></div>
}

export function Disclosure({ title, children }: { title: string; children: ReactNode }) {
  return <details className="chart-guide"><summary><ChevronRight className="chevron" size={14} aria-hidden="true" />{title}</summary>{children}</details>
}

export const ChartGuide = ({ children, title = 'How to read this chart' }: { children: ReactNode; title?: string }) => <Disclosure title={title}>{children}</Disclosure>

// Saved review text marks code with Markdown backticks.
export const glossary: { term: string; definition: string; match?: RegExp }[] = [
  { term: 'Review setup', definition: 'A review method run on one model at one effort, with its client and settings.' },
  { term: 'Scheduled trial', definition: 'One planned run of a setup on a PR. Replacement attempts after an infrastructure failure stay inside it.', match: /schedul/i },
  { term: 'Admitted review', definition: 'A trial whose last attempt delivered a usable review.', match: /admitted|usable/i },
  { term: 'Per review', definition: 'Per admitted review: only trials that delivered a usable review count.', match: /per review/i },
  { term: 'Known problem', definition: 'A reference problem: an accepted problem, backed by a saved ruling, that reviews are checked against. The set can be incomplete.' },
  { term: 'Candidate', definition: 'A problem a review reported that is not yet a reference. It earns no credit until a human rules on it.', match: /candidate/i },
  { term: 'Impact band', definition: 'Serious, other material, or unknown. Unknown is never treated as low impact.' },
  { term: 'Refuted or unproven', definition: 'Evidence contradicts a refuted claim. An unproven claim lacks the evidence to stand and is not proven false.', match: /refuted|unproven/i },
  { term: 'Problems or PRs weighted equally', definition: 'Each reference problem counts the same, or each PR counts the same however many problems it has.', match: /weighted equally|per problem|per PR\b/i },
  { term: 'Matched PRs', definition: 'The selected PRs on which every selected setup has admitted, assessed reviews, so each setup is measured on the same PRs.', match: /matched PRs?/i },
  { term: 'Cross-model peer', definition: 'A second review by a model from another provider, which some skills can run. Off: the run used a single provider, so the skill ran without it.', match: /cross-model peer|peer off/i },
  { term: 'Min', definition: 'The minimum known value. Usage was only partly recorded, so the actual value may be higher.' },
]

const definition = (entry: (typeof glossary)[number]) => <span className="term-tip"><b>{entry.term}</b> {entry.definition}</span>

const recordId = /\b(GT-[a-z]*\d+|blind-[0-9a-f]+ items? \d+)\b/g

/** Grading records cite known problems and blind-graded review items by ID; each reads by name, with its ID on hover. */
export function Referenced({ text, task }: { text: string; task: Task | undefined }) {
  return text.split(recordId).map((part, index) => {
    if (index % 2 === 0) return part
    const problem = task?.families.find(family => family.id === part)
    const [shown, label] = problem ? [`“${problem.shortLabel}”`, `Known problem ${part}: ${problem.title}`]
      : part.startsWith('blind-') ? [`a review's finding`, `${part}: a finding in one review, named by the anonymous ID its graders saw.`] : [part, null]
    return label ? <Tooltip key={index} multiline w={320} withArrow label={label}><span className="term" tabIndex={0}>{shown}</span></Tooltip> : part
  })
}

/** A short list of glossary terms, each with its definition on hover and focus. */
export const GuideItem = ({ label, children }: { label: string; children: ReactNode }) => <span className="guide-item"><strong>{label}</strong><span>{children}</span></span>

export function KeyTerms({ terms }: { terms: string[] }) {
  const entries = glossary.filter(entry => terms.includes(entry.term))
  return <span className="key-terms">{entries.map(entry =>
    <Tooltip key={entry.term} multiline w={300} withArrow label={definition(entry)}><span className="term" tabIndex={0}>{entry.term}</span></Tooltip>)}</span>
}

/** The glossary terms that already appear in these labels, so a table marks each term once. */
const termsIn = (labels: string[]) => glossary.filter(entry => entry.match && labels.some(label => entry.match!.test(label))).map(entry => entry.term)

/** Running text with the first use of each glossary term marked, its definition on hover and focus. */
export function Glossed({ text, skip = [] }: { text: string; skip?: string[] }) {
  const parts: ReactNode[] = []
  const unused = glossary.filter(entry => entry.match && !skip.includes(entry.term))
  let rest = text
  for (;;) {
    const hits = unused.flatMap(entry => {
      const found = entry.match!.exec(rest)
      return found ? [{ entry, start: found.index, end: found.index + found[0].length }] : []
    }).sort((left, right) => left.start - right.start)
    const hit = hits[0]
    if (!hit) break
    let { start, end } = hit
    while (start > 0 && /\w/.test(rest[start - 1]!)) start--
    while (end < rest.length && /\w/.test(rest[end]!)) end++
    parts.push(rest.slice(0, start), <Tooltip key={parts.length} multiline w={300} withArrow label={definition(hit.entry)}>
      <span className="term" tabIndex={0}>{rest.slice(start, end)}</span></Tooltip>)
    unused.splice(unused.indexOf(hit.entry), 1)
    rest = rest.slice(end)
  }
  return <>{parts}{rest}</>
}


export function Tag({ children, filled = false }: { children: ReactNode; filled?: boolean }) {
  return <span className={filled ? 'tag filled' : 'tag'}>{children}</span>
}

export function Rich({ text }: { text: string }) {
  return text.split(/(`[^`]+`)/).map((part, index) => part.length > 2 && part.startsWith('`') && part.endsWith('`')
    ? <code key={index} className="inline-code">{part.slice(1, -1)}</code> : part)
}

const heading: Components['h1'] = ({ children }) => <p className="md-heading">{children}</p>
const markdownParts: Components = {
  h1: heading, h2: heading, h3: heading, h4: heading, h5: heading, h6: heading,
  a: ({ href, children }) => <a href={href} target="_blank" rel="noreferrer">{children}</a>,
  code: ({ children }) => <code className="inline-code">{children}</code>,
  table: ({ children }) => <div className="md-table"><table>{children}</table></div>,
}

/** Review text written in Markdown; raw HTML in it is shown as text, not run. */
export const Markdown = ({ text }: { text: string }) => <div className="markdown"><ReactMarkdown remarkPlugins={[remarkGfm]} components={markdownParts}>{text}</ReactMarkdown></div>

export const firstLine = (text: string) => text.trim().split('\n')[0]!.replace(/^(#{1,6}|[-*]|\d+\.)\s+/, '').replace(/\*\*|__/g, '')

export const humanize = (slug: string) => slug.replace(/-/g, ' ').replace(/^./, letter => letter.toUpperCase())

/** A header can stick to the page only when its table needs no sideways scroll box. */
export function StickyTable({ children, className }: { children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null)
  const [fits, setFits] = useState(false)
  useEffect(() => {
    const frame = ref.current, table = frame?.querySelector('table')
    if (!frame || !table) return
    const observer = new ResizeObserver(() => setFits(frame.clientWidth > 0 && table.offsetWidth <= frame.clientWidth))
    observer.observe(frame)
    observer.observe(table)
    return () => observer.disconnect()
  }, [])
  return <div ref={ref} className={className} data-fits={fits || undefined}>{children}</div>
}

export function DataTable<Row>({ label, rows: given, columns, rowKey, minWidth, empty = 'No selected setup.', foldShared = true, sortedBy, tint }: {
  label: string; rows: Row[]; columns: Column<Row>[]; rowKey: (row: Row) => string; minWidth: number; empty?: string; foldShared?: boolean; sortedBy?: string; tint?: (row: Row) => string
}) {
  const [chosen, setSort] = useState<{ label: string; direction: 'ascending' | 'descending' } | null>(null)
  // The rows can arrive already ordered by one column, which its heading then shows.
  const sort = chosen ?? (sortedBy ? { label: sortedBy, direction: 'descending' as const } : null)
  const sorted = columns.find(item => item.label === sort?.label)
  const rows = !chosen || !sorted ? given : given.map(row => ({ row, order: cellOrder(sorted.value(row)) })).sort((left, right) => {
    if (left.order === null || right.order === null) return Number(left.order === null) - Number(right.order === null)
    return (left.order - right.order) * (chosen.direction === 'ascending' ? 1 : -1)
  }).map(({ row }) => row)
  const cells = rows.map(row => columns.map(column => column.value(row)))
  const notes = notesFor(cells.flat())
  if (!rows.length) return <Text size="sm" c="dimmed">{empty}</Text>
  const column = (position: number) => cells.map(row => row[position] ?? '')
  // Columns that hold the same value for every setup say more as one line than as a repeated column.
  const constant = columns.map((_, position) => foldShared && position > 0 && rows.length >= 5 && column(position).every(cell => sameCell(cell, cells[0]?.[position] ?? '')))
  const numeric = columns.map((_, position) => position > 0 && column(position).every(cell => /^(Min )?[$\d.,/ %KM*+-]+$|^[\d.]+% to [\d.]+%$|^[\d.]+\s(s|min)(\sto\s[\d.]+\s(s|min))?$|^Unavailable$|^None$/.test(text(cell))))
  const shown = columns.flatMap((item, position) => constant[position] ? [] : [{ item, position }])
  const shared = columns.flatMap((item, position) => constant[position] ? [{ item, cell: cells[0]?.[position] ?? '' }] : [])
  const barred = shown.find(({ position }) => position > 0 && cells.some(row => { const cell = row[position]; return typeof cell === 'object' && cell.fraction !== undefined }))?.position
  const groups = groupHeads(shown)
  const orderable = (position: number) => numeric[position] && rows.length > 2
  const sortState = (item: Column<Row>, position: number) => orderable(position) ? { 'aria-sort': sort?.label === item.label ? sort.direction : 'none' as const } : {}
  const sorter = (item: Column<Row>, position: number) => {
    if (!orderable(position)) return null
    const active = sort?.label === item.label
    const Icon = !active ? ArrowUpDown : sort.direction === 'ascending' ? ArrowUp : ArrowDown
    return <button type="button" className="column-sort" data-active={active || undefined} aria-label={`Sort by ${lowerFirst(item.label)}`}
      onClick={() => setSort({ label: item.label, direction: active && sort.direction === 'descending' ? 'ascending' : 'descending' })}><Icon size={13} aria-hidden="true" /></button>
  }
  const grouped = groups.some(({ group }) => group !== null)
  return <>
    {shown.length > 3 && <p className="scroll-hint" aria-hidden="true">Swipe sideways for all {shown.length} columns</p>}
    <StickyTable><Table.ScrollContainer minWidth={Math.min(minWidth, 180 + shown.length * 84)} className="data-scroll"
      scrollAreaProps={{ viewportProps: { tabIndex: 0, role: 'region', 'aria-label': `${label}, scroll for more columns` } }}>
      <Table aria-label={label} className={shown.length <= 4 ? 'data-table dim-table few-columns' : 'data-table dim-table'}>
      <Table.Thead>{grouped ? <>
        <Table.Tr>{groups.map(({ group, members }) => group === null
          ? members.map(({ item, position, index }) => <Table.Th key={item.label} scope="col" rowSpan={2} data-numeric={numeric[position] || undefined} {...sortState(item, position)}>{sorter(item, position)}<Glossed text={item.label} skip={termsIn(shown.slice(0, index).map(column => column.item.label))} /></Table.Th>)
          : <Table.Th key={group} scope="colgroup" colSpan={members.length} className="group-head"><Glossed text={group} skip={termsIn(shown.slice(0, members[0]!.index).map(column => column.item.label))} /></Table.Th>)}</Table.Tr>
        <Table.Tr>{groups.flatMap(({ group, members }) => group === null ? [] : members.map(({ item, position, part }) => <Table.Th key={item.label} scope="col" data-numeric={numeric[position] || undefined} {...sortState(item, position)}><span className="visually-hidden">{group}, </span><span className="sort-lead">{sorter(item, position)}{part.split(' ')[0]}</span>{part.replace(/^\S+/, '')}</Table.Th>))}</Table.Tr>
      </> : <Table.Tr>{shown.map(({ item, position }, index) => <Table.Th key={item.label} scope="col" data-numeric={numeric[position] || undefined} {...sortState(item, position)}>{sorter(item, position)}<Glossed text={item.label} skip={termsIn(shown.slice(0, index).map(column => column.item.label))} /></Table.Th>)}</Table.Tr>}</Table.Thead>
      <Table.Tbody>{rows.map((row, index) => <Table.Tr key={rowKey(row)} style={tint && { '--mark-color': tint(row) } as CSSProperties}>{shown.map(({ item, position }) => {
        const cell = cells[index]?.[position] ?? ''
        return position === 0 ? <Table.Th key={item.label} scope="row">{item.render ? item.render(row) : <Value cell={cell} notes={notes} />}</Table.Th>
          : <Table.Td key={item.label} data-label={item.label} data-numeric={numeric[position] || undefined}><Value cell={cell} notes={notes} />
            {position === barred && typeof cell !== 'string' && cell.fraction !== undefined && <span className="cell-bar" aria-hidden="true"><span style={{ width: `${cell.fraction * 100}%` }} /></span>}</Table.Td>
      })}</Table.Tr>)}</Table.Tbody>
    </Table></Table.ScrollContainer></StickyTable>
    {shared.length > 0 && <p className="shared-values"><span className="shared-title">Same for every setup</span>
      {shared.map(({ item, cell }) => <span key={item.label} className="shared-value"><span>{item.label}</span><b><Value cell={cell} notes={notes} /></b></span>)}</p>}
    <Notes notes={notes} />
  </>
}

/** Neighbouring headings such as "Serious, per problem" and "Serious, per PR" share one spanning heading. */
function groupHeads<Item extends { item: { label: string }; position: number }>(shown: Item[]) {
  const groups: { group: string | null; members: (Item & { index: number; part: string })[] }[] = []
  shown.forEach((column, index) => {
    const split = column.item.label.match(/^([^,]+), (.+)$/)
    const group = index > 0 && split ? split[1]! : null
    const member = { ...column, index, part: split?.[2] ?? column.item.label }
    const last = groups.at(-1)
    if (group !== null && last?.group === group) last.members.push(member)
    else groups.push({ group, members: [member] })
  })
  return groups.flatMap(entry => entry.group !== null && entry.members.length < 2 ? entry.members.map(member => ({ group: null, members: [member] })) : [entry])
}

const cellOrder = (cell: Cell) => typeof cell !== 'string' && cell.fraction !== undefined ? cell.fraction : shownNumber(text(cell))
const text = (cell: Cell) => typeof cell === 'string' ? cell : cell.text
const sameCell = (left: Cell, right: Cell) => typeof left === 'string' || typeof right === 'string' ? left === right
  : left.text === right.text && (left.reason ?? left.annotation ?? null) === (right.reason ?? right.annotation ?? null)
