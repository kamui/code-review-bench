import { useContext, useEffect, useRef, useState } from 'react'
import type { CSSProperties } from 'react'
import { Accordion, Alert, Badge, Button, Code, CopyButton, Drawer, Group, Loader, Paper, Select, Stack, Tabs, Text, Title } from '@mantine/core'
import { ArrowLeftRight, Check, Download, ExternalLink, FileCheck2, FileClock, FileCode, FileJson, FileSearch, FileText } from 'lucide-react'
import { seriesColor, SeriesGrouping, SetupName, setupLabel } from './Chart'
import { costText, Disclosure, firstLine, humanize, Markdown, Referenced, Rich, Tag, Value } from './Reading'
import { fetchDetail, skillReleaseLabel } from '../lib/data'
import type { Attempt, AttemptDetail, Configuration, Dataset, Task } from '../lib/data'
import { bandLabels, compact, estimatorLabels, failureKind, foundLabels, duration, lowerFirst, measured, minimum, money, upperFirst, perReview, reading, share } from '../lib/metrics'
import { pendingCandidates, reviewFacts } from '../lib/scoring'
import type { Band, Estimator, Scorecard } from '../lib/scoring'
import { drawerTabs } from '../lib/view'
import type { Inspection } from '../lib/view'

// The same color tokens as the claim segments on the scorecard.
const outcomeTokens: Record<string, string> = { problem: 'problem-other-material', 'minor-defect': 'minor-defect', suggestion: 'suggestion-relied-on',
  'outside-this-change': 'outside-this-change', refuted: 'refuted', unsupported: 'refuted', unproven: 'unproven', unresolved: 'unresolved' }

// A finding or claim can carry several labels at once, as a comma-separated list.
function Outcome({ assignment }: { assignment: string }) {
  return <>{assignment.split(', ').map(part => <span key={part} className="outcome-badge"
    style={{ '--outcome': outcomeTokens[part] ? `var(--label-${outcomeTokens[part]})` : 'var(--muted)' } as CSSProperties}>{humanize(part)}</span>)}</>
}
const controlText: Record<Task['control'], string> = {
  'audited-clean': 'Audited clean control: an independent audit found no eligible problem.',
  provisional: 'Provisional control: audited, but a candidate on this PR awaits a ruling, so silence here is not yet counted as correct.',
  unaudited: 'Unaudited: the reference list is empty and no audit has been done. Silence here is not counted as correct.',
  'known-problems': 'No approved reference problem yet. This PR has no detection denominator and is not a clean control.',
}

export type SetupResult = { configuration: Configuration; card: Scorecard }

