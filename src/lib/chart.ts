export type Scale = { kind: 'log' | 'linear' | 'sqrt'; min: number; max: number }

const steps = [1, 2, 5, 10]
const clean = (value: number) => Number(value.toPrecision(12))

function gridFloor(value: number) {
  const decade = 10 ** Math.floor(Math.log10(value))
  return clean(decade * ([...steps].reverse().find(step => step * decade <= value * (1 + 1e-9)) ?? 1))
}

function gridCeil(value: number) {
  const decade = 10 ** Math.floor(Math.log10(value))
  return clean(decade * (steps.find(step => step * decade >= value * (1 - 1e-9)) ?? 10))
}

export function logScale(values: number[]): Scale {
  const positive = values.filter(value => value > 0)
  if (!positive.length) return { kind: 'log', min: 0.1, max: 1 }
  const min = gridFloor(Math.min(...positive)), max = gridCeil(Math.max(...positive))
  if (Math.log10(max / min) <= 2.2) return { kind: 'log', min, max: max === min ? gridCeil(max * 1.01) : max }
  return { kind: 'log', min: 10 ** Math.floor(Math.log10(min)), max: 10 ** Math.ceil(Math.log10(max)) }
}

export function linearScale(values: number[]): Scale {
  const max = Math.max(0, ...values)
  if (max === 0) return { kind: 'linear', min: 0, max: 1 }
  const step = gridCeil(max / 4)
  return { kind: 'linear', min: 0, max: clean(Math.ceil(max / step - 1e-9) * step) }
}

/** A square-root scale from zero spreads values that crowd near zero while keeping their order. */
export const sqrtScale = (values: number[]): Scale => ({ ...linearScale(values), kind: 'sqrt' })

export function ticks(scale: Scale, dense = false): number[] {
  if (scale.kind === 'sqrt') {
    const grid: number[] = []
    for (let exponent = Math.floor(Math.log10(scale.max)) - 2; exponent <= Math.ceil(Math.log10(scale.max)); exponent++)
      for (const multiple of [1, 2, 5]) grid.push(clean(multiple * 10 ** exponent))
    const values = [0]
    for (const value of grid.filter(item => item <= scale.max * (1 + 1e-9))) {
      if (Math.sqrt(value / scale.max) - Math.sqrt((values.at(-1) ?? 0) / scale.max) >= 0.14) values.push(value)
    }
    return values
  }
  if (scale.kind === 'linear') {
    const step = gridCeil(scale.max / 4)
    return Array.from({ length: Math.round(scale.max / step) + 1 }, (_, index) => clean(index * step))
  }
  const decades = Math.log10(scale.max / scale.min)
  const multiples = dense || decades <= 2.2 ? [1, 2, 5] : [1]
  const values: number[] = []
  for (let exponent = Math.floor(Math.log10(scale.min)); exponent <= Math.ceil(Math.log10(scale.max)); exponent++) {
    for (const multiple of multiples) {
      const value = clean(multiple * 10 ** exponent)
      if (value >= scale.min * (1 - 1e-9) && value <= scale.max * (1 + 1e-9)) values.push(value)
    }
  }
  return values
}

export function spacedTicks(values: number[], x: (tick: number) => number, width: (tick: number) => number) {
  const last = values.at(-1)
  if (last === undefined || values.length < 3) return values
  const gap = 8
  const end = x(last) - width(last) / 2 - gap
  let start = -Infinity
  return values.filter((tick, index) => {
    if (tick === last) return true
    const center = x(tick), half = width(tick) / 2
    if (index > 0 && (center - half < start || center + half > end)) return false
    start = center + half + gap
    return true
  })
}

export function position(scale: Scale, value: number, from: number, to: number) {
  const clamped = Math.min(scale.max, Math.max(scale.min, value))
  const fraction = scale.kind === 'log' ? Math.log(clamped / scale.min) / Math.log(scale.max / scale.min)
    : scale.kind === 'sqrt' ? Math.sqrt((clamped - scale.min) / (scale.max - scale.min))
      : (clamped - scale.min) / (scale.max - scale.min)
  return from + fraction * (to - from)
}

/** Nondominated points, including ties, ordered by x. */
export function paretoFrontier<T extends { x: number; y: number }>(points: T[]): T[] {
  const frontier: T[] = []
  for (const point of [...points].sort((left, right) => left.x - right.x || right.y - left.y)) {
    const best = frontier.at(-1)
    if (!best || point.y > best.y || (point.x === best.x && point.y === best.y)) frontier.push(point)
  }
  return frontier
}

export type Box = { left: number; top: number; right: number; bottom: number }
export type LabelRequest = { id: string; x: number; y: number; width: number; height: number }
export type LabelPlacement = { id: string; x: number; y: number; anchor: 'start' | 'middle' | 'end'; box: Box; leader: boolean }

export const overlaps = (a: Box, b: Box) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom

