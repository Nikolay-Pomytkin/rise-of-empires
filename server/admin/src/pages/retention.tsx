import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import {
  areaY,
  barX,
  cell,
  colorGradientLegend,
  defineChart,
  lineY,
  text,
} from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { scalePoint } from '@tanstack/charts/scales/point'
import { tooltip } from '@tanstack/charts/tooltip'
import { scaleLinear as d3ScaleLinear } from 'd3-scale'
import { AlertCircle } from 'lucide-react'
import { ChartCard } from '@/components/chart-card'
import { KpiCard } from '@/components/kpi-card'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent } from '@/components/ui/card'
import { useTheme } from '@/components/theme-provider'
import { getRetention } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import { formatNumber, formatPct } from '@/lib/format'
import type {
  CohortRow,
  RetentionRate,
  RetentionResponse,
} from '@/lib/types'

const CHART = {
  1: 'var(--chart-1)',
  2: 'var(--chart-2)',
  3: 'var(--chart-3)',
} as const

const DOW_LABELS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'] as const
const HOUR_LABELS = Array.from({ length: 24 }, (_, hour) =>
  String(hour).padStart(2, '0'),
)

const FUNNEL_LABELS: Record<string, string> = {
  launched: 'Launched',
  launch: 'Launched',
  started_match: 'Started a match',
  started: 'Started a match',
  played_5m: 'Played 5m+',
  played_20m: 'Played 20m+',
  finished: 'Finished a match',
  finished_match: 'Finished a match',
}

const LOBBY_LABELS: Record<string, string> = {
  open_screen: 'Opened lobby screen',
  create: 'Created a lobby',
  join: 'Joined a lobby',
  join_failed: 'Join failed',
  leave_before_start: 'Left before start',
  disconnect: 'Disconnected',
}

