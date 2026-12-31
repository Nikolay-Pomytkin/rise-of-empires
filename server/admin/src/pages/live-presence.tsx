import { barY, defineChart, dot } from '@tanstack/charts'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { Card, CardContent } from '@/components/ui/card'
import { formatNumber } from '@/lib/format'
import type { LiveResponse, PresencePeak } from '@/lib/types'

const DAY = 86_400
const clock = new Intl.DateTimeFormat('en-GB', {
  hour: '2-digit', minute: '2-digit', timeZone: 'UTC',
})
const date = new Intl.DateTimeFormat('en-US', {
  month: 'short', day: 'numeric', timeZone: 'UTC',
})

const MODES = [
  ['menu', 'Menu'],
  ['tutorial', 'Tutorial'],
  ['campaign', 'Campaign'],
  ['single_player', 'Single-player'],
  ['multiplayer', 'Multiplayer'],
  ['replay', 'Replay'],
  ['unknown', 'Unreported'],
] as const

export function OpenByMode({ data }: { data: LiveResponse }) {
  const modes = data.presence?.modes
  const peak = data.daily_peaks?.find((p) => Math.floor(p.at / DAY) === Math.floor(data.now / DAY))
  if (!modes && !peak) return null
  return (
    <Card className="py-3">
      <CardContent className="px-4">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          {modes && <h2 className="font-medium">Open now by mode</h2>}
          {data.daily_peaks && (
            <span className="text-muted-foreground tabular-nums">
              Today’s peak{' '}
              <strong className="text-foreground">{formatNumber(peak?.total)}</strong>
              {peak && ` at ${clock.format(peak.at * 1000)} UTC`}
            </span>
          )}
        </div>
        {modes && (
          <dl className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-4 lg:grid-cols-7">
            {MODES.map(([key, label]) => (
              <div key={key}>
                <dt className="text-muted-foreground text-xs">{label}</dt>
                <dd className="text-lg font-semibold tabular-nums">{formatNumber(modes[key])}</dd>
              </div>
            ))}
          </dl>
        )}
      </CardContent>
    </Card>
  )
}

export const PLATFORMS = [
  { label: 'Browser', color: 'var(--chart-1)' },
  { label: 'Desktop', color: 'var(--chart-2)' },
]

export function buildPresenceChart(peaks: PresencePeak[], daily: boolean, now: number) {
  // Keep the time axis fixed, even for a partial first day or a gap in sampling.
  const span = daily ? DAY : 300
  const slots = daily ? 30 : 288
  const end = Math.floor(now / span)
  const domain = Array.from({ length: slots }, (_, i) => end - slots + 1 + i)
  const x = (p: PresencePeak) => Math.floor(p.at / span)
  const max = Math.max(1, ...peaks.map((p) => p.total))
  return defineChart({
    marks: [
      barY(peaks.filter((p) => p.web > 0), {
        x, y1: 0, y2: 'web', fill: PLATFORMS[0].color,
      }),
      barY(peaks.filter((p) => p.native > 0), {
        x, y1: 'web', y2: 'total', fill: PLATFORMS[1].color,
      }),
      // A measured zero deserves a mark. Missing observations have none.
      dot(peaks.filter((p) => p.total === 0), {
        x, y: 'total', fill: 'var(--muted-foreground)', r: daily ? 2.5 : 1.5,
      }),
    ],
    scales: {
      x: {
        scale: scaleBand<number>().domain(domain).padding(daily ? 0.18 : 0.05),
        grid: false,
        axis: {
          ticks: {
            format: (value) => (daily ? date : clock).format(Number(value) * span * 1000),
          },
          tickLabels: { thin: { minGap: 28, priority: 'ends' as const } },
        },
      },
      y: {
        scale: scaleLinear().domain([0, max]),
        nice: true,
        grid: true,
        axis: {
          ticks: {
            count: Math.min(max, 5),
            format: (value) => formatNumber(Number(value), { compact: true }),
          },
        },
      },
    },
    margin: { top: 12, right: 23, bottom: 28, left: 40 },
    tooltip: {
      use: tooltip,
      format: (point) => {
        const p = point.datum as PresencePeak
        const at = p.at * 1000
        return `${date.format(at)}, ${clock.format(at)} UTC · ${formatNumber(p.total)} open · Browser ${formatNumber(p.web)} · Desktop ${formatNumber(p.native)}`
      },
    },
  })
}
