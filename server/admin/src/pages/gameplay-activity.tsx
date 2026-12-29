import { ChartCard } from '@/components/chart-card'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { formatNumber, formatPct } from '@/lib/format'
import type { CampaignDiscovery, CampaignStat, GameplayResponse, MetaResponse } from '@/lib/types'

type Labels = Record<string, string>
const campaignLabels: Labels = {
  historical: 'Historical starts',
  shuffled: 'Shuffled starts',
  resumed: 'Saves opened',
  end_turn: 'Turns ended',
  recruit: 'Armies recruited',
  fortify: 'Forts built with tribute',
  improve: 'Province upgrades',
  capture: 'Provinces captured directly',
  wonder_gained: 'Wonder sites taken',
  card_earned: 'Cards earned',
  card_bought: 'Cards bought',
  card_played: 'Cards played',
  attack: 'Real-time attacks resolved',
  defense: 'Real-time defenses resolved',
  auto_defense: 'Automatic defenses',
  won: 'Campaign victories',
  lost: 'Campaign defeats',
}

function Shares({ title, labels, counts, total }: {
  title: string
  labels: Labels
  counts: Record<string, number>
  total: number
}) {
  return (
    <section className="min-w-0 space-y-2.5">
      <h3 className="text-sm font-medium">{title}</h3>
      {total === 0 ? (
        <p className="text-muted-foreground text-xs">No reports for these filters.</p>
      ) : (
        <dl className="space-y-2.5">
          {Object.entries(labels).map(([key, label]) => {
            const n = counts[key] ?? 0
            const share = (100 * n) / total
            return (
              <div key={key} className="grid grid-cols-[1fr_auto] items-baseline gap-x-2 gap-y-1 text-xs">
                <dt>{label}</dt>
                <dd className="tabular-nums">
                  {formatNumber(n)}
                  <span className="text-muted-foreground inline-block w-16 text-right">{formatPct(share)}</span>
                </dd>
                <dd aria-hidden className="bg-muted col-span-2 h-1 overflow-hidden rounded-full">
                  <div className="h-full rounded-full bg-[var(--chart-1)]" style={{ width: share + '%' }} />
                </dd>
              </div>
            )
          })}
        </dl>
      )}
    </section>
  )
}

export function CampaignReach({ data, mode }: { data?: CampaignDiscovery, mode: string }) {
  if (!data) return <p className="text-muted-foreground text-xs">Campaign discovery unavailable.</p>
  if (!data.reporting) {
    return <p className="text-muted-foreground text-xs">No discovery reports for these filters.</p>
  }
  const { reporting, supported, ...counts } = data
  return (
    <section className="space-y-3">
      <h3 className="text-sm font-medium">Campaign discovery</h3>
      <p className="text-muted-foreground text-xs">
        {formatNumber(supported)} of {formatNumber(reporting)} distinct {reporting === 1 ? 'install' : 'installs'} reporting{' '}
        {mode === 'campaign' ? 'campaign map activity' : 'a launch or campaign map activity'} in this period
        sent discovery data. Older builds lack these measurements.
      </p>
      {supported > 0 && <>
        <Shares title={`Share of ${formatNumber(supported)} ${supported === 1 ? 'install' : 'installs'} with discovery data`}
          counts={counts} total={supported} labels={{
            setup: 'Saw campaign setup',
            started: 'Started a new campaign',
            first_order: 'Gave a first order after starting',
            resumed: 'Resumed a campaign',
            first_order_after_resume: 'Gave a first order after resuming',
          }} />
        <p className="text-muted-foreground text-xs">
          Rows overlap. Each counts an install once, even across saves or sessions. Reports may
          be missing or fall outside the period, so these shares cannot measure conversion.
          Orders include moving an army and committing an attack before the battle ends.
        </p>
      </>}
    </section>
  )
}