function prettyLabel(value: string, map: Record<string, string>): string {
  return map[value] ?? value.replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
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

function rateSubtitle(rate: RetentionRate | undefined): string {
  if (!rate) return '—'
  return `${formatNumber(rate.returned)} of ${formatNumber(rate.eligible)} eligible`
}

function heatmapRange(dark: boolean): [string, string] {
  return dark ? ['#27272a', '#60a5fa'] : ['#e4e4e7', '#2563eb']
}

function retentionRange(dark: boolean): [string, string] {
  return dark ? ['#1c1917', '#4ade80'] : ['#ecfdf5', '#15803d']
}

function cohortCellStyle(
  pct: number | null,
  dark: boolean,
): React.CSSProperties {
  if (pct === null) {
    return { color: 'var(--muted-foreground)' }
  }
  const fill = d3ScaleLinear<string>()
    .domain([0, 100])
    .range(retentionRange(dark))(pct)
  return {
    backgroundColor: fill,
    color: pct >= 48 ? 'oklch(0.99 0.01 145)' : 'var(--foreground)',
  }
}

interface HeatCell {
  dow: string
  hour: string
  players: number
  matches: number
}

function buildHeatmapCells(
  heatmap: RetentionResponse['activity_heatmap'],
): HeatCell[] {
  const iso =
    heatmap.length > 0 &&
    heatmap.every((cellRow) => cellRow.dow >= 1 && cellRow.dow <= 7) &&
    heatmap.every((cellRow) => cellRow.dow !== 0)

  const lookup = new Map<string, RetentionResponse['activity_heatmap'][number]>()
  for (const row of heatmap) {
    const jsDow = iso ? (row.dow === 7 ? 0 : row.dow) : row.dow
    lookup.set(`${jsDow}-${row.hour}`, row)
  }

  const cells: HeatCell[] = []
  for (let dow = 0; dow < 7; dow += 1) {
    for (let hour = 0; hour < 24; hour += 1) {
      const hit = lookup.get(`${dow}-${hour}`)
      cells.push({
        dow: DOW_LABELS[dow] ?? String(dow),
        hour: HOUR_LABELS[hour] ?? String(hour),
        players: hit?.players ?? 0,
        matches: hit?.matches ?? 0,
      })
    }
  }
  return cells
}

function buildActivityHeatmap(cells: HeatCell[], dark: boolean) {
  const maxPlayers = Math.max(1, ...cells.map((c) => c.players))
  const hourTicks = HOUR_LABELS.filter((_, i) => i % 3 === 0)

  return defineChart({
    marks: [
      cell(cells, {
        x: 'hour',
        y: 'dow',
        color: 'players',
        key: (row) => `${row.dow}-${row.hour}`,
        inset: 1,
      }),
      text(
        cells.filter((c) => c.players > 0),
        {
          x: 'hour',
          y: 'dow',
          text: (row) => formatNumber(row.players, { compact: true }),
          fill: (row) =>
            row.players / maxPlayers > 0.55
              ? 'oklch(0.985 0 0)'
              : 'var(--foreground)',
          fontSize: 9,
          fontWeight: 600,
        },
      ),
    ],
    scales: {
      x: {
        scale: () => scaleBand<string>().domain([...HOUR_LABELS]).padding(0.06),
        axis: {
          ticks: { values: hourTicks },
          label: 'Hour (UTC)',
        },
      },
      y: {
        scale: () => scaleBand<string>().domain([...DOW_LABELS]).padding(0.06),
        axis: { label: 'Day' },
      },
    },
    color: {
      scale: () =>
        d3ScaleLinear<string>()
          .domain([0, maxPlayers])
          .range(heatmapRange(dark)),
      legend: colorGradientLegend({ label: 'Players', steps: 6 }),
    },
    margin: { top: 8, right: 12, bottom: 52, left: 44 },
    tooltip,
  })
}

interface BarRow {
  label: string
  value: number
}

function buildHorizontalBars(rows: BarRow[], color: string) {
  const domain = rows.map((row) => row.label)
  const maxValue = Math.max(1, ...rows.map((row) => row.value))
  return defineChart({
    marks: [
      barX(rows, {
        x: 'value',
        y: 'label',
        fill: color,
        inset: 2,
        radius: 4,
      }),
    ],
    scales: {
      x: {
        scale: () => scaleLinear().domain([0, maxValue]),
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
      y: {
        scale: () => scaleBand<string>().domain(domain).paddingInner(0.18).paddingOuter(0.08),
      },
    },
    margin: { top: 8, right: 16, bottom: 28, left: 128 },
    tooltip,
  })
}

interface SurvivalPoint {
  bucket: string
  pct: number
  matches: number
}

function buildSurvivalChart(rows: SurvivalPoint[]) {
  const domain = rows.map((row) => row.bucket)
  return defineChart({
    marks: [
      areaY(rows, {
        x: 'bucket',
        y: 'pct',
        fill: CHART[1],
        fillOpacity: 0.15,
      }),
      lineY(rows, {
        x: 'bucket',
        y: 'pct',
        stroke: CHART[1],
        strokeWidth: 2,
      }),
    ],
    scales: {
      x: {
        scale: () => scalePoint<string>().domain(domain).padding(0.2),
        axis: { label: 'Lasted at least' },
      },
      y: {
        scale: () => scaleLinear().domain([0, 100]),
        nice: true,
        grid: true,
        axis: {
          label: '% of started matches',
          ticks: {
            format: (value: string | number | Date) =>
              `${typeof value === 'number' ? value : Number(value)}%`,
          },
        },
      },
    },
    margin: { top: 12, right: 16, bottom: 36, left: 48 },
    tooltip,
  })
}

function CohortMatrix({
  cohorts,
  dark,
}: {
  cohorts: CohortRow[]
  dark: boolean
}) {
  const rows = [...cohorts].sort((a, b) => b.cohort.localeCompare(a.cohort))
  const days: { key: keyof Pick<CohortRow, 'd1' | 'd3' | 'd7' | 'd14' | 'd30'>; label: string }[] =
    [
      { key: 'd1', label: 'D1' },
      { key: 'd3', label: 'D3' },
      { key: 'd7', label: 'D7' },
      { key: 'd14', label: 'D14' },
      { key: 'd30', label: 'D30' },
    ]

  return (
    <div className="overflow-x-auto rounded-lg border">
      <table className="w-full min-w-[640px] text-left text-xs">
        <thead className="bg-muted/40 text-muted-foreground">
          <tr>
            <th className="px-3 py-2 font-medium">Cohort Date</th>
            <th className="px-3 py-2 font-medium">Size n</th>
            {days.map((day) => (
              <th key={day.key} className="px-3 py-2 text-center font-medium">
                {day.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.cohort} className="border-t">
              <td className="px-3 py-1.5 font-medium">{formatDayLabel(row.cohort)}</td>
              <td className="tabular-nums px-3 py-1.5">{formatNumber(row.size)}</td>
              {days.map((day) => {
                const pct = row[day.key]
                return (
                  <td
                    key={day.key}
                    className="tabular-nums px-1.5 py-1 text-center"
                  >
                    <span
                      className="inline-flex min-w-[3.25rem] justify-center rounded-md px-2 py-1 font-medium"
                      style={cohortCellStyle(pct, dark)}
                    >
                      {pct === null ? '—' : formatPct(pct)}
                    </span>
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

export function RetentionPage() {
  const { filters, refreshNonce } = useFilters()
  const { resolvedTheme } = useTheme()
  const dark = resolvedTheme === 'dark'

  const query = useQuery({
    queryKey: ['retention', filters, refreshNonce],
    queryFn: () => getRetention(filters),
  })

  const data = query.data
  const loading = query.isPending
  const errorMessage =
    query.error instanceof Error
      ? query.error.message
      : query.isError
        ? 'Failed to load retention.'
        : null

  const headline = data?.headline
  const funnel = data?.funnel ?? []
  const lobbyFunnel = data?.lobby_funnel ?? []
  const tutorialSteps = data?.tutorial.steps ?? []
  const survival = React.useMemo(() => {
    return [...(data?.match_survival ?? [])].sort(
      (a, b) => a.min_seconds - b.min_seconds,
    )
  }, [data?.match_survival])

  const heatCells = React.useMemo(
    () => buildHeatmapCells(data?.activity_heatmap ?? []),
    [data?.activity_heatmap],
  )
  const heatHasSignal = heatCells.some((cellRow) => cellRow.players > 0)

  const heatDef = React.useMemo(() => {
    if (!heatHasSignal) return null
    return buildActivityHeatmap(heatCells, dark)
  }, [heatCells, heatHasSignal, dark])

  const playerFunnelRows: BarRow[] = funnel.map((row) => ({
    label: prettyLabel(row.stage, FUNNEL_LABELS),
    value: row.players,
  }))
  const playerFunnelDef = React.useMemo(() => {
    if (playerFunnelRows.length === 0) return null
    return buildHorizontalBars(playerFunnelRows, CHART[1])
  }, [playerFunnelRows])

  const lobbyRows: BarRow[] = lobbyFunnel.map((row) => ({
    label: prettyLabel(row.action, LOBBY_LABELS),
    value: row.players,
  }))
  const lobbyDef = React.useMemo(() => {
    if (lobbyRows.length === 0) return null
    return buildHorizontalBars(lobbyRows, CHART[2])
  }, [lobbyRows])

  const tutorialRows: BarRow[] = tutorialSteps.map((step) => ({
    label: `${step.step}. ${step.title}`,
    value: step.players,
  }))
  const tutorialDef = React.useMemo(() => {
    if (tutorialRows.length === 0) return null
    return buildHorizontalBars(tutorialRows, CHART[3])
  }, [tutorialRows])

  const survivalRows: SurvivalPoint[] = survival.map((row) => ({
    bucket: row.bucket,
    pct: row.pct,
    matches: row.matches,
  }))
  const survivalDef = React.useMemo(() => {
    if (survivalRows.length === 0) return null
    return buildSurvivalChart(survivalRows)
  }, [survivalRows])

  const emptyLobbyPct = lobbyFunnel.find(
    (row) => row.empty_lobby_pct !== null && row.empty_lobby_pct !== undefined,
  )?.empty_lobby_pct

  const funnelHeight = Math.max(180, playerFunnelRows.length * 34 + 36)
  const lobbyHeight = Math.max(180, lobbyRows.length * 34 + 36)
  const tutorialHeight = Math.max(220, tutorialRows.length * 34 + 36)

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-lg font-semibold tracking-tight">Retention</h1>
        <p className="text-muted-foreground text-xs">
          Stickiness, cohort retention matrix, onboarding &amp; tutorial funnels,
          and activity heatmap.
        </p>
      </div>

      {errorMessage && !data && (
        <Alert variant="destructive">
          <AlertCircle />
          <AlertTitle>Couldn&apos;t load retention</AlertTitle>
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      )}

      <div className="grid gap-3 lg:grid-cols-[minmax(0,1.1fr)_repeat(5,minmax(0,1fr))]">
        <Card className="gap-2 py-4">
          <CardContent className="px-4">
            <div className="text-muted-foreground text-xs font-medium">
              Stickiness
            </div>
            <div className="mt-2 grid grid-cols-3 gap-2">
              <div>
                <div className="text-muted-foreground text-[11px]">DAU</div>
                <div className="tabular-nums text-xl font-semibold">
                  {formatNumber(data?.stickiness.dau)}
                </div>
              </div>
              <div>
                <div className="text-muted-foreground text-[11px]">WAU</div>
                <div className="tabular-nums text-xl font-semibold">
                  {formatNumber(data?.stickiness.wau)}
                </div>
              </div>
              <div>
                <div className="text-muted-foreground text-[11px]">MAU</div>
                <div className="tabular-nums text-xl font-semibold">
                  {formatNumber(data?.stickiness.mau)}
                </div>
              </div>
            </div>
            <div className="mt-3 flex flex-wrap gap-2">
              <Badge variant="secondary" className="tabular-nums font-normal">
                DAU/WAU {formatPct(data?.stickiness.dau_wau_pct)}
              </Badge>
              <Badge variant="secondary" className="tabular-nums font-normal">
                DAU/MAU {formatPct(data?.stickiness.dau_mau_pct)}
              </Badge>
            </div>
          </CardContent>
        </Card>
        <KpiCard
          label="D1"
          value={formatPct(headline?.d1.pct)}
          subtitle={rateSubtitle(headline?.d1)}
          loading={loading}
        />
        <KpiCard
          label="D3"
          value={formatPct(headline?.d3.pct)}
          subtitle={rateSubtitle(headline?.d3)}
          loading={loading}
        />
        <KpiCard
          label="D7"
          value={formatPct(headline?.d7.pct)}
          subtitle={rateSubtitle(headline?.d7)}
          loading={loading}
        />
        <KpiCard
          label="D14"
          value={formatPct(headline?.d14.pct)}
          subtitle={rateSubtitle(headline?.d14)}
          loading={loading}
        />
        <KpiCard
          label="D30"
          value={formatPct(headline?.d30.pct)}
          subtitle={rateSubtitle(headline?.d30)}
          loading={loading}
        />
      </div>

      <ChartCard
        title="Cohort retention matrix"
        description="Shaded cells are return rate. Immature cohorts that have not reached a horizon yet show —."
        loading={loading}
        empty={!loading && (data?.cohorts.length ?? 0) === 0}
        emptyMessage="No cohorts in this range."
        error={data ? null : errorMessage}
      >
        <CohortMatrix cohorts={data?.cohorts ?? []} dark={dark} />
      </ChartCard>

      <ChartCard
        title="UTC day × hour activity heatmap"
        description="Players active in each UTC hour, Sunday through Saturday."
        loading={loading}
        empty={!loading && !heatHasSignal}
        emptyMessage="No activity heatmap samples."
        skeletonHeight={280}
      >
        {heatDef && (
          <div className="min-w-0">
            <Chart
              definition={heatDef}
              height={280}
              ariaLabel="UTC day and hour activity heatmap"
            />
          </div>
        )}
      </ChartCard>

      <div className="grid gap-3 lg:grid-cols-2">
        <ChartCard
          title="Player funnel"
          description="Launched → started a match → played 5m+ → played 20m+ → finished a match."
          loading={loading}
          empty={!loading && playerFunnelRows.length === 0}
          emptyMessage="No funnel data."
          skeletonHeight={funnelHeight}
        >
          {playerFunnelDef && (
            <div className="min-w-0 space-y-3">
              <Chart
                definition={playerFunnelDef}
                height={funnelHeight}
                ariaLabel="Player funnel"
              />
              <div className="flex flex-wrap gap-1.5">
                {funnel.map((row, index) => (
                  <Badge
                    key={row.stage}
                    variant="secondary"
                    className="tabular-nums font-normal"
                  >
                    {prettyLabel(row.stage, FUNNEL_LABELS)}
                    {index === 0
                      ? ` · ${formatNumber(row.players)}`
                      : ` · ${formatPct(row.step_conversion_pct)} from prev`}
                  </Badge>
                ))}
              </div>
            </div>
          )}
        </ChartCard>

        <ChartCard
          title="Multiplayer lobby funnel"
          description="Players touching each lobby action in the selected window."
          action={
            emptyLobbyPct != null ? (
              <Badge variant="warning" className="tabular-nums font-normal">
                {formatPct(emptyLobbyPct)} saw 0 public lobbies
              </Badge>
            ) : null
          }
          loading={loading}
          empty={!loading && lobbyRows.length === 0}
          emptyMessage="No lobby funnel events."
          skeletonHeight={lobbyHeight}
        >
          {lobbyDef && (
            <div className="min-w-0 space-y-3">
              <Chart
                definition={lobbyDef}
                height={lobbyHeight}
                ariaLabel="Multiplayer lobby funnel"
              />
              <div className="flex flex-wrap gap-1.5">
                {lobbyFunnel.map((row) => (
                  <Badge
                    key={row.action}
                    variant="secondary"
                    className="tabular-nums font-normal"
                  >
                    {prettyLabel(row.action, LOBBY_LABELS)} ·{' '}
                    {formatNumber(row.players)} players ·{' '}
                    {formatNumber(row.events)} events
                  </Badge>
                ))}
              </div>
            </div>
          )}
        </ChartCard>
      </div>

      <ChartCard
        title="Tutorial step drop-off"
        description="Players reaching each named tutorial beat, with step-to-step drop-off."
        loading={loading}
        empty={!loading && tutorialRows.length === 0}
        emptyMessage="No tutorial progress recorded."
        skeletonHeight={tutorialHeight}
      >
        {tutorialDef && (
          <div className="min-w-0 space-y-4">
            <Chart
              definition={tutorialDef}
              height={tutorialHeight}
              ariaLabel="Tutorial step drop-off"
            />
            <div className="overflow-x-auto rounded-lg border">
              <table className="w-full text-left text-xs">
                <thead className="bg-muted/40 text-muted-foreground">
                  <tr>
                    <th className="px-3 py-2 font-medium">Step</th>
                    <th className="px-3 py-2 font-medium">Players</th>
                    <th className="px-3 py-2 font-medium">% of started</th>
                    <th className="px-3 py-2 font-medium">Drop from previous</th>
                  </tr>
                </thead>
                <tbody>
                  {tutorialSteps.map((step) => (
                    <tr key={step.step} className="border-t">
                      <td className="px-3 py-1.5 font-medium">
                        {step.step}. {step.title}
                      </td>
                      <td className="tabular-nums px-3 py-1.5">
                        {formatNumber(step.players)}
                      </td>
                      <td className="tabular-nums px-3 py-1.5">
                        {formatPct(step.pct_of_started)}
                      </td>
                      <td className="tabular-nums px-3 py-1.5">
                        {step.drop_from_prev_pct == null
                          ? '—'
                          : formatPct(step.drop_from_prev_pct)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {data && (
              <p className="text-muted-foreground text-[11px]">
                {formatNumber(data.tutorial.started)} players started the
                tutorial in this window.
              </p>
            )}
          </div>
        )}
      </ChartCard>

      <ChartCard
        title="Match duration survival curve"
        description="% of started matches lasting past each duration threshold."
        loading={loading}
        empty={!loading && survivalRows.length === 0}
        emptyMessage="No match duration samples."
        skeletonHeight={260}
      >
        {survivalDef && (
          <div className="min-w-0">
            <Chart
              definition={survivalDef}
              height={260}
              ariaLabel="Match duration survival curve"
            />
          </div>
        )}
      </ChartCard>
    </div>
  )
}

export default RetentionPage