export function EvidenceDrawer({ dataset, results, band, estimator, inspection, now, onChange, onCompare, pair }: {
  pair?: [string, string]
  onCompare?: () => void
  dataset: Dataset; results: SetupResult[]; band: Band; estimator: Estimator; inspection: Inspection | null; now: Date; onChange: (inspection: Inspection | null) => void
}) {
  const comparing = useRef(false)
  const configuration = inspection?.kind === 'configuration' ? dataset.configurations.find(item => item.id === inspection.id) : undefined
  const task = inspection?.kind === 'task' ? dataset.tasks.find(item => item.id === inspection.id) : undefined
  return <Drawer opened={inspection !== null} onClose={() => onChange(null)} position="right" size="xl"
    closeButtonProps={{ 'aria-label': 'Close evidence' }} attributes={{ header: { role: 'presentation' } }}
    title={task ? <span className="setup-name"><span className="setup-name-text"><span className="setup-method">{task.repo} #{task.pr}</span><span className="setup-model">{upperFirst(task.shape)}</span></span></span> : configuration ? <SetupName configuration={configuration} /> : 'Evidence'}
    onExitTransitionEnd={() => {
      if (!comparing.current) return
      comparing.current = false
      const pickers = document.getElementById('comparison-pickers')
      pickers?.focus({ preventScroll: true })
      document.getElementById('dimensions')?.scrollIntoView({ block: 'start', behavior: 'instant' })
    }} classNames={{ title: 'drawer-title' }}>
    {inspection && <InspectionBody key={`${inspection.kind}:${inspection.id}`} dataset={dataset} results={results} band={band} estimator={estimator} pair={pair}
      onCompare={onCompare && (() => { comparing.current = true; onCompare() })}
      configuration={configuration} task={task} inspection={inspection} onChange={onChange} now={now} />}
  </Drawer>
}

function InspectionBody({ dataset, results, band, estimator, configuration, task, inspection, onChange, now, onCompare, pair }: {
  pair?: [string, string]
  onCompare?: () => void
  dataset: Dataset; results: SetupResult[]; band: Band; estimator: Estimator; configuration?: Configuration; task?: Task; inspection: Inspection; onChange: (inspection: Inspection) => void; now: Date
}) {
  const outcomes = dataset.outcomes.filter(outcome => configuration ? outcome.configurationId === configuration.id : outcome.taskId === task?.id)
  const allowed = new Set(outcomes.flatMap(outcome => outcome.attemptIds))
  const notRun = outcomes.filter(outcome => outcome.reason === 'No selected scheduled cell.')
  const attempts = dataset.attempts.filter(attempt => allowed.has(attempt.id))
  const tab = inspection.tab ?? 'reviews'
  const taskName = (id: string) => {
    const entry = dataset.tasks.find(item => item.id === id)
    return entry ? `${entry.repo} #${entry.pr}` : id
  }
  const setupName = (id: string) => {
    const entry = dataset.configurations.find(item => item.id === id)
    return entry ? setupLabel(entry) : id
  }
  const groups = new Map<string, { value: string; label: string }[]>()
  for (const item of attempts) {
    const owner = outcomes.find(outcome => outcome.attemptIds.includes(item.id))
    const setup = dataset.configurations.find(configuration => configuration.id === owner?.configurationId)
    const group = configuration ? taskName(item.taskId) : setup ? setupLabel(setup) : item.runId
    groups.set(group, [...groups.get(group) ?? [], { value: item.id, label: `Trial ${item.replicate} · ${attemptName(item)}${item.complete ? '' : ' · incomplete or invalid'}` }])
  }
  const attemptGroups = Array.from(groups, ([group, items]) => ({ group, items: items.sort((left, right) => left.label.localeCompare(right.label, 'en', { numeric: true })) }))
    .sort((left, right) => left.group.localeCompare(right.group))
  const opening = attemptGroups[0]?.items
  const compared = task && pair ? outcomes.find(outcome => outcome.configurationId === pair[0])?.attemptIds : undefined
  const attemptId = attempts.find(item => item.id === inspection.attemptId)?.id
    ?? attempts.find(item => item.complete && compared?.includes(item.id))?.id
    ?? opening?.find(item => attempts.find(entry => entry.id === item.value)?.complete)?.value ?? opening?.[0]?.value ?? null
  const currentGroup = attemptGroups.find(entry => entry.items.some(item => item.value === attemptId))?.group
  const [detail, setDetail] = useState<AttemptDetail | null>(null)
  const [error, setError] = useState('')
  const attempt = attempts.find(item => item.id === attemptId)
  useEffect(() => {
    setDetail(null); setError('')
    if (!attempt) return
    let cancelled = false
    fetchDetail(attempt.detailUrl).then(value => { if (!cancelled) setDetail(value) })
      .catch((reason: unknown) => { if (!cancelled) setError(reason instanceof Error ? reason.message : 'Unable to load review') })
    return () => { cancelled = true }
  }, [attempt])
  const reviews = useRef<HTMLDivElement>(null)
  const following = useRef(false)
  const openAttempt = (id: string) => {
    following.current = true
    onChange({ ...inspection, attemptId: id, tab: 'reviews' })
    requestAnimationFrame(() => {
      reviews.current?.scrollIntoView({ block: 'start' })
      reviews.current?.focus({ preventScroll: true })
    })
  }
  // A loading attempt is too short to scroll to the top of the drawer, so finish once it has loaded.
  useEffect(() => {
    if (!detail || !following.current) return
    following.current = false
    reviews.current?.scrollIntoView({ block: 'start' })
  }, [detail])
  const attemptOutcome = (id: string) => attempt?.assessment?.families.find(family => family.familyId === id)?.outcome
  const owner = task && outcomes.find(outcome => attempt && outcome.attemptIds.includes(attempt.id))
  const currentOwner = owner && setupName(owner.configurationId)
  const currentTask = task ?? dataset.tasks.find(item => item.id === attempt?.taskId)
  const familyName = (id: string) => currentTask?.families.find(family => family.id === id)?.shortLabel ?? id
  const novel = currentTask ? pendingCandidates(dataset, [currentTask.id], now) : []
  return <Stack gap="lg">
    {configuration && <><SetupResults result={results.find(item => item.configuration.id === configuration.id)} band={band} estimator={estimator} />
      {onCompare && <button type="button" className="text-button compare-setup" onClick={onCompare}>
        <ArrowLeftRight size={16} aria-hidden="true" />Compare this setup
      </button>}
      <Stack gap={4}>{!configuration.builtin && <Group gap="xs"><Tag>{skillReleaseLabel([configuration])}</Tag></Group>}<Disclosure title="Run notes"><div className="disclosure-body">
        <Text size="sm">{configuration.note}</Text>
        <ul className="source-links">
          {Array.from(new Set(configuration.skillReleases.map(release => release.provenanceUrl))).map(url => <li key={url}><a href={url} target="_blank" rel="noreferrer">Skill release provenance<ExternalLink size={12} aria-hidden="true" /></a></li>)}
          {configuration.reviewChange && <li><a href={configuration.reviewChange.url} target="_blank" rel="noreferrer">Review change: {configuration.reviewChange.summary}<ExternalLink size={12} aria-hidden="true" /></a></li>}
          {configuration.skillProvenanceUrl && <li><a href={configuration.skillProvenanceUrl} target="_blank" rel="noreferrer">Skill commits &amp; timestamps<ExternalLink size={12} aria-hidden="true" /></a></li>}
        </ul></div></Disclosure>
      <Disclosure title="Comparison conditions">
        <dl className="conditions">{configuration.conditions.map(condition => <div key={condition.name}><dt>{condition.name}</dt><dd>{condition.values.map(conditionValue).join(', ')}</dd></div>)}</dl></Disclosure></Stack></>}
    {task && <><Group gap="xs">{task.profile.concerns.map(concern => <Tag key={concern}>{concern}</Tag>)}</Group>
      <Group><Button component="a" href={task.sourceUrl} target="_blank" rel="noreferrer" variant="default" size="xs" leftSection={<ExternalLink size={14} />}>Original PR</Button>
        <Button component="a" href={task.packetUrl} target="_blank" rel="noreferrer" variant="default" size="xs" leftSection={<FileText size={14} />}>Review packet</Button></Group>
      <Text size="xs" c="dimmed">Revision {task.head.slice(0, 10)}. Each reference shows its own eligibility and impact state.</Text>
      <TaskResults task={task} results={results} band={band} pair={pair} onOpen={openAttempt} /></>}
    <Tabs ref={reviews} tabIndex={-1} className="drawer-tabs" value={tab} onChange={value => { const next = drawerTabs.find(item => item === value); if (next) onChange({ ...inspection, tab: next }) }}>
      <Tabs.List><Tabs.Tab value="reviews">Attempts ({attempts.length})</Tabs.Tab><Tabs.Tab value="references">References<span className="wide-only"> and candidates</span></Tabs.Tab><Tabs.Tab value="coverage">Coverage<span className="wide-only"> and failures</span></Tabs.Tab></Tabs.List>
      <Tabs.Panel value="reviews" pt="lg">
        <Stack gap="md">
          <Select label="Review attempt" description={currentGroup} searchable value={attemptId} onChange={value => onChange({ ...inspection, attemptId: value ?? undefined })}
            data={attemptGroups} />
          {error && <Alert color="red">{error}</Alert>}
          {attempt && <ReviewSummary attempt={attempt} />}
          {attempt && !detail && !error && <Loader size="sm" />}
          {detail && <>            {!detail.archiveUrl && <Text size="xs" c="dimmed">Transcript archive: {detail.archiveStatus}. No verified download is available.</Text>}
            {detail.assessment.state === 'unassessed' && <Text size="xs" c="dimmed">No current assessment is saved for this review, so its claims have no outcome yet.</Text>}
            {!detail.items.length && <Alert color="gray">{attempt?.admitted
              ? 'This review reported no findings. An empty review does not establish that the change is free of problems.'
              : 'This attempt returned no usable findings. Its failure and usage remain in the evidence.'}</Alert>}
            <Accordion variant="separated">{detail.items.map((item, index) => <Accordion.Item key={item.id} value={item.id}>
              <Accordion.Control><Group gap="xs" mb={6}><Text size="xs" c="dimmed" fw={560}>Finding {index + 1}</Text><Outcome assignment={item.assignment} />
                {caughtBy(item.claims).map(id => <span key={id} className="credit-tag"><Check size={13} aria-hidden="true" />Caught: {familyName(id)}</span>)}</Group>
                <Text size="sm" className="finding-claim"><Rich text={firstLine(item.claim).replace(/^Finding \d+\s*[—–:-]\s*/, '')} /></Text></Accordion.Control>
              <Accordion.Panel><Stack gap="sm"><Text size="xs" c="dimmed">{item.file}{item.line === null ? '' : `:${item.line}`}</Text>
                {item.claim.trim().includes('\n') && <Text size="sm" component="div"><Markdown text={item.claim} /></Text>}
                <Text size="sm" component="div"><Markdown text={item.consequence} /></Text>
                <Paper p="sm" className="evidence-note"><Text size="xs" fw={700} mb={5}>Current assessment</Text><Text size="sm" component="div"><Markdown text={item.notes} /></Text></Paper>
                {item.claims?.map(claim => <Paper withBorder p="sm" key={claim.id}><Stack gap="xs">
                  <Group gap={6}><Outcome assignment={claim.assignment} /></Group>
                  {claim.quote.trim() !== item.claim.trim() && <Text size="sm" component="div"><Markdown text={claim.quote} /></Text>}<Text size="sm" component="div"><Markdown text={claim.notes} /></Text>
                  <Text size="xs">Fix sufficiency: {claim.fix_sufficiency}</Text>
                  <Disclosure title="Grading record"><Stack gap="xs" className="disclosure-body">
                  {claim.knownProblems?.map(fact => <Text size="xs" key={fact.familyId}>{familyName(fact.familyId)}: says what goes wrong, {fact.saysWhat}; identifies the cause, {fact.identifiesCause}. {fact.reason}</Text>)}
                  {claim.preExistingProblems?.map(fact => <Text size="xs" key={fact.problemId}>Pre-existing problem {fact.problemId}: says what goes wrong, {fact.saysWhat}; identifies the cause, {fact.identifiesCause}. {fact.reason}</Text>)}
                  {claim.preExistingCandidateId && <Text size="xs">Pre-existing-problem candidate {claim.preExistingCandidateId} awaits admission and does not count as raised.</Text>}
                  {claim.canonical_claim_id && <Text size="xs" c="dimmed">Shared claim: {claim.canonical_claim_id}{claim.rulingUrl && <> · <a href={claim.rulingUrl} target="_blank" rel="noreferrer">Saved ruling</a></>}</Text>}
                  {claim.evidence.map((evidence, i) => <Text size="xs" key={i}>{evidence}</Text>)}
                  </Stack></Disclosure>
                </Stack></Paper>)}
                <Text size="sm"><strong>Fix suggestion: </strong>{item.proposedFix ? <Rich text={item.proposedFix} /> : 'No separate suggestion captured. The assessment may discuss a remedy embedded in the finding.'}</Text>
                <Badge variant="outline" color="gray" size="sm" radius="sm">Fix sufficiency: {humanize(item.fixSufficiency)}</Badge>
              </Stack></Accordion.Panel></Accordion.Item>)}</Accordion>
            <Disclosure title="How this review was run"><Paper withBorder p="md" radius="md" mt="sm"><Stack gap="xs">
            <Text size="sm" fw={700}>Observed review harness</Text>
            <Text size="sm">{detail.record.observed.harness} {detail.record.observed.cli_version}</Text>
            <Text size="sm">Models: {detail.record.observed.models.join(', ')} · Effort: {detail.record.observed.effort ?? 'Not reported'}</Text>
            <Text size="xs" c="dimmed">Prompt identity: {detail.record.observed.prompt_registry_match ?? 'No registry match recorded'}</Text>
            {detail.record.observed.prompt_hash ? <HashLine label="Prompt hash" value={detail.record.observed.prompt_hash} /> : <Text size="xs" c="dimmed">Prompt hash unavailable</Text>}
            {detail.record.observed.skill_tree && <HashLine label="Skill tree revision" value={detail.record.observed.skill_tree} />}
            <Text size="xs" c="dimmed">Subagents: {detail.record.observed.subagent_count} · Client-reported sandbox: {detail.record.observed.sandbox ?? 'Not reported'}</Text>
          </Stack></Paper></Disclosure><Group gap="xs">
            <Button component="a" href={detail.recordUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<FileJson size={14} />}>Attempt record</Button>
            {detail.billingCorrectionUrl && <Button component="a" href={detail.billingCorrectionUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs">Billing correction</Button>}
            {detail.usageCorrectionUrl && <Button component="a" href={detail.usageCorrectionUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<FileClock size={14} />}>Usage lower bound</Button>}
            {detail.normalizedUrl && <Button component="a" href={detail.normalizedUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<FileCode size={14} />}>Review JSON</Button>}
            {detail.assessment.receiptUrl && <Button component="a" href={detail.assessment.receiptUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<FileCheck2 size={14} />}>Current assessment receipt</Button>}
            {detail.assessment.verdictsUrl && <Button component="a" href={detail.assessment.verdictsUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<FileSearch size={14} />}>Assessor verdicts</Button>}
            {detail.archiveUrl && <Button component="a" href={detail.archiveUrl} download variant="subtle" size="xs" leftSection={<Download size={14} />}>Raw transcript</Button>}
          </Group>
          </>}
        </Stack>
      </Tabs.Panel>
      <Tabs.Panel value="references" pt="lg">{currentTask && <Stack><Title order={3} size="h4">{taskName(currentTask.id)}</Title>
        {attempt && <Text size="sm" c="dimmed">Known problems on this PR, checked against trial {attempt.replicate}, {attemptName(attempt)}{currentOwner && ` of ${currentOwner}`}.</Text>}
        {!currentTask.families.length && <Alert color="gray">{controlText[currentTask.control]} {currentTask.controlReason}.
          {currentTask.controlRulingUrl && <> <a href={currentTask.controlRulingUrl} target="_blank" rel="noreferrer">Saved control ruling</a></>}</Alert>}
        <Accordion variant="separated">{currentTask.families.map(defect => <Accordion.Item key={defect.id} value={defect.id}>
          <Accordion.Control><Group gap="xs"><Text size="xs" c="dimmed">{defect.id} · {humanize(defect.eligibility)} · {humanize(defect.impact)} impact</Text>
            {attemptOutcome(defect.id) === 'caught' ? <span className="credit-tag"><Check size={13} aria-hidden="true" />Caught in this review</span> : attemptOutcome(defect.id) === 'missed' && <Text size="xs" c="dimmed" component="span">Not caught in this review</Text>}</Group><Text size="sm" className="finding-claim">{defect.title}</Text></Accordion.Control>
          <Accordion.Panel><Stack gap="sm"><Text size="sm"><strong>Trigger: </strong>{defect.trigger}</Text><Text size="sm"><strong>Consequence: </strong>{defect.consequence}</Text>
            <Text size="sm"><strong>Required outcome: </strong>{defect.requiredOutcome}</Text>
            <Text size="sm"><strong>Eligibility, {lowerFirst(humanize(defect.eligibility))}: </strong>{defect.eligibilityReason}</Text><Text size="sm"><strong>Impact, {lowerFirst(humanize(defect.impact))}: </strong>{defect.impactReason}</Text>
            {defect.rulings.length > 0 && <Group gap="xs">{defect.rulings.map(ruling => <Button key={ruling.dimension} component="a" href={ruling.url} target="_blank" rel="noreferrer" variant="subtle" size="xs">Saved {ruling.dimension} ruling</Button>)}</Group>}
          </Stack></Accordion.Panel>
        </Accordion.Item>)}</Accordion>
        <PreExistingCatalog task={currentTask} />
        {novel.length > 0 && <><Title order={4} size="h5">Candidates awaiting a ruling</Title>
          {novel.map(candidate => <Paper withBorder p="sm" key={candidate.id}><Text size="xs" c="dimmed">{candidate.id} · recorded {candidate.recordedAt.slice(0, 10)}, {candidate.ageDays} {candidate.ageDays === 1 ? 'day' : 'days'} ago</Text>
            <Text size="sm">{candidate.claim}</Text><Text size="sm"><strong>Evidence limits: </strong><Referenced text={candidate.limits} task={currentTask} /></Text><Text size="sm"><strong>Decision relevance: </strong><Referenced text={candidate.relevance} task={currentTask} /></Text></Paper>)}</>}
        <Group><Button component="a" href={currentTask.registerUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs" leftSection={<ExternalLink size={14} />}>Open current reference records</Button></Group>
      </Stack>}</Tabs.Panel>
      <Tabs.Panel value="coverage" pt="lg"><Stack>
        <Text size="sm">{attempts.length} attempts{task ? '' : ' across all PRs, compared or not'}: {attempts.filter(item => item.admitted).length} gave a usable review and {attempts.filter(item => !item.admitted).length} did not. A replaced attempt and its cost stay in the record.</Text>
        {notRun.length > 0 && <Text size="sm">{configuration ? 'Not scheduled on' : 'Not scheduled for'} {notRun.map(outcome => configuration ? taskName(outcome.taskId) : setupName(outcome.configurationId)).join(', ')}.</Text>}
        {outcomes.filter(outcome => outcome.status !== 'ran' && !notRun.includes(outcome)).map(outcome => <Alert key={`${outcome.configurationId}:${outcome.taskId}`} color="yellow" title={taskName(outcome.taskId)}>
          {setupName(outcome.configurationId)}: {humanize(outcome.status)}. {outcome.reason}
        </Alert>)}
        {attempts.filter(item => !item.complete || item.predecessor).map(item => <Paper withBorder p="md" key={item.id}>
          <Text size="sm" fw={700}>{taskName(item.taskId)} · Trial {item.replicate}, {attemptName(item)}</Text>
          <Text size="sm">{item.admitted ? item.complete ? 'Usable review.' : 'Usable review, but it reported incomplete coverage.' : `No usable review: ${failureKind(item.disposition ?? '')}.`}</Text>
          {item.predecessor && <Text size="sm">Replaces {attemptName({ label: item.predecessor.split('/').at(-1) ?? '' })}.</Text>}
          {(!item.admitted || item.retryReason) && <Disclosure title="Recorded reason"><Text size="xs" c="dimmed" className="disclosure-body">{[!item.admitted && humanize(item.disposition), item.retryReason].filter(Boolean).join(' ')}</Text></Disclosure>}
          <Button size="xs" variant="subtle" mt="xs" onClick={() => openAttempt(item.id)}>Open this attempt</Button>
        </Paper>)}
        {attempts.every(item => item.complete && !item.predecessor) && <Text size="sm">No failed or replacement attempts in this selection.</Text>}
      </Stack></Tabs.Panel>
    </Tabs>
  </Stack>
}

export function PreExistingCatalog({ task }: { task: Task }) {
  if (!task.preExistingProblems?.length) return null
  return <>
    <Title order={4} size="h5">Approved pre-existing problems</Title>
    <Text size="sm">These problems predate the change and are separate from the reference problems. Raising one is counted separately; silence creates no miss.</Text>
    <Accordion variant="separated">{task.preExistingProblems.map(problem => <Accordion.Item key={problem.id} value={problem.id}>
      <Accordion.Control><Text size="xs" c="dimmed">{problem.id} / Impact {bandLabels[problem.impact]}</Text><Text size="sm" fw={560}>{problem.title}</Text></Accordion.Control>
      <Accordion.Panel><Stack gap="sm">
        <Text size="sm"><strong>Trigger: </strong>{problem.trigger}</Text>
        <Text size="sm"><strong>Consequence: </strong>{problem.consequence}</Text>
        <Text size="sm"><strong>Required outcome: </strong>{problem.requiredOutcome}</Text>
        {problem.admissionUrl && <Button component="a" href={problem.admissionUrl} target="_blank" rel="noreferrer" variant="subtle" size="xs">Saved pre-existing problem ruling</Button>}
      </Stack></Accordion.Panel>
    </Accordion.Item>)}</Accordion>
  </>
}

function SetupResults({ result, band, estimator }: { result?: SetupResult; band: Band; estimator: Estimator }) {
  if (!result) return null
  const { card, configuration } = result
  const cost = card.cost.perTrial
  const price = costText(configuration, [configuration])
  const items = [
    { label: foundLabels[band], cell: share(card.detection[band][estimator], card.detection[band].zeroCredit.reason) },
    { label: 'Problem claims per review', cell: perReview(card.reliability.problemClaimsPerReview) },
    { label: 'Refuted or unproven', cell: share(card.reliability.reviewsWithDoubt.refutedOrUnproven) },
    { label: cost.kind === 'atLeast' ? 'Minimum cost per trial' : 'Cost per trial',
      cell: cost.kind === 'atLeast' ? price(cost.value) : reading(cost, price) },
    { label: 'Median time', cell: reading(card.time.summary, value => duration(value.median)) },
    { label: 'Usable reviews', cell: `${card.delivery.admitted} of ${card.delivery.scheduled}` },
  ]
  const missing = items.flatMap(item => typeof item.cell !== 'string' && item.cell.text === 'Unavailable' && item.cell.reason ? [`${item.label} is unavailable: ${lowerFirst(item.cell.reason)}`] : [])
  return <><dl className="setup-results">{items.map(item => <div key={item.label}><dt>{item.label}</dt><dd><Value cell={item.cell} /></dd></div>)}</dl>
    <Text size="xs" c="dimmed">{foundLabels[band]} with {estimatorLabels[estimator]}. “Refuted or unproven” is the share of admitted reviews with at least one such claim.
      {card.delivery.admitted < card.delivery.scheduled && ' Trials without a usable review count as catching nothing.'}
      {cost.kind === 'atLeast' && <> {cost.reason}</>}{missing.map(reason => ` ${reason}`)}</Text></>
}

function TaskResults({ task, results, band, onOpen, pair }: { pair?: [string, string]; task: Task; results: SetupResult[]; band: Band; onOpen: (attemptId: string) => void }) {
  const grouping = useContext(SeriesGrouping)
  const side = (id: string) => pair?.includes(id) ? pair.indexOf(id) : 2
  const [showAll, setShowAll] = useState(!pair)
  const rows = results.flatMap(({ configuration, card }) => {
    const row = card.tasks.find(item => item.taskId === task.id)
    return row ? [{ configuration, row }] : []
  }).sort((left, right) => side(left.configuration.id) - side(right.configuration.id) || (measured(right.row.bands[band].recall) ?? -1) - (measured(left.row.bands[band].recall) ?? -1) || left.configuration.short.localeCompare(right.configuration.short))
  if (!rows.length) return null
  return <Paper withBorder radius="md" className="task-results">
    <Text size="sm" fw={700}>{foundLabels[band]} on this PR</Text><Text size="xs" c="dimmed">{pair ? showAll ? 'Your A/B pair, then the other selected setups by most found.' : 'Your A/B pair.' : 'Selected setups, most found first.'}</Text>
    <ul>{rows.filter(({ configuration }) => showAll || side(configuration.id) < 2).map(({ configuration, row }) => {
      const first = row.trials.find(trial => trial.attemptId)?.attemptId
      const cell = share(row.bands[band].recall, row.bands[band].zeroCredit.reason)
      const letter = ['A', 'B'][side(configuration.id)]
      return <li key={configuration.id} data-side={letter}><span className="task-result-name">{letter && <b className="pair-letter">{letter}</b>}<SetupName configuration={configuration} /></span>
        <span className="task-result-value"><Value cell={cell} />{typeof cell !== 'string' && cell.fraction !== undefined && <span className="cell-bar" aria-hidden="true"><span style={{ width: `${cell.fraction * 100}%`, background: seriesColor(configuration, grouping) }} /></span>}</span>
        <span className="task-result-trials">{row.trials.filter(trial => trial.state === 'admitted').length} of {row.trials.length} trials admitted</span>
        {first && <Button variant="subtle" size="compact-xs" aria-label={`Reviews by ${setupLabel(configuration)}`} onClick={() => onOpen(first)}>Reviews</Button>}</li>
    })}</ul>
    {pair && rows.length > 2 && <button type="button" className="text-button show-rows" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>{showAll ? 'Show only A and B' : `Show the other ${rows.length - 2} setups`}</button>}
  </Paper>
}

const conditionValue = (value: string) => value === 'n/a' ? 'Not applicable' : /^[a-z]+(-[a-z]+)*$/.test(value) ? humanize(value) : value

function ReviewSummary({ attempt }: { attempt: Attempt }) {
  const facts = attempt.assessment ? reviewFacts(attempt.assessment) : null
  return <Paper withBorder p="md" radius="md"><Group justify="space-between" gap="sm">
    <Badge color={attempt.complete ? 'teal' : 'orange'} variant="light">{attempt.complete ? 'Completed' : attempt.admitted ? 'Incomplete coverage' : 'Stopped / invalid'}</Badge>
    <Text size="sm">{attempt.cost === null && attempt.costLowerBound !== null ? minimum(money(attempt.costLowerBound)) : money(attempt.cost)}{attempt.billing === 'list-price-equivalent' ? ' list-price equivalent' : ''} · {attempt.outputTokens === null && attempt.outputTokensLowerBound !== null ? minimum(compact(attempt.outputTokensLowerBound)) : compact(attempt.outputTokens)} output tokens</Text>
  </Group><Text size="sm" mt="sm">{!facts ? 'Current claim and remedy judgments are unavailable.'
    : `${facts.caught} of ${attempt.assessment?.families.length} known problems found · ${facts.outcomes.refuted.distinct} refuted and ${facts.outcomes.unsupported.distinct} unproven claims · ${facts.outcomes.inconsequential.distinct} non-material observations`}</Text>
    {attempt.predecessor && <Text size="xs" c="dimmed" mt="xs">Replacement for {attempt.predecessor}. Trial costs include the original attempt.</Text>}
  </Paper>
}

const caughtBy = (claims: AttemptDetail['items'][number]['claims']) =>
  [...new Set((claims ?? []).flatMap(claim => claim.knownProblems ?? []).filter(fact => fact.saysWhat === 'yes').map(fact => fact.familyId))]

const attemptName = (attempt: Pick<Attempt, 'label'>) => attempt.label.replace(/^att-0*/, 'attempt ')

const HashLine = ({ label, value }: { label: string; value: string }) => <Group gap={6} wrap="nowrap">
  <Text size="xs" c="dimmed">{label}</Text><Code title={value}>{value.length > 16 ? `${value.slice(0, 12)}…` : value}</Code>
  <CopyButton value={value}>{({ copied, copy }) => <Button variant="subtle" size="compact-xs" onClick={copy}>{copied ? 'Copied' : 'Copy'}</Button>}</CopyButton>
</Group>
