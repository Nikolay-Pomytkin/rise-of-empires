import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import { areaY, barY, defineChart, lineY } from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { AlertCircle, RefreshCw } from 'lucide-react'
import { Link } from 'react-router-dom'
import { ChartCard } from '@/components/chart-card'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { getLive } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import { formatDuration, formatNumber } from '@/lib/format'
import type { LiveLobby, LiveResponse, LiveSeat, ServerSample } from '@/lib/types'
import { cn } from '@/lib/utils'
import { buildPresenceChart, OpenByMode, PLATFORMS } from './live-presence'

const CHART = {
  1: 'var(--chart-1)',
  2: 'var(--chart-2)',
  3: 'var(--chart-3)',
  4: 'var(--chart-4)',
  5: 'var(--chart-5)',
  6: 'var(--chart-6)',
  destructive: 'var(--destructive)',
} as const

type ServerMetric = 'connections' | 'lobbies'
const SERVER_SERIES = {
  connections: [
    { key: 'connections', label: 'Connections', color: CHART[1] },
    { key: 'sessions', label: 'Sessions', color: CHART[2] },
  ],
  lobbies: [
    { key: 'lobbies', label: 'Lobbies', color: CHART[3] },
    { key: 'live_matches', label: 'Matches', color: CHART[4] },
  ],
} as const

function formatClock(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleTimeString('en-US', {
    hour: '2-digit',
    minute: '2-digit',
  })
}

function utilizationPct(value: number, max: number): number {
  if (max <= 0) return 0
  return Math.min(100, Math.max(0, (value / max) * 100))
}

function utilizationTone(pct: number): string {
  if (pct >= 90) return 'bg-destructive'
  if (pct >= 70) return 'bg-amber-500'
  return 'bg-emerald-500'
}

function prettyKey(value: string): string {
  if (!value) return '—'
  return value
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase())
}

function PresenceCard({
  presence,
  loading,
}: {
  presence: LiveResponse['presence']
  loading: boolean
}) {
  return (
    <Card className="gap-2 py-4 sm:col-span-2 xl:col-span-1">
      <CardContent className="px-4">
        <div className="text-muted-foreground text-xs font-medium">Game Open Now</div>
        {loading ? (
          <div className="bg-muted mt-2 h-7 w-20 animate-pulse rounded-md" />
        ) : presence ? (
          <>
            <div className="mt-1 tabular-nums text-2xl font-semibold tracking-tight">
              {formatNumber(presence.total)}{' '}
              <span className="text-muted-foreground text-sm font-normal">
                {presence.total === 1 ? 'install' : 'installs'}
              </span>
            </div>
            <div className="text-muted-foreground mt-1 text-xs tabular-nums">
              Browser {formatNumber(presence.web)} · Desktop {formatNumber(presence.native)}
            </div>
            <div className="text-muted-foreground text-xs">
              Reported in the last {formatDuration(presence.expires_after_secs)}
            </div>
          </>
        ) : (
          <div className="text-muted-foreground mt-2 text-sm">Count unavailable</div>
        )}
      </CardContent>
    </Card>
  )
}

function CapacityCardWithBar({
  label,
  value,
  max,
  loading,
}: {
  label: string
  value: number | undefined
  max: number | undefined
  loading: boolean
}) {
  const current = value ?? 0
  const cap = max ?? 0
  const pct = utilizationPct(current, cap)

  return (
    <Card className="gap-2 py-4">
      <CardContent className="px-4">
        <div className="text-muted-foreground text-xs font-medium">{label}</div>
        {loading ? (
          <div className="bg-muted mt-2 h-7 w-20 animate-pulse rounded-md" />
        ) : (
          <div className="mt-1 tabular-nums text-2xl font-semibold tracking-tight">
            {formatNumber(current)}
            <span className="text-muted-foreground text-sm font-normal">
              {' '}
              / {formatNumber(cap)}
            </span>
          </div>
        )}
        <div className="text-muted-foreground mt-1 text-xs">
          {formatNumber(pct, { decimals: 0 })}% utilized
        </div>
        <div className="bg-muted mt-2 h-1.5 w-full overflow-hidden rounded-full">
          <div
            className={cn('h-full rounded-full transition-[width]', utilizationTone(pct))}
            style={{ width: `${pct}%` }}
          />
        </div>
      </CardContent>
    </Card>
  )
}

interface SeriesPoint {
  at: number
  value: number
  series: string
}

