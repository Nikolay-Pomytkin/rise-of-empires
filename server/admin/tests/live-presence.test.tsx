import { expect, test } from 'bun:test'
import { createChartScene, renderChartSvg } from '@tanstack/charts'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { MemoryRouter } from 'react-router-dom'
import { FilterProvider } from '../src/lib/filters'
import type { LiveResponse } from '../src/lib/types'
import { LivePage } from '../src/pages/live'
import { buildPresenceChart } from '../src/pages/live-presence'

function renderLive(
  presence?: LiveResponse['presence'],
  loading = false,
  history: Partial<Pick<LiveResponse, 'now' | 'presence_history' | 'daily_peaks'>> = {},
) {
  const client = new QueryClient()
  if (!loading) {
    client.setQueryData(['live', 0], {
      presence,
      ...history,
      counts: {
        connections: 3, max_connections: 1000, sessions: 2, lobbies: 1,
        max_lobbies: 200, live_matches: 0, max_matches: 50,
      },
      lobbies: [], samples: [],
    })
  }
  return renderToStaticMarkup(
    <MemoryRouter>
      <QueryClientProvider client={client}>
        <FilterProvider><LivePage /></FilterProvider>
      </QueryClientProvider>
    </MemoryRouter>,
  )
}

test('Live Ops shows reporting installs separately from multiplayer capacity and samples', () => {
  const html = renderLive({ total: 1203, web: 1201, native: 2, expires_after_secs: 150 })
  const labels = html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')
  for (const words of [
    'Game Open Now 1,203 installs', 'Browser 1,201 · Desktop 2', 'Reported in the last 2m 30s',
    'menus, matches, background tabs and minimized windows',
    'Connections 3 / 1,000', 'Sessions 2 / 1,000', 'Open Lobbies 1 / 200',
    'Running Matches 0 / 50', 'Historical concurrency',
  ]) expect(labels).toContain(words)
  expect(html).toContain('sm:grid-cols-2 xl:grid-cols-5')
  expect(html).toContain('sm:col-span-2 xl:col-span-1')
})

test('Live Ops distinguishes no open games from pending or unsupported presence', () => {
  const zero = renderLive({ total: 0, web: 0, native: 0, expires_after_secs: 45 })
  expect(zero).toContain('Browser 0 · Desktop 0')
  expect(zero).toContain('Reported in the last 45s')
  expect(zero).not.toContain('Count unavailable')
  const legacy = renderLive()
  expect(legacy).toContain('Count unavailable')
  expect(legacy).not.toContain('Browser 0')
  expect(legacy).not.toContain('Open now by mode')
  expect(legacy).not.toContain('Daily peaks')
  expect(legacy).toContain('Connections &amp; Sessions')
  const loading = renderLive(undefined, true)
  expect(loading).not.toContain('Count unavailable')
  expect(loading).not.toContain('Browser 0')
})

const now = Date.parse('2027-01-01T00:03:24Z') / 1000
const presence = {
  total: 28, web: 19, native: 9, expires_after_secs: 150,
  modes: {
    menu: 1, tutorial: 2, campaign: 3, single_player: 4, multiplayer: 5, replay: 6, unknown: 7,
  },
}
const previous = { at: now - 600, total: 101, web: 73, native: 28 }
const current = { at: now - 90, total: 31, web: 21, native: 10 }

test('the mode split, current UTC peak and both histories co-exist with multiplayer', () => {
  const html = renderLive(presence, false, {
    now, presence_history: [previous, current], daily_peaks: [previous, current],
  })
  const text = html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')
  for (const label of [
    'Open now by mode', 'Today’s peak 31 at 00:01 UTC',
    'Menu 1 Tutorial 2 Campaign 3 Single-player 4 Multiplayer 5 Replay 6 Unreported 7',
    'Open installs · 24h', 'Daily peaks · 30d', 'Connections &amp; Sessions', 'Lobbies &amp; Matches',
  ]) expect(text).toContain(label)
  expect(html).toContain('Open installs over the last 24 hours')
  expect(text).not.toContain('No server samples')
})

test('yesterday’s peak does not carry over when the new day has no samples', () => {
  const html = renderLive(presence, false, {
    now, daily_peaks: [previous], presence_history: [],
  })
  expect(html).toContain('No open-game samples recorded yet.')
  const text = html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')
  expect(text).toContain('Today’s peak —')
  expect(text).not.toContain('Today’s peak 101')
})

test('both charts retain missing slots and distinguish recorded zeroes from gaps', () => {
  for (const daily of [true, false]) {
    const span = daily ? 86_400 : 300
    const end = Math.floor(now / span)
    const scene = createChartScene(buildPresenceChart([
      { ...previous, at: now - span * 3 },
      { at: now - span, total: 0, native: 0, web: 0 },
      current,
    ], daily, now), { width: 720, height: 260 })
    expect(scene.scales.x.domain).toHaveLength(daily ? 30 : 288)
    expect(scene.scales.x.domain.at(-1)).toBe(end)
    expect(scene.points.filter(p => p.xValue === end - 2)).toHaveLength(0)
    expect(scene.points.filter(p => p.xValue === end - 1).map(p => p.yValue)).toEqual([0])
    // Browser at the bottom and desktop above, both from this interval's peak.
    expect(scene.points.filter(p => p.xValue === end).map(p => p.yValue)).toEqual([21, 31])
    const svg = renderChartSvg(scene, { ariaLabel: 'Peaks' })
    expect(svg).toContain(daily ? 'Jan 1' : '00:00')
    expect(svg).not.toContain('NaN')
  }
})
