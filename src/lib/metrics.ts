import type { Configuration, Dataset } from './data'
import type { Band, Bounded, Estimator, Measure, Scorecard } from './scoring'

export type Axis = 'cost' | 'tokens' | 'refuted' | 'doubt' | 'time'
export type DetectionView = { band: Band; estimator: Estimator }
export type Reading = { text: string; reason: string | null; annotation?: string; fraction?: number }

export const bandLabels: Record<Band, string> = { serious: 'Serious', 'other-material': 'Other material', unknown: 'Unknown impact', all: 'All references' }
export const estimatorLabels: Record<Estimator, string> = { equalProblem: 'problems weighted equally', equalPr: 'PRs weighted equally' }
export const foundLabels: Record<Band, string> = { serious: 'Serious problems found', 'other-material': 'Other material problems found', unknown: 'Unknown-impact problems found', all: 'Known problems found' }
export const detectionLabel = (view: DetectionView) => `${foundLabels[view.band]}, ${estimatorLabels[view.estimator]}`
export const lowerFirst = (label: string) => label.charAt(0).toLowerCase() + label.slice(1)
export const upperFirst = (label: string) => label.charAt(0).toUpperCase() + label.slice(1)

export const measured = <T>(measure: Bounded<T>): T | null => measure.kind === 'available' ? measure.value : null
export const lowerBound = (measure: Bounded): number | null => measure.kind === 'unavailable' ? null : measure.value
export const scaled = (fraction: number | null): number | null => fraction === null ? null : fraction * 100
export const points = (measure: Measure): number | null => scaled(measured(measure))
const reasonOf = (measure: Bounded<unknown>) => measure.kind === 'available' ? null
  : measure.kind === 'atLeast' ? `Only a lower bound is known. ${measure.reason}` : measure.reason

/** Marks a value whose usage was only partly recorded. */
export const minimum = (text: string) => `Min ${text}`
export const isMinimum = (text: string) => text.startsWith(minimum(''))

export const reading = <T>(measure: Bounded<T>, format: (value: T) => string): Reading =>
  measure.kind === 'available' ? { text: format(measure.value), reason: null }
    : measure.kind === 'atLeast' ? { text: minimum(format(measure.value)), reason: measure.reason } : { text: 'Unavailable', reason: measure.reason }