function buildConcurrencyChart(samples: ServerSample[], metric: ServerMetric) {
  const series = SERVER_SERIES[metric]
  const rows: SeriesPoint[] = samples.flatMap((sample) =>
    series.map((s) => ({
      at: sample.at,
      value: sample[s.key],
      series: s.label,
    })),
  )
  const colorOf = (name: string) =>
    series.find((s) => s.label === name)?.color ?? CHART[1]

  return defineChart({
    marks: [
      areaY(rows, {
        x: 'at',
        y: 'value',
        z: 'series',
        fill: (row) => colorOf(row.series),
        fillOpacity: 0.15,
      }),
      lineY(rows, {
        x: 'at',
        y: 'value',
        z: 'series',
        stroke: (row) => colorOf(row.series),
        strokeWidth: 2,
      }),
    ],
    scales: {
      x: {
        scale: scaleLinear,
        grid: false,
        axis: {
          ticks: {
            format: (value: string | number | Date) => {
              const n = typeof value === 'number' ? value : Number(value)
              return Number.isFinite(n) ? formatClock(n) : String(value)
            },
          },
          tickLabels: { thin: { minGap: 36, priority: 'ends' as const } },
        },
      },
      y: {
        scale: scaleLinear,
        nice: true,
        grid: true,
        axis: {
          ticks: {
            format: (value: string | number | Date) =>
              formatNumber(typeof value === 'number' ? value : Number(value), {
                compact: true,
              }),
          },
        },
      },
    },
    margin: { top: 12, right: 12, bottom: 28, left: 40 },
    tooltip,
  })
}

const COUNTER_SERIES = [
  { key: 'slow_ticks' as const, label: 'Slow ticks', color: CHART[3] },
  { key: 'panics' as const, label: 'Panics', color: CHART.destructive },
  { key: 'kicked_slow' as const, label: 'Slow-outbox', color: CHART[5] },
  { key: 'protocol_mismatches' as const, label: 'Protocol', color: CHART[4] },
  { key: 'rate_limited' as const, label: 'Rate-limited', color: CHART[6] },
  { key: 'mail_failures' as const, label: 'Mail', color: CHART[2] },
]

interface CounterDeltaPoint {
  at: number
  label: string
  delta: number
  tick: string
}

function sampleDeltas(samples: ServerSample[]): CounterDeltaPoint[] {
  const out: CounterDeltaPoint[] = []
  for (let i = 1; i < samples.length; i += 1) {
    const prev = samples[i - 1]
    const curr = samples[i]
    if (!prev || !curr) continue
    for (const series of COUNTER_SERIES) {
      const delta = Math.max(0, curr[series.key] - prev[series.key])
      if (delta <= 0) continue
      out.push({
        at: curr.at,
        label: series.label,
        delta,
        tick: formatClock(curr.at),
      })
    }
  }
  return out
}

function buildDeltaChart(rows: CounterDeltaPoint[]) {
  const ticks = [...new Set(rows.map((row) => row.tick))]
  const colorOf = (label: string) =>
    COUNTER_SERIES.find((s) => s.label === label)?.color ?? CHART[1]

  return defineChart({
    marks: [
      barY(rows, {
        x: 'tick',
        y: 'delta',
        z: 'label',
        fill: (row) => colorOf(row.label),
        inset: 1,
        radius: 2,
      }),
    ],
    scales: {
      x: {
        scale: () => scaleBand<string>().domain(ticks).padding(0.18),
        axis: {
          tickLabels: { thin: { minGap: 24, priority: 'ends' as const } },
        },
      },
      y: {
        scale: scaleLinear,
        nice: true,
        grid: true,
        axis: {
          ticks: {
            format: (value: string | number | Date) =>
              formatNumber(typeof value === 'number' ? value : Number(value), {
                compact: true,
              }),
          },
        },
      },
    },
    margin: { top: 8, right: 8, bottom: 28, left: 36 },
    tooltip,
  })
}

function SeatStatus({ seat }: { seat: LiveSeat }) {
  if (seat.gone) {
    return (
      <span className="text-muted-foreground inline-flex items-center gap-1.5">
        <span className="bg-muted-foreground/50 size-1.5 rounded-full" />
        Gone
      </span>
    )
  }
  if (!seat.connected) {
    return (
      <span className="inline-flex items-center gap-1.5 text-amber-700 dark:text-amber-400">
        <span className="size-1.5 rounded-full bg-amber-500" />
        {seat.dropped_secs != null
          ? `Dropped ${formatDuration(seat.dropped_secs)}`
          : 'Disconnected'}
      </span>
    )
  }
  return (
    <span className="inline-flex items-center gap-1.5 text-emerald-700 dark:text-emerald-400">
      <span className="size-1.5 rounded-full bg-emerald-500" />
      Connected
    </span>
  )
}

