import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import type { ColumnDef } from '@tanstack/react-table'
import { areaY, defineChart, lineY, ruleX, text } from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { scalePoint } from '@tanstack/charts/scales/point'
import { tooltip } from '@tanstack/charts/tooltip'
import {
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  Info,
} from 'lucide-react'
import { Link } from 'react-router-dom'
import { ChartCard } from '@/components/chart-card'
import { DataTable } from '@/components/data-table'
import { KpiCard } from '@/components/kpi-card'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent } from '@/components/ui/card'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { getMeta, getOverview } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatHours,
  formatNumber,
  formatPct,
  formatRelativeTime,
} from '@/lib/format'
import type {
  AlertItem,
  KpiMetric,
  OverviewDay,
  OverviewResponse,
} from '@/lib/types'
import { cn } from '@/lib/utils'

const CHART = {
  1: 'var(--chart-1)',
  2: 'var(--chart-2)',
  3: 'var(--chart-3)',
  muted: 'var(--muted-foreground)',
} as const

type TrendMetric = 'players' | 'new' | 'matches' | 'hours'

const TREND_TABS: { value: TrendMetric; label: string }[] = [
  { value: 'players', label: 'Players & 7d Avg' },
  { value: 'new', label: 'New vs Returning' },
  { value: 'matches', label: 'Matches' },
  { value: 'hours', label: 'Hours' },
]

function isTrendMetric(value: string): value is TrendMetric {
  return TREND_TABS.some((tab) => tab.value === value)
}

function kpiValue(metric: KpiMetric | undefined): number | null {
  return metric?.value ?? null
}

function formatDayLabel(day: string): string {
  const ms = Date.parse(`${day}T00:00:00Z`)
  if (!Number.isFinite(ms)) return day
  return new Intl.DateTimeFormat('en-US', {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  }).format(new Date(ms))
}

function alertVariant(
  severity: AlertItem['severity'],
): 'default' | 'warning' | 'destructive' {
  if (severity === 'error') return 'destructive'
  if (severity === 'warn') return 'warning'
  return 'default'
}

function AlertIcon({ severity }: { severity: AlertItem['severity'] }) {
  if (severity === 'error') return <AlertCircle />
  if (severity === 'warn') return <AlertTriangle />
  return <Info />
}

function isExternalHref(href: string): boolean {
  return /^(https?:)?\/\//i.test(href) || href.startsWith('mailto:')
}