const failureKinds: [RegExp, string][] = [
  [/outside allowed roots/, 'used a path outside the allowed folders'], [/tree identity changed/, 'changed the review clone'],
  [/do not match|the run pinned/, 'ran the wrong client or model version'], [/unresolvable range/, 'ran a diff that could not be checked'],
  [/controller stopped|processes disappeared/, 'lost the process that ran it'], [/expected one '|exit \d|exited \d/, 'left no usable report'],
]

export const failureKind = (reason: string) => failureKinds.find(([pattern]) => pattern.test(reason))?.[1] ?? reason

/** Groups the runner's messages, which hold commands and paths, into the reasons a reader needs. */
export function failureSummary(reasons: Record<string, number>) {
  const counts = new Map<string, number>()
  for (const [reason, count] of Object.entries(reasons)) {
    const kind = failureKind(reason)
    counts.set(kind, (counts.get(kind) ?? 0) + count)
  }
  return Array.from(counts, ([kind, count]) => `${count} ${kind}`).join('; ') || 'None'
}

export function reasonCounts(reasons: (string | null)[]) {
  const counts = new Map<string, number>()
  for (const reason of reasons) if (reason !== null) counts.set(reason, (counts.get(reason) ?? 0) + 1)
  return Array.from(counts, ([reason, count]) => ({ reason, count }))
}

export type Summary = {
  configuration: Configuration
  card: Scorecard
  detection: number | null
  detectionNote: string | null
  range: { low: number; high: number } | null
  cost: number | null
  tokens: number | null
  refuted: number | null
  doubt: number | null
  time: { median: number; mean: number; q1: number; q3: number; reviews: number; tasks: number } | null
  reasons: Record<'detection' | Axis, string | null>
  admitted: number
  completed: number
  trials: number
  tasks: number
}

/** `matchedRefuted` is the setup's rate on the PRs every compared setup admitted, so the plotted reliability axis compares like with like. */
export function summarize(configuration: Configuration, card: Scorecard, view: DetectionView, matchedRefuted: Measure): Summary {
  const recall = card.detection[view.band], range = measured(recall.omissions[view.estimator]), time = measured(card.time.summary)
  const refuted = matchedRefuted
  return {
    configuration, card, detection: points(recall[view.estimator]), detectionNote: recall.zeroCredit.reason,
    range: range && { low: range.low * 100, high: range.high * 100 },
    cost: lowerBound(card.cost.perTrial), tokens: lowerBound(card.tokens.perTrial), refuted: measured(refuted), doubt: points(card.reliability.reviewsWithDoubt.refutedOrUnproven),
    time: time && { ...time, reviews: card.time.completed, tasks: card.time.tasks },
    reasons: { detection: reasonOf(recall[view.estimator]), cost: reasonOf(card.cost.perTrial), tokens: reasonOf(card.tokens.perTrial),
      refuted: reasonOf(refuted), doubt: reasonOf(card.reliability.reviewsWithDoubt.refutedOrUnproven), time: reasonOf(card.time.summary) },
    admitted: card.delivery.admitted, completed: card.delivery.complete, trials: card.delivery.scheduled, tasks: card.coverage.ran,
  }
}

/** Effort, client version and repetition are properties of a setup, so they add no method or model. */
export function heroCounts(dataset: Dataset) {
  const families = dataset.tasks.flatMap(task => task.families)
  return { tasks: dataset.tasks.length, problems: families.length, awaitingEligibility: families.filter(family => family.eligibility !== 'approved').length,
    methods: new Set(dataset.configurations.map(configuration => configuration.method)).size,
    experiments: [...new Set(dataset.configurations.map(configuration => configuration.method))]
      .filter(method => dataset.configurations.every(configuration => configuration.method !== method || configuration.experimental)).length,
    models: new Set(dataset.configurations.flatMap(configuration => configuration.models)).size }
}

export function datasetStatus(dataset: Dataset) {
  const { coverage, audit } = dataset.evidence
  const limits = [
    ...coverage.complete ? [] : [coverage.assessedReviews < coverage.requiredReviews ? `${coverage.reason} ${coverage.assessedReviews} of ${coverage.requiredReviews} admitted reviews are assessed.` : coverage.reason],
    ...coverage.unresolvedRecoveries ? [`${coverage.unresolvedRecoveries} unresolved detection ${coverage.unresolvedRecoveries === 1 ? 'decision receives' : 'decisions receive'} zero credit.`] : [],
    ...coverage.unresolvedClaims ? [`${coverage.unresolvedClaims} ${coverage.unresolvedClaims === 1 ? 'claim remains' : 'claims remain'} unresolved.`] : [],
    ...audit.state === 'assessed' ? [] : [`The evaluator audit is ${audit.state}.${audit.reason ? ` ${audit.reason}` : ''}`]]
  return { label: limits.length ? 'v1 preview' : 'Current v1', complete: !limits.length, limits }
}

export function conditionDifferences(configurations: Configuration[]) {
  const names = Array.from(new Set(configurations.flatMap(configuration => configuration.conditions.map(condition => condition.name))))
  return names.flatMap(name => {
    const values = configurations.map(configuration => ({ configuration,
      value: configuration.conditions.find(condition => condition.name === name)?.values.join(', ') ?? 'unrecorded' }))
    return new Set(values.map(row => row.value)).size > 1 ? [{ name, values }] : []
  })
}

export function peerLabel(configurations: Configuration[]): string | null {
  const values = new Set(configurations.flatMap(configuration => configuration.conditions
    .filter(condition => condition.name === 'Cross-model peer').flatMap(condition => condition.values)))
  values.delete('none')
  return values.size ? `Cross-model peer ${Array.from(values).join(', ')}` : null
}

export const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`
export const percent = (value: number | null, digits = 1): string => value === null ? '—' : `${value.toFixed(digits)}%`
export const money = (value: number | null): string => {
  if (value === null) return '—'
  const amount = value > 0 && Number(value.toPrecision(2)) < 1 ? value.toPrecision(2) : value.toFixed(2)
  return `$${amount}`
}
export const compact = (value: number | null): string => value === null ? '—' : value < 999.5 ? String(Math.round(value))
  : new Intl.NumberFormat('en-US', { notation: 'compact', minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(value)

export const duration = (seconds: number): string => seconds < 60 ? `${Math.round(seconds)} s` : `${(seconds / 60).toFixed(1)} min`
const unitScale: Record<string, number> = { K: 1e3, M: 1e6, s: 1, min: 60 }

/** The number a displayed value starts with, for ordering a column; null when it shows none. */
export function shownNumber(text: string): number | null {
  const [, digits, unit] = /^(?:Min )?[$−-]?([\d,]*\.?\d+)(?:\s?(K|M|s|min)\b)?/.exec(text) ?? []
  return digits === undefined ? null : Number(digits.replaceAll(',', '')) * (unitScale[unit ?? ''] ?? 1)
}

export const share = (measure: Measure, annotation: string | null = null, digits = 1): Reading => ({
  ...reading(measure, value => percent(value * 100, digits)),
  ...measure.kind === 'available' && annotation ? { annotation } : {},
  ...measure.kind === 'available' ? { fraction: measure.value } : {},
})
export const perReview = (measure: Measure): Reading => reading(measure, value => value.toFixed(2))