function LobbyCard({ lobby }: { lobby: LiveLobby }) {
  const inMatch = lobby.in_match && lobby.match_id
  const status = inMatch ? (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      <Badge variant="success">In Match</Badge>
      <span className="text-muted-foreground tabular-nums">
        {formatDuration(lobby.match_elapsed_secs)}
      </span>
      {lobby.match_id && (
        <Link
          to={`/matches/${lobby.match_id}`}
          className="font-medium underline-offset-4 hover:underline"
        >
          {lobby.match_id.slice(0, 8)}…
        </Link>
      )}
    </span>
  ) : (
    <Badge variant="secondary">Waiting</Badge>
  )

  return (
    <Card className="gap-3 py-4">
      <CardHeader className="px-4">
        <CardTitle className="flex flex-wrap items-center gap-2 text-sm">
          <Badge variant="outline" className="font-mono text-[11px]">
            {lobby.code}
          </Badge>
          <span className="truncate font-semibold">
            {lobby.name || 'Untitled lobby'}
          </span>
          <Badge variant={lobby.public ? 'success' : 'secondary'}>
            {lobby.public ? 'Public' : 'Private'}
          </Badge>
          <span className="ml-auto">{status}</span>
        </CardTitle>
      </CardHeader>
      <CardContent className="space-y-3 px-4">
        <div className="text-muted-foreground flex flex-wrap gap-x-3 gap-y-1 text-[11px]">
          <span>
            Map <span className="text-foreground">{prettyKey(lobby.map)}</span>
          </span>
          <span>
            Opening{' '}
            <span className="text-foreground">{prettyKey(lobby.opening)}</span>
          </span>
          <span>
            Victory{' '}
            <span className="text-foreground">{prettyKey(lobby.victory)}</span>
          </span>
          <span>
            Difficulty{' '}
            <span className="text-foreground">{prettyKey(lobby.difficulty)}</span>
          </span>
          <span>
            AI{' '}
            <span className="text-foreground tabular-nums">
              {formatNumber(lobby.ai_opponents)}
            </span>
          </span>
        </div>

        <div className="overflow-x-auto rounded-lg border">
          <table className="w-full text-left text-xs">
            <thead className="bg-muted/40 text-muted-foreground">
              <tr>
                <th className="px-2.5 py-1.5 font-medium">#</th>
                <th className="px-2.5 py-1.5 font-medium">Player</th>
                <th className="px-2.5 py-1.5 font-medium">Role</th>
                <th className="px-2.5 py-1.5 font-medium">Platform</th>
                <th className="px-2.5 py-1.5 font-medium">Empire / Leader</th>
                <th className="px-2.5 py-1.5 font-medium">Status</th>
              </tr>
            </thead>
            <tbody>
              {lobby.seats.length === 0 ? (
                <tr>
                  <td
                    colSpan={6}
                    className="text-muted-foreground px-2.5 py-4 text-center"
                  >
                    No seats filled.
                  </td>
                </tr>
              ) : (
                lobby.seats.map((seat) => (
                  <tr key={`${lobby.code}-${seat.player}`} className="border-t">
                    <td className="tabular-nums px-2.5 py-1.5">{seat.player}</td>
                    <td className="px-2.5 py-1.5 font-medium">
                      {seat.name || '—'}
                    </td>
                    <td className="px-2.5 py-1.5">
                      {seat.is_host ? (
                        <Badge variant="outline">Host</Badge>
                      ) : (
                        <span className="text-muted-foreground">Player</span>
                      )}
                    </td>
                    <td className="px-2.5 py-1.5">
                      <Badge variant="secondary">{prettyKey(seat.platform)}</Badge>
                    </td>
                    <td className="px-2.5 py-1.5">
                      {prettyKey(seat.empire)}
                      {seat.leader ? ` · ${prettyKey(seat.leader)}` : ''}
                    </td>
                    <td className="px-2.5 py-1.5">
                      <SeatStatus seat={seat} />
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </CardContent>
    </Card>
  )
}

function CounterCard({
  label,
  value,
  warn,
}: {
  label: string
  value: number
  warn?: boolean
}) {
  return (
    <Card
      className={cn(
        'gap-1 py-3',
        warn && value > 0 && 'border-destructive/40 bg-destructive/5',
      )}
    >
      <CardContent className="px-3">
        <div className="text-muted-foreground text-[11px] leading-snug">{label}</div>
        <div
          className={cn(
            'mt-1 tabular-nums text-xl font-semibold tracking-tight',
            warn && value > 0 && 'text-destructive',
          )}
        >
          {formatNumber(value)}
        </div>
      </CardContent>
    </Card>
  )
}

export function LivePage() {
  const { refreshNonce, triggerRefresh, isRefreshing } = useFilters()
  const [autoRefresh, setAutoRefresh] = React.useState(true)
  const [choice, setChoice] = React.useState<string>()

  const query = useQuery({
    queryKey: ['live', refreshNonce],
    queryFn: () => getLive(),
    refetchInterval: autoRefresh ? 5000 : false,
    staleTime: 0,
  })

  const data = query.data
  const loading = query.isPending
  const samples = data?.samples ?? []
  const deltas = React.useMemo(() => sampleDeltas(samples), [samples])

  const tabs = ([
    { key: 'open', label: 'Open installs · 24h', available: !!data?.presence_history },
    { key: 'daily', label: 'Daily peaks · 30d', available: !!data?.daily_peaks },
    { key: 'connections', label: 'Connections & Sessions', available: true },
    { key: 'lobbies', label: 'Lobbies & Matches', available: true },
  ] as const).filter((tab) => tab.available)
  const metric = tabs.find((tab) => tab.key === choice)?.key ?? tabs[0].key
  const daily = metric === 'daily'
  const peaks = daily ? data?.daily_peaks : data?.presence_history
  const showingPeaks = metric === 'open' || daily
  const legend = showingPeaks ? PLATFORMS : SERVER_SERIES[metric]
  // Five-second refreshes need only move the chart window once per bucket.
  const bucket = daily ? 86_400 : 300
  const windowEnd = Math.floor((data?.now ?? 0) / bucket) * bucket
  const concurrencyChart = React.useMemo(() => {
    if (showingPeaks) {
      if (!peaks?.length) return null
      return (
        <Chart
          definition={buildPresenceChart(peaks, daily, windowEnd)}
          height={260}
          ariaLabel={daily
            ? 'Daily peak open installs over 30 UTC days'
            : 'Open installs over the last 24 hours'}
        />
      )
    }
    if (!samples.length) return null
    return (
      <Chart
        definition={buildConcurrencyChart(samples, metric)}
        height={260}
        ariaLabel="Historical concurrency"
      />
    )
  }, [samples, metric, peaks, daily, windowEnd, showingPeaks])

  const deltaDef = React.useMemo(() => {
    if (deltas.length === 0) return null
    const last = deltas.slice(-Math.min(deltas.length, 72))
    return buildDeltaChart(last)
  }, [deltas])

  const errorMessage =
    query.error instanceof Error
      ? query.error.message
      : query.isError
        ? 'Failed to load live ops.'
        : null

  const counters = data?.counters

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Live Ops</h1>
          <p className="text-muted-foreground text-xs">
            Game Open Now estimates unique reporting installs, including menus,
            matches, background tabs and minimized windows. Live Ops shows server-wide counts regardless of filters.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant="secondary" className="tabular-nums font-normal">
            Up {formatDuration(data?.uptime_secs)}
          </Badge>
          <label className="flex items-center gap-2 text-xs">
            <Switch
              checked={autoRefresh}
              onCheckedChange={setAutoRefresh}
              aria-label="Auto-refresh every 5 seconds"
            />
            Auto-refresh (5s)
          </label>
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              triggerRefresh()
              void query.refetch()
            }}
            disabled={isRefreshing || query.isFetching}
          >
            <RefreshCw
              className={cn(
                'size-3.5',
                (isRefreshing || query.isFetching) && 'animate-spin',
              )}
            />
            Refresh
          </Button>
        </div>
      </div>

      {errorMessage && !data && (
        <Alert variant="destructive">
          <AlertCircle />
          <AlertTitle>Couldn&apos;t load live ops</AlertTitle>
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      )}

      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
        <PresenceCard
          presence={query.isError ? undefined : data?.presence}
          loading={loading}
        />
        <CapacityCardWithBar
          label="Connections"
          value={data?.counts.connections}
          max={data?.counts.max_connections}
          loading={loading}
        />
        <CapacityCardWithBar
          label="Sessions"
          value={data?.counts.sessions}
          max={data?.counts.max_connections}
          loading={loading}
        />
        <CapacityCardWithBar
          label="Open Lobbies"
          value={data?.counts.lobbies}
          max={data?.counts.max_lobbies}
          loading={loading}
        />
        <CapacityCardWithBar
          label="Running Matches"
          value={data?.counts.live_matches}
          max={data?.counts.max_matches}
          loading={loading}
        />
      </div>

      {data && !query.isError && <OpenByMode data={data} />}

      <ChartCard
        title={
          <div className="flex flex-wrap items-center justify-between gap-2">
            Historical concurrency
            <Tabs className="max-w-full" value={metric} onValueChange={setChoice}>
              <TabsList aria-label="Historical concurrency" className="flex h-auto max-w-full flex-wrap">
                {tabs.map((tab) => (
                  <TabsTrigger key={tab.key} value={tab.key}>{tab.label}</TabsTrigger>
                ))}
              </TabsList>
            </Tabs>
          </div>
        }
        description={
          showingPeaks
            ? daily
              ? 'Most installs open at once each UTC day, including today. Bars show the platform split at the peak.'
              : 'Most installs open at once in each 5-minute interval. Bars show the platform split at the peak. Times in UTC.'
            : '5-minute server samples. Toggle the series pair to compare load.'
        }
        loading={loading}
        empty={!loading && !concurrencyChart}
        emptyMessage={showingPeaks ? 'No open-game samples recorded yet.' : 'No server samples have been recorded yet.'}
        error={data ? null : errorMessage}
        skeletonHeight={260}
      >
        {concurrencyChart && (
          <div className="min-w-0 space-y-2">
            <div className="text-muted-foreground flex flex-wrap gap-3 text-[11px]">
              {legend.map(({ color, label }) => (
                <span key={label} className="inline-flex items-center gap-1.5">
                  <span className="size-2 rounded-full" style={{ background: color }} />
                  {label}
                </span>
              ))}
              {showingPeaks && <span>Dots show zero. Gaps have no samples.</span>}
            </div>
            {concurrencyChart}
          </div>
        )}
      </ChartCard>

      <section className="space-y-3">
        <div>
          <h2 className="text-sm font-semibold tracking-tight">
            Active Lobbies &amp; Running Matches
          </h2>
          <p className="text-muted-foreground text-xs">
            {formatNumber(data?.lobbies.length ?? 0)} open{' '}
            {(data?.lobbies.length ?? 0) === 1 ? 'lobby' : 'lobbies'} right now.
          </p>
        </div>
        {loading ? (
          <div className="grid gap-3 lg:grid-cols-2">
            <div className="bg-muted/40 h-40 animate-pulse rounded-xl border" />
            <div className="bg-muted/40 h-40 animate-pulse rounded-xl border" />
          </div>
        ) : (data?.lobbies.length ?? 0) === 0 ? (
          <ChartCard
            title="Lobbies"
            empty
            emptyMessage="No open lobbies right now."
          >
            <div />
          </ChartCard>
        ) : (
          <div className="grid gap-3 xl:grid-cols-2">
            {data?.lobbies.map((lobby) => (
              <LobbyCard key={lobby.code} lobby={lobby} />
            ))}
          </div>
        )}
      </section>

      <section className="space-y-3">
        <h2 className="text-sm font-semibold tracking-tight">
          Server runtime counters
        </h2>
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-5 xl:grid-cols-9">
          <CounterCard label="Slow Ticks (>1s behind)" value={counters?.slow_ticks ?? 0} />
          <CounterCard
            label="Match Panics"
            value={counters?.match_panics ?? 0}
            warn
          />
          <CounterCard label="Slow-Outbox Kicks" value={counters?.kicked_slow ?? 0} />
          <CounterCard
            label="Protocol Mismatches"
            value={counters?.protocol_mismatches ?? 0}
          />
          <CounterCard
            label="Rate-Limited Events"
            value={counters?.rate_limited_events ?? 0}
          />
          <CounterCard
            label="Rate-Limited API"
            value={counters?.rate_limited_api ?? 0}
          />
          <CounterCard
            label="Rate-Limited Auth"
            value={counters?.rate_limited_auth ?? 0}
          />
          <CounterCard label="Mail Failures" value={counters?.mail_failures ?? 0} />
          <CounterCard
            label="Dropped Match Records"
            value={counters?.dropped_records ?? 0}
            warn
          />
        </div>

        <ChartCard
          title="Counter deltas"
          description="New events between consecutive 5-minute samples."
          loading={loading}
          empty={!loading && deltas.length === 0}
          emptyMessage="No counter deltas in the current sample window."
          skeletonHeight={200}
        >
          {deltaDef && (
            <div className="min-w-0">
              <Chart
                definition={deltaDef}
                height={200}
                ariaLabel="Runtime counter deltas"
              />
            </div>
          )}
        </ChartCard>
      </section>
    </div>
  )
}

export default LivePage