const dayColumns: ColumnDef<OverviewDay, unknown>[] = [
  {
    accessorKey: 'day',
    header: 'Day',
    cell: ({ row }) => (
      <span className="font-medium">{formatDayLabel(row.original.day)}</span>
    ),
  },
  {
    accessorKey: 'players',
    header: 'Active Players',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'new_players',
    header: 'New Players',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'sessions',
    header: 'Sessions',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'matches',
    header: 'Matches',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'hours',
    header: 'Hours Played',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatHours(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'dau_7d_avg',
    header: '7d Avg DAU',
    cell: ({ getValue }) => (
      <span className="tabular-nums">
        {formatNumber(getValue<number>(), { decimals: 1 })}
      </span>
    ),
  },
]

function ProgressBar({
  value,
  max,
  className,
}: {
  value: number
  max: number
  className?: string
}) {
  const pct = max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0
  return (
    <div
      className={cn(
        'bg-muted mt-2 h-1.5 w-full overflow-hidden rounded-full',
        className,
      )}
    >
      <div
        className="bg-chart-1 h-full rounded-full transition-[width]"
        style={{ width: `${pct}%` }}
      />
    </div>
  )
}

function LiveStrip({ data }: { data: OverviewResponse }) {
  const live = data.live_summary
  const items = [
    { label: 'Connections', value: formatNumber(live.connections) },
    { label: 'Open Lobbies', value: formatNumber(live.lobbies) },
    { label: 'Live Matches', value: formatNumber(live.live_matches) },
    { label: 'Server Uptime', value: formatDuration(live.uptime_secs) },
  ]

  return (
    <div className="bg-card flex flex-wrap items-center gap-x-4 gap-y-2 rounded-xl border px-3 py-2.5 text-xs shadow-xs">
      <span className="flex items-center gap-1.5 font-medium">
        <span className="relative flex size-2">
          <span className="absolute inline-flex size-full animate-ping rounded-full bg-emerald-400 opacity-75" />
          <span className="relative inline-flex size-2 rounded-full bg-emerald-500" />
        </span>
        Live
      </span>
      {items.map((item) => (
        <span key={item.label} className="flex items-center gap-1.5">
          <span className="text-muted-foreground">{item.label}</span>
          <span className="tabular-nums font-medium">{item.value}</span>
        </span>
      ))}
      <Badge variant="secondary" className="tabular-nums font-normal">
        {data.cached ? 'Cached' : 'Generated'} ·{' '}
        {formatRelativeTime(data.generated_at)}
      </Badge>
      <Link
        to="/live"
        className="text-foreground ml-auto inline-flex items-center gap-1 text-xs font-medium hover:underline"
      >
        Live Ops -&gt;
        <ArrowRight className="size-3.5" />
      </Link>
    </div>
  )
}

function HealthAlerts({ alerts }: { alerts: AlertItem[] }) {
  if (alerts.length === 0) return null

  return (
    <div className="space-y-2">
      {alerts.map((alert, index) => (
        <Alert key={`${alert.title}-${index}`} variant={alertVariant(alert.severity)}>
          <AlertIcon severity={alert.severity} />
          <AlertTitle>{alert.title}</AlertTitle>
          <AlertDescription className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span>{alert.detail}</span>
            {alert.link ? (
              isExternalHref(alert.link) ? (
                <a
                  href={alert.link}
                  className="inline-flex items-center gap-1 font-medium underline-offset-4 hover:underline"
                  target="_blank"
                  rel="noreferrer"
                >
                  Open
                  <ArrowRight className="size-3" />
                </a>
              ) : (
                <Link
                  to={alert.link}
                  className="inline-flex items-center gap-1 font-medium underline-offset-4 hover:underline"
                >
                  Open
                  <ArrowRight className="size-3" />
                </Link>
              )
            ) : null}
          </AlertDescription>
        </Alert>
      ))}
    </div>
  )
}

interface TrendPoint {
  day: string
  value: number
  series: string
}

interface MarkerPoint {
  day: string
  version: string
  y: number
}

function buildTrendChart(
  days: OverviewDay[],
  markers: MarkerPoint[],
  metric: TrendMetric,
) {
  const dayDomain = days.map((d) => d.day)
  const xScale = {
    scale: () => scalePoint<string>().domain(dayDomain).padding(0.12),
    axis: {
      ticks: {
        format: (value: string | number | Date) => formatDayLabel(String(value)),
      },
      tickLabels: {
        thin: { minGap: 28, priority: 'ends' as const },
      },
    },
    grid: false,
  }
  const yScale = {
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
  }

  const markerMarks =
    markers.length > 0
      ? [
          ruleX(markers, {
            x: 'day',
            stroke: CHART.muted,
            strokeOpacity: 0.45,
            strokeDasharray: '3 4',
          }),
          text(markers, {
            x: 'day',
            y: 'y',
            text: 'version',
            fill: CHART.muted,
            fontSize: 10,
            dy: -8,
            anchor: 'middle' as const,
          }),
        ]
      : []

  if (metric === 'players') {
    const players: TrendPoint[] = days.map((d) => ({
      day: d.day,
      value: d.players,
      series: 'Players',
    }))
    const avg: TrendPoint[] = days.map((d) => ({
      day: d.day,
      value: d.dau_7d_avg,
      series: '7d avg',
    }))
    return defineChart({
      marks: [
        areaY(players, {
          x: 'day',
          y: 'value',
          fill: CHART[1],
          fillOpacity: 0.15,
        }),
        lineY(players, {
          x: 'day',
          y: 'value',
          stroke: CHART[1],
          strokeWidth: 2,
        }),
        lineY(avg, {
          x: 'day',
          y: 'value',
          stroke: CHART[3],
          strokeWidth: 1.6,
          strokeDasharray: '5 4',
        }),
        ...markerMarks,
      ],
      scales: { x: xScale, y: yScale },
      margin: { top: 22, right: 12, bottom: 28, left: 44 },
      tooltip,
    })
  }

  if (metric === 'new') {
    const rows: TrendPoint[] = days.flatMap((d) => [
      { day: d.day, value: d.new_players, series: 'New' },
      {
        day: d.day,
        value: Math.max(0, d.players - d.new_players),
        series: 'Returning',
      },
    ])
    return defineChart({
      marks: [
        areaY(rows, {
          x: 'day',
          y: 'value',
          z: 'series',
          fill: (row) => (row.series === 'New' ? CHART[2] : CHART[1]),
          fillOpacity: 0.15,
        }),
        lineY(rows, {
          x: 'day',
          y: 'value',
          z: 'series',
          stroke: (row) => (row.series === 'New' ? CHART[2] : CHART[1]),
          strokeWidth: 2,
        }),
        ...markerMarks,
      ],
      scales: { x: xScale, y: yScale },
      margin: { top: 22, right: 12, bottom: 28, left: 44 },
      tooltip,
    })
  }

  const rows: TrendPoint[] = days.map((d) => ({
    day: d.day,
    value: metric === 'matches' ? d.matches : d.hours,
    series: metric === 'matches' ? 'Matches' : 'Hours',
  }))
  const color = metric === 'matches' ? CHART[3] : CHART[2]

  return defineChart({
    marks: [
      areaY(rows, {
        x: 'day',
        y: 'value',
        fill: color,
        fillOpacity: 0.15,
      }),
      lineY(rows, {
        x: 'day',
        y: 'value',
        stroke: color,
        strokeWidth: 2,
      }),
      ...markerMarks,
    ],
    scales: { x: xScale, y: yScale },
    margin: { top: 22, right: 12, bottom: 28, left: 44 },
    tooltip,
  })
}

function TrendLegend({ metric }: { metric: TrendMetric }) {
  const items: { color: string; label: string; dashed?: boolean }[] =
    metric === 'players'
      ? [
          { color: CHART[1], label: 'Active players' },
          { color: CHART[3], label: '7d avg DAU', dashed: true },
        ]
      : metric === 'new'
        ? [
            { color: CHART[2], label: 'New' },
            { color: CHART[1], label: 'Returning' },
          ]
        : metric === 'matches'
          ? [{ color: CHART[1], label: 'Matches started' }]
          : [{ color: CHART[2], label: 'Hours played' }]

  return (
    <div className="text-muted-foreground flex flex-wrap items-center gap-3 text-[11px]">
      {items.map((item) => (
        <span key={item.label} className="inline-flex items-center gap-1.5">
          <span
            className="h-0.5 w-4 rounded-full"
            style={{
              background: item.dashed ? 'transparent' : item.color,
              boxShadow: item.dashed
                ? `0 0 0 0.5px ${item.color}`
                : undefined,
              backgroundImage: item.dashed
                ? `repeating-linear-gradient(90deg, ${item.color} 0 6px, transparent 6px 10px)`
                : undefined,
            }}
          />
          {item.label}
        </span>
      ))}
      <span>Vertical lines mark first-seen game versions.</span>
    </div>
  )
}

export function OverviewPage() {
  const { filters, refreshNonce } = useFilters()
  const [metric, setMetric] = React.useState<TrendMetric>('players')

  const overviewQuery = useQuery({
    queryKey: ['overview', filters, refreshNonce],
    queryFn: () => getOverview(filters),
  })

  const metaQuery = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
  })

  const data = overviewQuery.data
  const meta = metaQuery.data
  const loading = overviewQuery.isPending
  const days = data?.by_day ?? []

  const storageBytes = React.useMemo(() => {
    if (!meta?.storage.tables.length) return 0
    return meta.storage.tables.reduce((sum, table) => sum + table.bytes, 0)
  }, [meta])

  const trendDefinition = React.useMemo(() => {
    if (days.length === 0) return null
    const yMax = Math.max(
      1,
      ...days.map((d) => {
        if (metric === 'players') return Math.max(d.players, d.dau_7d_avg)
        if (metric === 'new') return Math.max(d.players, d.new_players)
        if (metric === 'matches') return d.matches
        return d.hours
      }),
    )
    const daySet = new Set(days.map((d) => d.day))
    const markers: MarkerPoint[] = (data?.version_markers ?? [])
      .filter((marker) => daySet.has(marker.first_day))
      .map((marker) => ({
        day: marker.first_day,
        version: marker.version,
        y: yMax,
      }))
    return buildTrendChart(days, markers, metric)
  }, [days, data?.version_markers, metric])

  const errorMessage =
    overviewQuery.error instanceof Error
      ? overviewQuery.error.message
      : overviewQuery.isError
        ? 'Failed to load overview.'
        : null

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-2">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Overview</h1>
          <p className="text-muted-foreground text-xs">
            Headline KPIs, daily activity trends, release markers, and active
            alerts.
          </p>
        </div>
        {data && (
          <p className="text-muted-foreground tabular-nums text-[11px]">
            {formatDateTime(data.generated_at)}
          </p>
        )}
      </div>

      {errorMessage && !data && (
        <Alert variant="destructive">
          <AlertCircle />
          <AlertTitle>Couldn&apos;t load overview</AlertTitle>
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      )}

      {data ? <LiveStrip data={data} /> : loading ? (
        <div className="bg-muted/40 h-10 animate-pulse rounded-xl border" />
      ) : null}

      {data && data.alerts.length > 0 && <HealthAlerts alerts={data.alerts} />}

      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
        <KpiCard
          label="Active Players"
          value={formatNumber(kpiValue(data?.kpis.players))}
          deltaPct={data?.kpis.players.delta_pct}
          subtitle={`${formatNumber(kpiValue(data?.kpis.new_players))} new`}
          sparkline={days.map((d) => d.players)}
          sparklineColor={CHART[1]}
          loading={loading}
        />
        <KpiCard
          label="Sessions"
          value={formatNumber(kpiValue(data?.kpis.sessions))}
          deltaPct={data?.kpis.sessions.delta_pct}
          sparkline={days.map((d) => d.sessions)}
          sparklineColor={CHART[2]}
          loading={loading}
        />
        <KpiCard
          label="Matches Started"
          value={formatNumber(kpiValue(data?.kpis.matches_started))}
          deltaPct={data?.kpis.matches_started.delta_pct}
          subtitle={`${formatNumber(kpiValue(data?.kpis.matches_finished))} finished`}
          sparkline={days.map((d) => d.matches)}
          sparklineColor={CHART[3]}
          loading={loading}
        />
        <KpiCard
          label="Hours Played"
          value={formatHours(kpiValue(data?.kpis.hours_played))}
          deltaPct={data?.kpis.hours_played.delta_pct}
          sparkline={days.map((d) => d.hours)}
          sparklineColor={CHART[2]}
          loading={loading}
        />
        <KpiCard
          label="D1 / D7 Retention"
          value={formatPct(kpiValue(data?.kpis.d1_retention_pct))}
          deltaPct={data?.kpis.d1_retention_pct.delta_pct}
          subtitle={`D7: ${formatPct(kpiValue(data?.kpis.d7_retention_pct))}`}
          loading={loading}
        />
        <KpiCard
          label="Median FPS"
          value={formatNumber(kpiValue(data?.kpis.median_fps), { decimals: 1 })}
          deltaPct={data?.kpis.median_fps.delta_pct}
          subtitle={`${formatPct(kpiValue(data?.kpis.slow_fps_pct))} < 30 fps`}
          loading={loading}
        />
      </div>

      <div className="grid gap-3 sm:grid-cols-3">
        <Card className="gap-2 py-4">
          <CardContent className="px-4">
            <div className="text-muted-foreground text-xs font-medium">
              Total Accounts
            </div>
            <div className="mt-1 tabular-nums text-2xl font-semibold tracking-tight">
              {formatNumber(data?.kpis.accounts_total ?? meta?.storage.total_accounts)}
            </div>
            <div className="text-muted-foreground mt-1 text-xs">
              {formatNumber(
                data?.kpis.signed_in_accounts ?? meta?.storage.signed_in_accounts,
              )}{' '}
              signed in
            </div>
          </CardContent>
        </Card>
        <Card className="gap-2 py-4">
          <CardContent className="px-4">
            <div className="text-muted-foreground text-xs font-medium">
              Sign-in Emails Today
            </div>
            <div className="mt-1 tabular-nums text-2xl font-semibold tracking-tight">
              {formatNumber(data?.kpis.emails_today)}
              <span className="text-muted-foreground text-sm font-normal">
                {' '}
                / {formatNumber(data?.kpis.emails_cap)}
              </span>
            </div>
            <ProgressBar
              value={data?.kpis.emails_today ?? 0}
              max={data?.kpis.emails_cap ?? 0}
            />
          </CardContent>
        </Card>
        <Card className="gap-2 py-4">
          <CardContent className="px-4">
            <div className="text-muted-foreground text-xs font-medium">
              Database Storage
            </div>
            <div className="mt-1 tabular-nums text-2xl font-semibold tracking-tight">
              {formatNumber(meta?.storage.total_events, { compact: true })}
            </div>
            <div className="text-muted-foreground mt-1 text-xs">
              {formatNumber(meta?.storage.total_events)} events ·{' '}
              {formatBytes(storageBytes)}
            </div>
          </CardContent>
        </Card>
      </div>

      <ChartCard
        title="Daily activity"
        description={<TrendLegend metric={metric} />}
        action={
          <Tabs
            value={metric}
            onValueChange={(value) => {
              if (isTrendMetric(value)) setMetric(value)
            }}
          >
            <TabsList className="flex h-auto flex-wrap">
              {TREND_TABS.map((tab) => (
                <TabsTrigger key={tab.value} value={tab.value}>
                  {tab.label}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
        }
        loading={loading}
        empty={!loading && days.length === 0}
        emptyMessage="No daily activity in this range."
        error={data ? null : errorMessage}
        skeletonHeight={280}
      >
        {trendDefinition && (
          <div className="min-w-0">
            <Chart
              definition={trendDefinition}
              height={280}
              ariaLabel="Daily activity trend"
            />
          </div>
        )}
      </ChartCard>

      <ChartCard
        title="Daily breakdown"
        description="Newest day first. 7-day average DAU is computed over trailing complete days."
        loading={loading}
        empty={!loading && days.length === 0}
        emptyMessage="No daily rows to show."
        skeletonHeight={180}
      >
        <DataTable
          columns={dayColumns}
          data={days}
          initialSorting={[{ id: 'day', desc: true }]}
          pageSize={14}
          emptyMessage="No daily activity rows."
        />
      </ChartCard>
    </div>
  )
}

export default OverviewPage
