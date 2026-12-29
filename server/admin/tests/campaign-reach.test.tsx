import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { CampaignReach } from '../src/pages/gameplay-activity'

const sample = {
  reporting: 6, supported: 4, setup: 1, started: 3, resumed: 2,
  first_order: 2, first_order_after_resume: 1,
}

test('campaign reach uses a common base even when starts exceed setup views', () => {
  const html = renderToStaticMarkup(<CampaignReach data={sample} mode="" />)
  for (const label of [
    '4 of 6 distinct installs reporting a launch or campaign map activity',
    'Share of 4 installs with discovery data', 'Saw campaign setup', '25.0%',
    'Started a new campaign', '75.0%', 'Resumed a campaign', '50.0%',
    'first order after starting', 'first order after resuming', 'Rows overlap',
    'cannot measure conversion', 'Older builds',
  ]) expect(html).toContain(label)
  expect(renderToStaticMarkup(<CampaignReach data={sample} mode="campaign" />))
    .toContain('reporting campaign map activity')
})

test('unavailable, legacy-only and empty periods have no discovery percentages', () => {
  const legacy = { ...sample, supported: 0, setup: 0, started: 0, resumed: 0,
    first_order: 0, first_order_after_resume: 0 }
  for (const [data, message] of [
    [undefined, 'unavailable'], [legacy, 'Older builds'],
    [{ ...legacy, reporting: 0 }, 'No discovery reports'],
  ] as const) {
    const html = renderToStaticMarkup(<CampaignReach data={data} mode="" />)
    expect(html).toContain(message)
    expect(html).not.toContain('%')
  }
})
