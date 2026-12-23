import { describe, expect, test } from 'bun:test'
import { groupPaths, joinedLabel, linearScale, logScale, nearbyMarks, paretoFrontier, placeLabels, position, plotTip, spacedTicks, ticks, tipPlace } from './chart'

test('names overlapping models without repeating the same family', () => {
  expect(joinedLabel(['Fable 5.1', 'Fable 5.2'])).toBe('Fable 5.1 / 5.2')
  expect(joinedLabel(['Opus 5.5', 'Sonnet 5.5'])).toBe('Opus 5.5 / Sonnet 5.5')
  expect(joinedLabel(['A', 'B'])).toBe('A / B')
})

test('offers choices for overlapping dots and taps between nearby targets, keeping direct hits precise', () => {
  const first = { cx: 0, cy: 0 }, second = { cx: 18, cy: 0 }, third = { cx: 0, cy: 12 }
  const choices = (x: number) => nearbyMarks([first, second, third], first, mark => Math.hypot(mark.cx - x, mark.cy), 4.5, 14)
  expect(choices(0)).toEqual([])
  expect(choices(4)).toEqual([])
  expect(choices(9)).toEqual([second])
  expect(choices(-10)).toEqual([])
  third.cy = 8
  expect(choices(0)).toEqual([third])
})

describe('scales', () => {
  test('spans wide ranges in whole decades and narrow ranges on a 1-2-5 grid', () => {
    const cost = logScale([0.0038, 0.12, 5.54])
    expect(cost).toEqual({ kind: 'log', min: 0.001, max: 10 })
    expect(ticks(cost)).toEqual([0.001, 0.01, 0.1, 1, 10])
    const minutes = logScale([0.6, 3.2, 11])
    expect(minutes).toEqual({ kind: 'log', min: 0.5, max: 20 })
    expect(ticks(minutes)).toEqual([0.5, 1, 2, 5, 10, 20])
  })
  test('starts linear scales at zero with round ticks', () => {
    expect(ticks(linearScale([0, 0.07, 0.6]))).toEqual([0, 0.2, 0.4, 0.6])
    expect(linearScale([0, 0])).toEqual({ kind: 'linear', min: 0, max: 1 })
  })
  test('keeps the outer ticks and drops crowded labels without moving them', () => {
    const values = [0, 2, 10, 20, 50]
    const width = (tick: number) => tick < 10 ? 19 : 28
    expect(spacedTicks(values, tick => Math.sqrt(tick) * 24, width)).toEqual([0, 2, 10, 50])
    expect(spacedTicks(values, tick => Math.sqrt(tick) * 36, width)).toEqual(values)
    expect(spacedTicks([0, 1, 2], tick => tick * 25, width)).toEqual([0, 2])
  })
  test('places log values proportionally and clamps outside the domain', () => {
    const scale = logScale([0.01, 1])
    expect(position(scale, 0.1, 0, 100)).toBeCloseTo(50)
    expect(position(scale, 0, 0, 100)).toBe(0)
  })
})

describe('pareto frontier', () => {
  test('keeps only points not beaten on both lower x and higher y', () => {
    const points = [{ x: 1, y: 50 }, { x: 2, y: 40 }, { x: 3, y: 90 }, { x: 3, y: 70 }, { x: 5, y: 90 }, { x: 0.5, y: 20 }]
    expect(paretoFrontier(points)).toEqual([{ x: 0.5, y: 20 }, { x: 1, y: 50 }, { x: 3, y: 90 }])
  })
  test('keeps every setup tied on the frontier and excludes ties on dominated points', () => {
    const points = [{ id: 'a', x: 1, y: 50 }, { id: 'b', x: 1, y: 50 }, { id: 'c', x: 2, y: 50 },
      { id: 'd', x: 2, y: 50 }, { id: 'e', x: 3, y: 90 }, { id: 'f', x: 3, y: 90 }, { id: 'g', x: 3, y: 80 }]
    expect(paretoFrontier(points).map(point => point.id)).toEqual(['a', 'b', 'e', 'f'])
  })
})

