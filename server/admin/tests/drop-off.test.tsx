import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import type { PlayerOutcomes } from '../src/lib/types'
import { DropOffCard } from '../src/pages/drop-off'

const tutorial: PlayerOutcomes = {
  starts: 5, sampled: 2, decided: 0, resigned: 0, intentional: 1,
  part_complete: 1, fatal: 1, unexplained: 1, missing_end: 1, skipped: 1,
}

test('the gameplay card separates choices and shows coverage and rejection denominators', () => {
  const html = renderToStaticMarkup(<DropOffCard loading={false} data={{
    modes: { tutorial },
    placements: {
      lumber_camp: {
        attempts: 4, rejected: 3, affected: 1, reasons: { needs_resource: 2, occupied: 1 },
      },
      mine: { attempts: 1, rejected: 1, affected: 1, reasons: { outside_borders: 1 } },
    },
  }} />)
  for (const words of [
    'Chose to leave', 'Part finished → menu', 'Reported crash', 'Left, cause unknown',
    'No end report', '1 of 2 sampled tutorial starts (5 total)', '2 of 5 starts reported placement counts',
    'Lumber camp', '3 (75.0%)', 'No suitable resource (2)', 'Blocked site (1)', 'Mine',
    'Outside borders (1)',
  ]) expect(html).toContain(words)
})

test('older data and empty filters never imply a measured zero failure rate', () => {
  const html = renderToStaticMarkup(<DropOffCard loading={false} data={{
    modes: { tutorial: { ...tutorial, sampled: 0, skipped: 0 } }, placements: {},
  }} />)
  expect(html).toContain('has no samples')
  expect(html).not.toContain('0.0%')
  expect(html).not.toContain('Lumber camp')
  expect(renderToStaticMarkup(<DropOffCard loading={false} />)).toContain('Exit details unavailable')
  const empty = <DropOffCard loading={false} data={{ modes: {}, placements: {} }} />
  expect(renderToStaticMarkup(empty)).toContain('No match starts')
})
