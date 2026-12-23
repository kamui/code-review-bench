import { describe, expect, test } from 'bun:test'
import { groupPaths, linearScale, logScale, nearbyMarks, paretoFrontier, placeLabels, position, sideTip, spacedTicks, ticks, tipPlace } from './chart'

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
  })
  test('chooses the less crowded side only when there is room for the tooltip', () => {
    const shell = rect(0, 0, 1100, 600)
    const dots = [rect(600, 210, 9, 9), rect(610, 250, 9, 9), rect(230, 525, 9, 9)]
    expect(sideTip(shell, rect(500, 200, 9, 9), 900, 175, 0, dots).side).toBe('left')
    expect(sideTip(shell, rect(310, 200, 9, 9), 900, 175, 0, dots).side).toBe('right')
    expect(sideTip(shell, rect(550, 230, 9, 9), 900, 175, 0, [rect(400, 210, 9, 9)]).side).toBe('right')
  })
  test('slides past a cluster when neither adjacent placement is clear', () => {
    const shell = rect(0, 0, 960, 600)
    const cluster = [rect(445, 270, 30, 12), rect(540, 255, 9, 9)]
    const tip = sideTip(shell, rect(500, 260, 9, 9), 900, 175, 0, cluster)
    expect(tip).toMatchObject({ side: 'right', left: 549 })
    expect(sideTip(rect(0, 0, 520, 400), rect(250, 210, 9, 9), 900).side).toBeUndefined()
  })
  test('beside a mark, opens toward the middle of the shell and stays clear of the viewport edges', () => {
    expect(sideTip(rect(0, 0, 800, 400), rect(100, 200, 10, 10), 900)).toMatchObject({ side: 'right', left: 110, top: 205 })
    expect(sideTip(rect(0, 0, 800, 400), rect(700, 20, 10, 10), 900)).toMatchObject({ side: 'left', left: 700, top: 160 })
    expect(sideTip(rect(0, 0, 800, 400), rect(100, 120, 10, 10), 900, 160, 100)).toMatchObject({ top: 260 })
  })
})