describe('label placement', () => {
  test('keeps leader lines clear of labels placed in a previous pass', () => {
    const bounds = { left: 0, top: 0, right: 200, bottom: 100 }
    const previous = placeLabels([{ id: 'a', x: 45, y: 40, width: 80, height: 12 }], [], bounds)
    const [label] = placeLabels([{ id: 'b', x: 100, y: 80, width: 160, height: 12 }], [], bounds, [60, 20], previous)
    expect(label?.y).toBe(58)
  })

  test('shifts a label above an edge point when the direct route is blocked', () => {
    const bounds = { left: 0, top: 0, right: 200, bottom: 100 }
    const [label] = placeLabels([{ id: 'edge', x: 196, y: 62, width: 100, height: 14 }],
      [{ left: 80, top: 45, right: 175, bottom: 85 }], bounds, [12, 28])
    expect(label?.anchor).toBe('middle')
    expect(label?.leader).toBe(true)
    expect(label?.box.right).toBeLessThanOrEqual(bounds.right)
    expect(label?.box.bottom).toBeLessThan(45)
  })

  test('never overlaps marks or other labels and drops labels with no free position', () => {
    const bounds = { left: 0, top: 0, right: 200, bottom: 100 }
    const marks = [{ left: 44, top: 44, right: 56, bottom: 56 }, { left: 52, top: 44, right: 64, bottom: 56 }]
    const placed = placeLabels([{ id: 'a', x: 50, y: 50, width: 40, height: 12 }, { id: 'b', x: 58, y: 50, width: 40, height: 12 }], marks, bounds)
    expect(placed).toHaveLength(2)
    const [first, second] = placed
    expect(first!.box.right <= second!.box.left || second!.box.right <= first!.box.left ||
      first!.box.bottom <= second!.box.top || second!.box.bottom <= first!.box.top).toBe(true)
    expect(placeLabels([{ id: 'wide', x: 10, y: 10, width: 500, height: 12 }], [], bounds)).toEqual([])
  })
})

describe('method groups', () => {
  test('groups points left to right and keeps groups apart', () => {
    const points = [{ x: 3, y: 60, g: 'a' }, { x: 1, y: 70, g: 'a' }, { x: 2, y: 80, g: 'b' }, { x: 2, y: 50, g: 'a' }]
    expect(groupPaths(points, point => point.g).map(group => [group.key, group.points.map(point => point.x)]))
      .toEqual([['a', [1, 2, 3]], ['b', [2]]])
  })
})

describe('tooltip placement', () => {
  const rect = (left: number, top: number, width: number, height: number): DOMRect =>
    ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) })
  test('opens above a mark with room, and below a mark near the top of the shell or of the screen', () => {
    expect(tipPlace(rect(0, 0, 800, 600), rect(400, 400, 10, 10), 160, 170).below).toBe(false)
    expect(tipPlace(rect(0, 0, 800, 600), rect(400, 100, 10, 10), 160, 170).below).toBe(true)
    expect(tipPlace(rect(0, -500, 800, 900), rect(400, 60, 10, 10), 160, 170).below).toBe(true)
    expect(tipPlace(rect(0, 500, 800, 400), rect(400, 760, 10, 10), 160, 300, 900).below).toBe(false)
    const shortScreen = (height: number) => tipPlace(rect(0, 200, 320, 900), rect(230, 410, 10, 10), 160, 320, 640, 200, height).below
    expect(shortScreen(150)).toBe(true)
    expect(shortScreen(230)).toBe(false)
  })
  const shell = rect(0, 0, 960, 600)
  const size = { width: 320, height: 210 }
  const empty = { plot: shell, labels: [], dots: [], peers: [] }
  test('places the measured tooltip below a mark when labels block both sides', () => {
    const labels = [rect(120, 130, 340, 28), rect(500, 130, 350, 28)]
    const tip = plotTip(shell, rect(475, 140, 10, 10), size, 650, { ...empty, labels })
    expect(tip).toEqual({ left: 320, top: 162 })
  })
  test('keeps the highlighted series clear when an adjacent placement is available', () => {
    const peers = [rect(220, 265, 9, 9)]
    const tip = plotTip(shell, rect(475, 260, 10, 10), size, 600, { ...empty, peers, labels: [rect(400, 100, 110, 440)] })
    expect(tip?.left).toBeGreaterThan(510)
  })
  test('keeps the heading clear and uses the key side when labels fill the plot', () => {
    const plot = rect(0, 280, 600, 400)
    const labels = [rect(0, 325, 600, 300)]
    const tip = plotTip(shell, rect(520, 310, 10, 10), size, 700, { ...empty, plot, labels })!
    expect(tip.top).toBeGreaterThanOrEqual(plot.top)
    expect(tip.left).toBeGreaterThanOrEqual(plot.right)
  })
  test('keeps a tooltip near its mark even when distant space has fewer dots', () => {
    const dots = [rect(180, 265, 9, 9), rect(790, 265, 9, 9)]
    const tip = plotTip(shell, rect(475, 260, 10, 10), size, 600, { ...empty, dots })!
    expect(Math.hypot(Math.max(0, tip.left - 480, 480 - tip.left - size.width),
      Math.max(0, tip.top - 265, 265 - tip.top - size.height))).toBeLessThan(48)
  })
  test('keeps tooltips on screen when scrolled and falls back if there is no space', () => {
    const plot = rect(25, -300, 800, 800)
    const tip = plotTip(plot, rect(725, 16, 10, 10), size, 480, { ...empty, plot })
    expect(tip?.top).toBe(338)
    expect(tip?.left).toBeLessThanOrEqual(plot.width - size.width)
    expect(plotTip(shell, shell, size, 300, empty)).toBeNull()
  })
})
