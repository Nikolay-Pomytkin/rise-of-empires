import { expect, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import { MemoryRouter } from 'react-router-dom'
import { TooltipProvider } from '../src/components/ui/tooltip'
import { DEFAULT_FILTERS, FilterProvider } from '../src/lib/filters'
import type { AdminMatchRow, MatchReport } from '../src/lib/types'
import { MatchesPage } from '../src/pages/matches'

const report: MatchReport = {
  platform: 'web', empire: 'british', leader: 'elizabeth', result: null, exit: null,
  skipped_tutorial: false, step: null, of: null, skipped: null,
}
const base: AdminMatchRow = {
  id: 'report-1', kind: 'tutorial', started_at: 100, ended_at: null, seconds: null,
  map: 'open', opening: 'inland', victory: 'capital', difficulty: 'peaceful',
  ending: 'no_end', game_version: '0.17.0', humans: 1, computers: 1, console_used: false,
  has_timeline: false, replay_bytes: null, players: [], report,
}

function table(...items: AdminMatchRow[]) {
  const client = new QueryClient()
  client.setQueryData(['meta'], {
    empires: [{ id: 'british', name: 'British Empire', leaders: [{ id: 'elizabeth', name: 'Elizabeth I' }] }],
    maps: [], tutorial_steps: [{ step: 10, title: 'Start your research' }],
  })
  client.setQueryData(['matches', DEFAULT_FILTERS, { limit: 25, offset: 0 }], {
    items, total: items.length,
  })
  const html = renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <FilterProvider>
          <TooltipProvider><MatchesPage /></TooltipProvider>
        </FilterProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  )
  return html.slice(html.indexOf('<tbody'), html.indexOf('</tbody>'))
}

test('tutorial rows distinguish later starts, last completed steps and explicit skips', () => {
  const later = table({ ...base, seconds: 130, report: { ...report, skipped: 8, step: 10, of: 26 } })
  for (const label of ['Tutorial', 'Completed step 10/26 · Start your research', 'Started at step 9',
    'No end reported', '≥ 2m 10s', 'British Empire · Elizabeth I', 'Web']) {
    expect(later).toContain(label)
  }
  expect(later).not.toContain('Skipped tutorial')
  const skipped = table({ ...base, ending: 'decided', report: { ...report, skipped_tutorial: true, result: 'won' } })
  expect(skipped).toContain('Skipped tutorial')
  expect(skipped).toContain('Won')
  expect(skipped).toContain('Progress unavailable')
  expect(skipped).not.toContain('>0s<')
  expect(skipped).not.toContain('≥')
})

test('campaign attempts and tutorial reports never link to a replay, account or match', () => {
  const history = {
    ...base, id: 'uuid', kind: 'multiplayer', report: undefined, ending: 'decided',
    seconds: 30, replay_bytes: 100,
    players: [{ player: 1, name: 'Player A', email: null, account_id: 'user', human: true,
      empire: 'british', leader: 'elizabeth', outcome: 'won', resigned: false }],
  }
  const reports = table(
    { ...history, kind: 'campaign', report: { ...report, result: 'lost' } },
    { ...base, ending: 'part_complete', report: { ...report, result: 'left', exit: 'part_complete' } },
  )
  expect(reports).toContain('Campaign battle')
  expect(reports).toContain('Lost')
  expect(reports).toContain('Part Complete')
  for (const marker of ['cursor-pointer', 'Player A', '/replay']) expect(reports).not.toContain(marker)
  const recorded = table(history)
  for (const marker of ['cursor-pointer', 'Player A', '/replay', 'MP', 'Decided']) expect(recorded).toContain(marker)
})
