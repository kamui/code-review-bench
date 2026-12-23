import { z } from 'zod'
import type { Dataset } from './data'
import { bands, estimators } from './scoring'

export const chartViews = ['overview', 'skills', 'setups', 'models'] as const
export const axes = ['cost', 'doubt', 'refuted', 'tokens', 'time'] as const
export const scorecardTabs = ['detection', 'misses', 'delivery', 'reliability', 'remedies', 'controls', 'pre-existing', 'advice', 'usage', 'candidates', 'comparison', 'table'] as const
export const drawerTabs = ['reviews', 'references', 'coverage'] as const
export type ScorecardTab = (typeof scorecardTabs)[number]
export type DrawerTab = (typeof drawerTabs)[number]
export type Section = 'scorecard' | 'review-setups' | 'dimensions' | 'serious-misses'
export type Inspection = { kind: 'task' | 'configuration'; id: string; attemptId?: string; tab?: DrawerTab }

export type ComparisonSide<Row> = { kind: 'chosen'; id: string; row: Row } | { kind: 'missing'; id: string } | { kind: 'unset'; id?: undefined }

export function comparisonPair<Row extends { configuration: { id: string } }>(rows: Row[], first?: string, second?: string): { a: ComparisonSide<Row>; b: ComparisonSide<Row> } {
  const side = (id: string | undefined): ComparisonSide<Row> => {
    if (id === undefined) return { kind: 'unset' }
    const row = rows.find(item => item.configuration.id === id)
    return row ? { kind: 'chosen', id, row } : { kind: 'missing', id }
  }
  if (first === undefined && second === undefined) return { a: side(rows[0]?.configuration.id), b: side(rows[1]?.configuration.id) }
  return { a: side(first), b: side(second === first ? undefined : second) }
}

// A hand-edited or outdated link should fall back to the default view, not fail the page.
const lenient = <T extends z.ZodType>(schema: T) => schema.optional().catch(undefined)

export const explorerSearch = z.object({
  edition: lenient(z.literal('last-push')),
  chart: lenient(z.enum(chartViews)), axis: lenient(z.enum(axes)), band: lenient(z.enum(bands)), average: lenient(z.enum(estimators)),
  setups: lenient(z.string()), models: lenient(z.string()),
  compareA: lenient(z.string()), compareB: lenient(z.string()),
  q: lenient(z.string()), area: lenient(z.string()), change: lenient(z.string()), technology: lenient(z.string()), concern: lenient(z.string()), problem: lenient(z.string()),
  dimension: lenient(z.enum(scorecardTabs)), inspect: lenient(z.string()), attempt: lenient(z.string()), drawer: lenient(z.enum(drawerTabs)),
})
export type ExplorerSearch = z.infer<typeof explorerSearch>
export const clearedSearch = Object.fromEntries(Object.keys(explorerSearch.shape).map(key => [key, undefined])) as ExplorerSearch

const inspectionKeys = ['inspect', 'attempt', 'drawer'] as const
const stepKeys = ['chart', 'dimension', 'compareA', 'compareB'] as const

/** What a change means for the Back button: a new view or an opened drawer is a step; a filter or a sort is not. */
export function historyStep(search: ExplorerSearch, patch: ExplorerSearch): 'push' | 'replace' | 'close' {
  const changed = (key: keyof ExplorerSearch) => key in patch && patch[key] !== search[key]
  if (stepKeys.some(changed)) return 'push'
  if (!search.inspect || !('inspect' in patch)) return patch.inspect ? 'push' : 'replace'
  return patch.inspect === undefined && Object.keys(patch).every(key => inspectionKeys.some(item => item === key)) ? 'close' : 'replace'
}

export const unlessDefault = <T>(value: T, fallback: T) => value === fallback ? undefined : value

// A selection equal to its default stays out of the link, so the link follows setups added later.
export function listParam(ids: string[], known: string[], defaults: string[]) {
  const chosen = known.filter(id => ids.includes(id))
  return chosen.length === defaults.length && defaults.every(id => chosen.includes(id)) ? undefined : chosen.join(',')
}

export const listValue = (param: string | undefined, known: string[], defaults: string[]) =>
  param === undefined ? defaults : [...new Set(param.split(','))].filter(id => known.includes(id))

export const inspectionParams = (inspection: Inspection | null) => ({
  inspect: inspection ? `${inspection.kind === 'configuration' ? 'setup' : 'task'}:${inspection.id}` : undefined,
  attempt: inspection?.attemptId, drawer: unlessDefault(inspection?.tab, 'reviews'),
})

export function inspectionOf(search: ExplorerSearch, dataset: Dataset): Inspection | null {
  const [, prefix, id] = /^(setup|task):(.+)$/.exec(search.inspect ?? '') ?? []
  const kind = prefix === 'setup' ? 'configuration' : prefix === 'task' ? 'task' : null
  if (!kind || !id || !(kind === 'task' ? dataset.tasks : dataset.configurations).some(item => item.id === id)) return null
  return { kind, id, attemptId: search.attempt, tab: search.drawer }
}
