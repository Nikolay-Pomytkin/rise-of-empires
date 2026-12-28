import { ChartCard } from '@/components/chart-card'
import {
  Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
} from '@/components/ui/table'
import { formatNumber, formatPct } from '@/lib/format'
import type { DropOff, PlayerOutcomes } from '@/lib/types'

const modes: Record<string, string> = {
  quick_battle: 'Quick Battle',
  custom: 'Custom skirmish',
  skirmish: 'Skirmish (setup unknown)',
  tutorial: 'Tutorial',
  campaign: 'Conquest battle',
  multiplayer: 'Multiplayer',
  loaded: 'Saved match',
  unknown: 'Unknown mode',
}

const outcomes = {
  starts: 'Starts',
  sampled: 'Sampled',
  decided: 'Won, lost or drew',
  resigned: 'Resigned',
  intentional: 'Chose to leave',
  part_complete: 'Part finished → menu',
  fatal: 'Reported crash',
  unexplained: 'Left, cause unknown',
  missing_end: 'No end report',
} satisfies Partial<Record<keyof PlayerOutcomes, string>>

const reasons: Record<string, string> = {
  occupied: 'Blocked site',
  needs_resource: 'No suitable resource',
  outside_city: 'Outside city',
  outside_borders: 'Outside borders',
  terrain: 'Terrain or map edge',
  requirements: 'Requirements or limits',
  cost: 'Cannot afford',
  queue_full: 'Order queue full',
  wall: 'Invalid wall',
}

function Placements({ data, samples, starts }: { data: DropOff; samples: number; starts: number }) {
  const groups = { lumber_camp: 'Lumber camp', mine: 'Mine', other: 'Other buildings' }
  return (
    <section className="space-y-2">
      <h3 className="text-sm font-medium">Building placement</h3>
      <p className="text-muted-foreground text-xs">
        {formatNumber(samples)} of {formatNumber(starts)} starts reported placement counts.
        {samples > 0 && ' Attempts include orders issued and clicks rejected by the client. Issued orders can still fail during play.'}
      </p>
      {samples > 0 && (
        <Table aria-label="Placement attempts" className="text-xs tabular-nums">
          <TableHeader>
            <TableRow>
              <TableHead>Building</TableHead>
              <TableHead className="text-right">Attempts</TableHead>
              <TableHead className="text-right">Rejected</TableHead>
              <TableHead className="text-right">Starts with rejections</TableHead>
              <TableHead>Reasons</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {Object.entries(groups).map(([key, label]) => {
              const row = data.placements[key]
              const breakdown = Object.entries(row?.reasons ?? {})
                .sort((a, b) => b[1] - a[1])
                .map(([reason, count]) => `${reasons[reason] ?? reason} (${formatNumber(count)})`)
              return (
                <TableRow key={key}>
                  <th scope="row" className="px-3 text-left font-medium whitespace-nowrap">{label}</th>
                  <TableCell className="text-right">{formatNumber(row?.attempts ?? 0)}</TableCell>
                  <TableCell className="text-right">
                    {row?.attempts ? `${formatNumber(row.rejected)} (${formatPct(100 * row.rejected / row.attempts)})` : '—'}
                  </TableCell>
                  <TableCell className="text-right">{formatNumber(row?.affected ?? 0)}</TableCell>
                  <TableCell className="min-w-48 whitespace-normal">{breakdown.join(' · ') || '—'}</TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      )}
      {samples > 0 && (
        <p className="text-muted-foreground text-xs">
          Counts run through the last sample, capped at 255 per outcome per building group per start. A first rejection triggers an early sample, so games with rejections can be overrepresented.
        </p>
      )}
    </section>
  )
}

export function DropOffCard({ data, loading, error }: {
  data?: DropOff
  loading: boolean
  error?: string | null
}) {
  const rows = Object.entries(data?.modes ?? {})
  const starts = rows.reduce((n, [, row]) => n + row.starts, 0)
  const samples = rows.reduce((n, [, row]) => n + row.sampled, 0)
  const tutorial = data?.modes.tutorial
  return (
    <ChartCard title="Match exits & building placement" loading={loading} error={error}
      description="One outcome per reporting player who started a match in this period. Each multiplayer participant counts separately."
      empty={!starts} emptyMessage={data ? 'No match starts reported for these filters.' : 'Exit details unavailable on this server.'}>
      <div className="space-y-5">
        <div className="space-y-2">
          <Table aria-label="Match outcomes by player start" className="text-xs tabular-nums">
            <TableHeader>
              <TableRow>
                <TableHead>Mode</TableHead>
                {Object.entries(outcomes).map(([key, label]) => (
                  <TableHead key={key} className="text-right">{label}</TableHead>
                ))}
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map(([mode, row]) => (
                <TableRow key={mode}>
                  <th scope="row" className="px-3 text-left font-medium whitespace-nowrap">{modes[mode] ?? mode}</th>
                  {(Object.keys(outcomes) as (keyof typeof outcomes)[]).map(key => (
                    <TableCell className="text-right" key={key}>{formatNumber(row[key])}</TableCell>
                  ))}
                </TableRow>
              ))}
            </TableBody>
          </Table>
          <p className="text-muted-foreground text-xs leading-relaxed">
            Choosing the menu, exiting to desktop or loading another match counts as leaving.
            Reported crashes need a linked panic, fatal page error or graphics failure.
            Sampled starts have interaction counts. Older exits can have an unknown cause. A missing end can mean play continues, the page closed or a report was lost.
          </p>
        </div>
        {tutorial && (
          <p className="text-xs">
            <strong>Skip tutorial</strong>{' '}
            {tutorial.sampled
              ? `was chosen in ${formatNumber(tutorial.skipped)} of ${formatNumber(tutorial.sampled)} sampled tutorial starts (${formatNumber(tutorial.starts)} total).`
              : 'has no samples for these starts.'}
            {' '}Skipping keeps the match running. Finishing a part and choosing Main menu counts separately.
          </p>
        )}
        {data && <Placements data={data} samples={samples} starts={starts} />}
      </div>
    </ChartCard>
  )
}
