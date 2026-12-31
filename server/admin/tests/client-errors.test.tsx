import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { ClientErrorTable } from '../src/pages/performance'

const longMessage = `panicked at registry/${'a'.repeat(120)}/runner.rs:683:69 RefCell already borrowed`
const recent = Array.from({ length: 15 }, (_, i) => ({
  at: 1000 + i,
  source: ['page', 'teardown', 'graphics', 'fatal'][i] ?? 'panic',
  message: i === 5 ? longMessage : `report-${i}`,
  platform: 'web', agent: 'agent', version: i === 4 ? '0' : '0.17.0',
  country: 'GB', install: '0123456789abcdef'.repeat(2),
}))
const data = {
  client_errors_recent: recent,
  client_errors_summary: recent.map((row, i) => ({
    ...row, count: 100 - i, players: 1, last_seen: row.at,
    platforms: [row.platform], versions: [row.version],
  })).reverse(),
}

test('the grouped and recent error views have distinct page sizes and default sorts', () => {
  const summary = renderToStaticMarkup(<ClientErrorTable tab="summary" data={data} />)
  expect(summary).toContain('Affected installs')
  expect(summary).toContain('Showing 1–12 of 15')
  expect(summary).toContain('report-0')
  expect(summary).not.toContain('report-12')
  const feed = renderToStaticMarkup(<ClientErrorTable tab="recent" data={data} />)
  expect(feed).not.toContain('Showing')
  expect(feed).toContain('report-14')
  expect(feed.indexOf('report-14')).toBeLessThan(feed.indexOf('report-13'))
  expect(feed).toContain('01234567')
  expect(feed).not.toContain(recent[0].install)
  for (const [html, rows] of [[summary, 12], [feed, 15]] as const) {
    expect(html.split('<tbody')[1].match(/<tr /g)).toHaveLength(rows)
  }
})

test('both views wrap long diagnostics and distinguish page warnings and legacy versions', () => {
  for (const tab of ['summary', 'recent'] as const) {
    const html = renderToStaticMarkup(<ClientErrorTable tab={tab} data={data} />)
    for (const label of [longMessage, 'page warning', 'teardown', 'Unknown', '0.17.0']) {
      expect(html).toContain(label)
    }
    const message = html.slice(0, html.indexOf(longMessage)).split('<span').at(-1)!
    expect(message).toContain('wrap-anywhere')
    expect(message).toContain('whitespace-normal')
    expect(message).not.toContain('line-clamp')
  }
})