/** Greedy placement in request order; a label that fits nowhere is left to the tooltip rather than drawn over data. */
export function placeLabels(requests: LabelRequest[], obstacles: Box[], bounds: Box, distances = [12, 24, 40, 58, 76], previous: LabelPlacement[] = []): LabelPlacement[] {
  const labels = previous.map(label => label.box)
  const placed: LabelPlacement[] = []
  for (const request of requests) {
    const half = request.width / 2 + 2
    const centerOffset = Math.max(bounds.left + half, Math.min(request.x, bounds.right - half)) - request.x
    const found = distances.flatMap(distance => {
      const diagonal = distance * 0.72
      const candidates: [number, number, LabelPlacement['anchor']][] = [
        [distance, 0, 'start'], [-distance, 0, 'end'], [diagonal, -diagonal, 'start'], [diagonal, diagonal, 'start'],
        [-diagonal, -diagonal, 'end'], [-diagonal, diagonal, 'end'], [centerOffset, -distance - 2, 'middle'], [centerOffset, distance + 2, 'middle'],
      ]
      return candidates.map(([dx, dy, anchor]) => {
        const x = request.x + dx, y = request.y + dy
        const left = anchor === 'start' ? x : anchor === 'end' ? x - request.width : x - request.width / 2
        const box = { left: left - 2, top: y - request.height / 2 - 1, right: left + request.width + 2, bottom: y + request.height / 2 + 1 }
        return { id: request.id, x, y, anchor, box, leader: distance > 12 || (anchor === 'middle' && dx !== 0) }
      })
    }).find(({ box, leader, x, y }) => {
      if (box.left < bounds.left || box.right > bounds.right || box.top < bounds.top || box.bottom > bounds.bottom) return false
      if (obstacles.some(other => overlaps(other, box))) return false
      const route = { left: Math.min(request.x, x), right: Math.max(request.x, x), top: Math.min(request.y, y), bottom: Math.max(request.y, y) }
      return !labels.some(other => overlaps(other, box) || (leader && overlaps(other, route)))
    })
    if (found) { placed.push(found); labels.push(found.box) }
  }
  return placed
}

export function joinedLabel(names: string[]) {
  const [first, ...others] = names
  if (!first) return ''
  const family = first.slice(0, first.lastIndexOf(' ') + 1)
  return [first, ...others.map(name => name.startsWith(family) ? name.slice(family.length) : name)].join(' / ')
}

export function nearbyMarks<T extends { cx: number; cy: number }>(marks: T[], selected: T, distance: (mark: T) => number, radius: number, targetRadius: number) {
  const betweenDots = distance(selected) > radius
  return marks.filter(mark => mark !== selected && (
    Math.hypot(mark.cx - selected.cx, mark.cy - selected.cy) < 2 * radius ||
    (betweenDots && distance(mark) <= targetRadius)
  ))
}

export function groupPaths<T extends { x: number; y: number }>(points: T[], key: (point: T) => string): { key: string; points: T[] }[] {
  const groups = new Map<string, T[]>()
  for (const point of points) groups.set(key(point), [...groups.get(key(point)) ?? [], point])
  return Array.from(groups, ([groupKey, members]) => ({ key: groupKey, points: [...members].sort((left, right) => left.x - right.x || left.y - right.y) }))
}

export type TipPlace = { left: number; top: number; below: boolean }

export function plotTip(shell: Box, mark: Box, size: { width: number; height: number }, viewport: number,
  { plot, labels, dots, peers }: { plot: Box; labels: Box[]; dots: Box[]; peers: Box[] }) {
  const { width, height } = size
  const gap = 12
  const x = (mark.left + mark.right) / 2, y = (mark.top + mark.bottom) / 2
  const maxTop = Math.max(0, viewport - height - gap)
  const minTop = Math.min(maxTop, Math.max(gap, plot.top))
  const right = shell.right - width
  const lefts = new Set([shell.left, right, plot.left, plot.right - width, x - width / 2, mark.left - gap - width, mark.right + gap])
  const tops = new Set([minTop, maxTop, plot.bottom - height, y - height / 2, mark.top - gap - height, mark.bottom + gap])
  for (const box of [...labels, ...peers]) {
    lefts.add(box.left - gap - width).add(box.right + gap)
    tops.add(box.top - gap - height).add(box.bottom + gap)
  }
  const hits = (box: Box, items: Box[]) => items.reduce((n, item) => n + Number(overlaps(box, item)), 0)
  const candidates = []
  for (const left of lefts) {
    if (left < shell.left || left > right) continue
    for (const top of tops) {
      if (top < minTop || top > maxTop) continue
      const box = { left: left - 4, top: top - 4, right: left + width + 4, bottom: top + height + 4 }
      if (overlaps(box, mark)) continue
      const distance = Math.hypot(Math.max(left - x, x - left - width, 0), Math.max(top - y, y - top - height, 0))
      const center = Math.hypot(x - left - width / 2, y - top - height / 2)
      const nearby = Math.floor(distance / (3 * gap))
      const outside = Number(left < plot.left || left + width > plot.right)
      candidates.push({ left, top, labels: hits(box, labels), peers: hits(box, peers), outside, nearby, dots: hits(box, dots), distance, center })
    }
  }
  const best = candidates.sort((a, b) => a.labels - b.labels || a.peers - b.peers ||
    a.outside - b.outside || a.nearby - b.nearby || a.dots - b.dots || a.distance - b.distance || a.center - b.center)[0]
  return best ? { left: best.left - shell.left, top: best.top - shell.top } : null
}

/** Places a tooltip over the mark, or under it when the mark is near the ceiling (the top of the clipping frame, or of the viewport) and there is more room under it, kept inside the shell's width. */
export function tipPlace(shell: DOMRect, mark: DOMRect, half = 160, headroom = 170, viewport = typeof window === 'undefined' ? Infinity : window.innerHeight, ceiling = shell.top, height = 0): TipPlace {
  const center = mark.left + mark.width / 2 - shell.left
  const left = Math.min(Math.max(center, half), Math.max(half, shell.width - half))
  const above = mark.top - Math.max(ceiling, 0)
  const room = viewport - mark.bottom
  const below = above < headroom && room > above && (room >= height + 10 || mark.top < height + 10)
  return { left, top: below ? mark.bottom - shell.top : mark.top - shell.top, below }
}
