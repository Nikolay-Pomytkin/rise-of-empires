import { expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { getFeedback, getFeedbackScreenshot, subscribeUnauthorized } from '../src/lib/api'
import type { FeedbackMatch, FeedbackReport } from '../src/lib/types'
import { FeedbackPage } from '../src/pages/feedback'

const menu: FeedbackReport = {
  id: 'cafebabe'.repeat(4),
  received_at: 1798680000,
  message: '<img src=x onerror=alert(1)> ' + 'a'.repeat(1000),
  context: { mode: 'main_menu', platform: 'web', version: '0.17.0', protocol_version: 42 },
  has_screenshot: false,
}

function inbox(items?: FeedbackReport[], total = items?.length) {
  const client = new QueryClient()
  if (items) client.setQueryData(['feedback', 0], { items, total })
  return renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <FeedbackPage />
    </QueryClientProvider>,
  )
}

test('manual reports are readable without a match, escaped and never cut off', () => {
  const html = inbox([menu])
  for (const text of ['Main Menu', 'Web', '0.17.0', 'Protocol 42', menu.id,
    '&lt;img src=x onerror=alert(1)&gt;', 'a'.repeat(1000), 'wrap-anywhere']) {
    expect(html).toContain(text)
  }
  for (const marker of ['<img', 'Match details', 'View screenshot', 'line-clamp', 'href=']) {
    expect(html).not.toContain(marker)
  }
})

test('the inbox shows context and attachment availability without loading any image', () => {
  const context: FeedbackMatch = {
    ...menu.context, mode: 'quick_battle', platform: 'macos', map: 'TwinBays',
    age: 'ancient_age', tick: '17', seed: '18446744073709551615', tick_rate: 20,
    opening: 'Waterside', opponents: 1, difficulty: 'Easy', victory: 'Capital',
    requirements: true, goals: false, ruler: null, resources: { food: 120, stone: 5 },
    population: 7, population_cap: 20, camera: { grid: [0, -2], zoom: 1.25 },
    selected: [{ id: '18446744073709551610', kind: { Unit: 'FishingBoat' },
      grid: [12, 5], owner: 1, health: [5, 20], construction: null }],
  }
  const match = { ...menu, id: 'b'.repeat(32), message: 'Check the ship', has_screenshot: true, context }
  const html = inbox([menu, match], 26)
  for (const text of ['Quick Battle', 'macOS', 'Twin Bays', 'Ancient Age', 'Tick 17', context.seed,
    '120 food', 'Fishing Boat #18446744073709551610', '5/20 HP', '(0, -2) · 1.25×',
    'Showing 1–2 of 26', 'Previous', 'Next']) {
    expect(html).toContain(text)
  }
  expect(html.match(/View screenshot/g)).toHaveLength(1)
  for (const marker of ['<img', 'data:image', '/screenshot', 'events.csv']) {
    expect(html).not.toContain(marker)
  }
})

test('pending and empty inboxes have distinct states', () => {
  expect(inbox()).toContain('Loading feedback')
  expect(inbox([])).toContain('No feedback received yet.')
})

test('private reads use only same-origin admin credentials and recognize an expired session', async () => {
  const fetch = globalThis.fetch
  let expired = false
  const unsubscribe = subscribeUnauthorized(() => { expired = true })
  const urls: string[] = []
  const { signal } = new AbortController()
  try {
    globalThis.fetch = (async (url: string, options: RequestInit) => {
      urls.push(url)
      expect(options.credentials).toBe('same-origin')
      expect(options.cache).toBe('no-store')
      expect(options.signal).toBe(signal)
      return url.endsWith('/screenshot')
        ? new Response(null, { status: 401 })
        : Response.json({ items: [menu], total: 1 })
    }) as typeof fetch
    expect((await getFeedback(25, 25, signal)).items).toEqual([menu])
    expect(urls).toEqual(['/stats/api/feedback?limit=25&offset=25'])
    await expect(getFeedbackScreenshot(menu.id, signal)).rejects.toMatchObject({ status: 401 })
    expect(expired).toBe(true)
    expect(urls[1]).toBe(`/stats/api/feedback/${menu.id}/screenshot`)
  } finally {
    unsubscribe()
    globalThis.fetch = fetch
  }
})
