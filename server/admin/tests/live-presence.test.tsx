import { expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { MemoryRouter } from 'react-router-dom'
import { FilterProvider } from '../src/lib/filters'
import type { LiveResponse } from '../src/lib/types'
import { LivePage } from '../src/pages/live'

function renderLive(presence?: LiveResponse['presence'], loading = false) {
  const client = new QueryClient()
  if (!loading) {
    client.setQueryData(['live', 0], {
      presence,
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
  const loading = renderLive(undefined, true)
  expect(loading).not.toContain('Count unavailable')
  expect(loading).not.toContain('Browser 0')
})