function CampaignTable({ rows }: { rows: CampaignStat[] }) {
  if (!rows.length) {
    return <p className="text-muted-foreground text-xs">No action breakdown available for these filters.</p>
  }
  const byAction = new Map(rows.map(row => [row.action, row]))
  return (
    <div className="space-y-3">
      <p className="text-muted-foreground text-xs">
        Action totals include older builds. Each row counts recorded actions and distinct installations.
        A player can reopen saves and finish a campaign more than once. Median turn shows when the action happened.
      </p>
      <div className="overflow-x-auto">
        <table className="w-full text-right text-xs tabular-nums">
          <thead className="text-muted-foreground">
            <tr>
              <th className="pb-2 text-left font-medium">Strategic action</th>
              <th className="px-2 pb-2 font-medium">Events</th>
              <th className="px-2 pb-2 font-medium">Installs</th>
              <th className="pb-2 font-medium">Median turn</th>
            </tr>
          </thead>
          <tbody>
            {Object.entries(campaignLabels).map(([key, label]) => {
              const row = byAction.get(key)
              return (
                <tr key={key} className="border-t">
                  <th scope="row" className="py-2 text-left font-normal">{label}</th>
                  <td className="px-2">{formatNumber(row?.events ?? 0)}</td>
                  <td className="px-2">{formatNumber(row?.installs ?? 0)}</td>
                  <td>{formatNumber(row?.median_turn)}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}

export function GameplayActivityCard({ data, ages, mode, loading, error }: {
  data?: GameplayResponse
  ages?: MetaResponse['ages']
  mode: string
  loading: boolean
  error?: string | null
}) {
  const a = data?.activity
  const ageLabels = Object.fromEntries(ages?.length
    ? ages.map(age => [age.order, age.name])
    : Object.keys({ ...a?.start_ages, ...a?.final_ages }).map(order => [order, 'Age ' + order]))
  const classic = Object.values(a?.classic_wins ?? {}).reduce((sum, n) => sum + n, 0)
  return (
    <ChartCard title="Gameplay activity" loading={loading} error={error}
      description="Usage reports from participating players. Each multiplayer match counts once across reporting players.">
      {a ? (
        <Tabs key={mode} defaultValue={mode === 'campaign' ? 'campaign' : 'features'}>
          <TabsList className="h-auto flex-wrap justify-start">
            <TabsTrigger value="features">Features</TabsTrigger>
            <TabsTrigger value="setup">Match rules</TabsTrigger>
            <TabsTrigger value="campaign">Conquest</TabsTrigger>
          </TabsList>
          <TabsContent value="features" className="space-y-5 pt-2">
            <p className="text-muted-foreground text-xs">
              {formatNumber(a.sampled)} of {formatNumber(a.matches)} non-tutorial matches reported observations.
              Shares use only those matches. A feature counts once if seen in a player’s game state,
              including a restored save. Brief activity can be missed.
            </p>
            <div className="grid gap-6 sm:grid-cols-2 xl:grid-cols-3">
              <Shares title="Economy & cities" counts={a.features} total={a.sampled} labels={{
                ruins: 'Ruins collected', shelter: 'Citizens sheltered by Town Bell',
                caravan: 'Active caravan route', merchant: 'Rare resource held',
              }} />
              <Shares title="Military" counts={a.features} total={a.sampled} labels={{
                signature: 'Early signature unit', modern_signature: 'Modern signature unit',
                aircraft: 'Squadron', silo: 'Completed missile silo',
                launch: 'Missile launched', nuclear_draw: 'Nuclear draw',
              }} />
              <Shares title="Library projects" counts={a.features} total={a.sampled} labels={{
                strategic_shield: 'Strategic Shield', world_federation: 'World Federation',
                global_prosperity: 'Global Prosperity', automation: 'Automation',
              }} />
            </div>
          </TabsContent>
          <TabsContent value="setup" className="space-y-5 pt-2">
            <p className="text-muted-foreground text-xs">
              {formatNumber(a.setups)} new skirmish and multiplayer games reported their settings.
              Classic outcomes use the {formatNumber(classic)} matches with a reported winning condition.
            </p>
            <div className="grid gap-6 sm:grid-cols-2 xl:grid-cols-3">
              <Shares title="Starting age" counts={a.start_ages} total={a.setups} labels={ageLabels} />
              <Shares title="Final age" counts={a.final_ages} total={a.setups} labels={ageLabels} />
              <div className="space-y-6">
                <Shares title="Starting resources" counts={a.stock} total={a.setups}
                  labels={{ standard: 'Standard', stocked: 'Stocked', rich: 'Rich' }} />
                <Shares title="Peace" counts={a.peace} total={a.setups}
                  labels={{ off: 'Off', five: '5 minutes', ten: '10 minutes' }} />
              </div>
              <Shares title="Economy" counts={a.economy} total={a.setups}
                labels={{ normal: 'Normal', fast: 'Fast' }} />
              <Shares title="How Classic was won" counts={a.classic_wins} total={classic}
                labels={{ capital: 'Last empire standing', territory: 'Territory', wonders: 'Wonders' }} />
            </div>
          </TabsContent>
          <TabsContent value="campaign" className="space-y-5 pt-2">
            <CampaignReach data={data.campaign_discovery} mode={mode} />
            <CampaignTable rows={data.campaign} />
          </TabsContent>
        </Tabs>
      ) : <p className="text-muted-foreground text-xs">No gameplay activity available.</p>}
    </ChartCard>
  )
}
