import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import { barX, defineChart, dot, ruleX } from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { AlertCircle } from 'lucide-react'
import { ChartCard } from '@/components/chart-card'
import { DataTable, type ColumnDef } from '@/components/data-table'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Audience } from '@/pages/audience'
import { getPerformance } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatDateTime,
  formatNumber,
  formatPct,
  formatRelativeTime,
} from '@/lib/format'
import type {
  FpsGroup,
  PerformanceResponse,
} from '@/lib/types'

const CHART = {
  1: 'var(--chart-1)',
  muted: 'var(--muted-foreground)',
  destructive: 'var(--destructive)',
  card: 'var(--card)',
} as const

const FPS_TABS = [
  { value: 'platform', label: 'Platform' },
  { value: 'agent', label: 'Browser & OS' },
  { value: 'version', label: 'Game Version' },
  { value: 'age', label: 'Match Age' },
  { value: 'gpu', label: 'GPU Adapter' },
  { value: 'render', label: 'Render Scale' },
] as const

type FpsSlice = (typeof FPS_TABS)[number]['value']

function groupsFor(data: PerformanceResponse | undefined, tab: FpsSlice): FpsGroup[] {
  if (!data) return []
  switch (tab) {
    case 'platform':
      return data.by_platform
    case 'agent':
      return data.by_agent
    case 'version':
      return data.by_version
    case 'age':
      return data.by_age
    case 'gpu':
      return data.by_gpu
    case 'render':
      return data.by_render_scale
  }
}

function truncateLabel(label: string, max = 32): string {
  if (label.length <= max) return label
  return `${label.slice(0, max - 1)}…`
}

function SlowPctBadge({ pct }: { pct: number | null }) {
  if (pct === null || Number.isNaN(pct)) {
    return <span className="text-muted-foreground">—</span>
  }
  const variant = pct >= 25 ? 'destructive' : pct >= 10 ? 'warning' : 'secondary'
  return (
    <Badge variant={variant} className="tabular-nums font-normal">
      {formatPct(pct)}
    </Badge>
  )
}

function sourceLabel({ source }: { source: string }) {
  return source === 'page' ? 'page warning' : source
}

function SourceBadge({ source }: { source: string }) {
  const variant =
    ['panic', 'fatal', 'graphics'].includes(source)
      ? 'destructive'
      : ['load', 'teardown', 'timeout', 'ws_error'].includes(source)
        ? 'warning'
        : 'secondary'
  return (
    <Badge variant={variant} className="font-mono font-normal">
      {source}
    </Badge>
  )
}

function ErrorMessage({ message }: { message: string }) {
  return (
    <span className="block min-w-48 max-w-md wrap-anywhere whitespace-normal">
      {message || '—'}
    </span>
  )
}

// Older browser pages sent the placeholder '0' before the game reported its build.
function errorVersion(version: string) {
  return version === '0' ? 'Unknown' : version
}

interface FpsRangeRow {
  label: string
  p10: number
  p25: number
  p50: number
  p75: number
  p90: number
}

function buildFpsRangeChart(rows: FpsRangeRow[]) {
  const domain = rows.map((row) => row.label)
  const maxFps = Math.max(60, 30, ...rows.flatMap((row) => [row.p90, row.p50]))
  return defineChart({
    marks: [
      barX(rows, {
        id: 'p10-p90',
        x1: 'p10',
        x2: 'p90',
        y: 'label',
        fill: CHART[1],
        fillOpacity: 0.22,
        maxThickness: 8,
        radius: 4,
      }),
      barX(rows, {
        id: 'p25-p75',
        x1: 'p25',
        x2: 'p75',
        y: 'label',
        fill: CHART[1],
        fillOpacity: 0.55,
        maxThickness: 14,
        radius: 4,
      }),
      dot(rows, {
        x: 'p50',
        y: 'label',
        fill: CHART[1],
        stroke: CHART.card,
        strokeWidth: 1.5,
        r: 4.5,
      }),
      ruleX([30], {
        stroke: CHART.destructive,
        strokeDasharray: '4 3',
        strokeOpacity: 0.9,
        strokeWidth: 1.5,
      }),
    ],
    scales: {
      x: {
        scale: () => scaleLinear().domain([0, maxFps]),
        nice: true,
        grid: true,
        axis: {
          label: 'FPS',
          ticks: {
            format: (value: string | number | Date) =>
              formatNumber(typeof value === 'number' ? value : Number(value)),
          },
        },
      },
      y: {
        scale: () =>
          scaleBand<string>().domain(domain).paddingInner(0.28).paddingOuter(0.12),
      },
    },
    margin: { top: 8, right: 16, bottom: 36, left: 132 },
    tooltip,
  })
}

const fpsColumns: ColumnDef<FpsGroup, unknown>[] = [
  {
    accessorKey: 'label',
    header: 'Label',
    cell: ({ getValue }) => (
      <span className="font-medium">{getValue<string>() || '—'}</span>
    ),
  },
  {
    accessorKey: 'players',
    header: 'Installs',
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
    accessorKey: 'matches_with_fps',
    header: 'Matches w/ FPS',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'p10',
    header: 'p10',
    cell: ({ getValue }) => (
      <span className="tabular-nums">
        {formatNumber(getValue<number | null>(), { decimals: 1 })}
      </span>
    ),
  },
  {
    accessorKey: 'p25',
    header: 'p25',
    cell: ({ getValue }) => (
      <span className="tabular-nums">
        {formatNumber(getValue<number | null>(), { decimals: 1 })}
      </span>
    ),
  },
  {
    accessorKey: 'p50',
    header: 'Median p50',
    cell: ({ getValue }) => (
      <span className="tabular-nums font-medium">
        {formatNumber(getValue<number | null>(), { decimals: 1 })}
      </span>
    ),
  },
  {
    accessorKey: 'p90',
    header: 'p90',
    cell: ({ getValue }) => (
      <span className="tabular-nums">
        {formatNumber(getValue<number | null>(), { decimals: 1 })}
      </span>
    ),
  },
  {
    accessorKey: 'slow_pct',
    header: '< 30 FPS %',
    cell: ({ getValue }) => <SlowPctBadge pct={getValue<number | null>()} />,
  },
]

interface AttributionRow {
  referrer: string
  utm_source: string
  utm_campaign: string
  players: number
  played_match_pct: number | null
  d7_returned_pct: number | null
}

const attributionColumns: ColumnDef<AttributionRow, unknown>[] = [
  {
    accessorKey: 'referrer',
    header: 'Referrer host',
    cell: ({ getValue }) => (
      <span className="font-mono text-[11px]">{getValue<string>() || '—'}</span>
    ),
  },
  {
    accessorKey: 'utm_source',
    header: 'UTM Source',
    cell: ({ getValue }) => getValue<string>() || '—',
  },
  {
    accessorKey: 'utm_campaign',
    header: 'UTM Campaign',
    cell: ({ getValue }) => getValue<string>() || '—',
  },
  {
    accessorKey: 'players',
    header: 'Installs',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'played_match_pct',
    header: 'Ever started a match',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatPct(getValue<number | null>())}</span>
    ),
  },
  {
    accessorKey: 'd7_returned_pct',
    header: 'Any report after 7d',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatPct(getValue<number | null>())}</span>
    ),
  },
]

type ErrorSummary = PerformanceResponse['client_errors_summary'][number]
type ErrorRecent = PerformanceResponse['client_errors_recent'][number]

const errorSummaryColumns: ColumnDef<ErrorSummary, unknown>[] = [
  {
    id: 'source',
    accessorFn: sourceLabel,
    header: 'Source',
    cell: ({ getValue }) => <SourceBadge source={getValue<string>()} />,
  },
  {
    accessorKey: 'message',
    header: 'Message',
    cell: ({ getValue }) => <ErrorMessage message={getValue<string>()} />,
  },
  {
    accessorKey: 'count',
    header: 'Reports',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    accessorKey: 'players',
    header: 'Affected installs',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatNumber(getValue<number>())}</span>
    ),
  },
  {
    id: 'platforms',
    header: 'Platforms',
    accessorFn: (row) => row.platforms.join(', '),
    cell: ({ row }) => (
      <span className="text-muted-foreground">
        {row.original.platforms.length ? row.original.platforms.join(', ') : '—'}
      </span>
    ),
  },
  {
    id: 'versions',
    header: 'Versions',
    accessorFn: (row) => row.versions.map(errorVersion).join(', '),
    cell: ({ getValue }) => (
      <span className="font-mono text-[11px]">{getValue<string>() || '—'}</span>
    ),
  },
  {
    accessorKey: 'last_seen',
    header: 'Last Seen',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatRelativeTime(getValue<number>())}</span>
    ),
  },
]

const errorRecentColumns: ColumnDef<ErrorRecent, unknown>[] = [
  {
    accessorKey: 'at',
    header: 'Time',
    cell: ({ getValue }) => (
      <span className="tabular-nums">{formatDateTime(getValue<number>())}</span>
    ),
  },
  {
    id: 'source',
    accessorFn: sourceLabel,
    header: 'Source',
    cell: ({ getValue }) => <SourceBadge source={getValue<string>()} />,
  },
  {
    accessorKey: 'message',
    header: 'Message',
    cell: ({ getValue }) => <ErrorMessage message={getValue<string>()} />,
  },
  {
    id: 'platform_agent',
    header: 'Platform / Agent',
    accessorFn: (row) => `${row.platform} ${row.agent}`,
    cell: ({ row }) => (
      <div className="max-w-[220px]">
        <div className="font-medium">{row.original.platform || '—'}</div>
        <div className="text-muted-foreground line-clamp-2 text-[11px]">
          {row.original.agent || '—'}
        </div>
      </div>
    ),
  },
  {
    id: 'version',
    accessorFn: (row) => errorVersion(row.version),
    header: 'Version',
    cell: ({ getValue }) => (
      <span className="font-mono text-[11px]">{getValue<string>() || '—'}</span>
    ),
  },
  {
    accessorKey: 'country',
    header: 'Country',
    cell: ({ getValue }) => (
      <span className="font-mono">{getValue<string>() || '—'}</span>
    ),
  },
  {
    accessorKey: 'install',
    header: 'Install prefix',
    cell: ({ getValue }) => (
      <span className="font-mono text-[11px]">{getValue<string>().slice(0, 8) || '—'}</span>
    ),
  },
]

type ErrorTab = 'summary' | 'recent'

export function ClientErrorTable({
  tab,
  data,
}: {
  tab: ErrorTab
  data?: Pick<PerformanceResponse, 'client_errors_summary' | 'client_errors_recent'>
}) {
  // Each view owns its initial sorting, search and page size.
  return tab === 'summary' ? (
    <DataTable
      key="summary"
      columns={errorSummaryColumns}
      data={data?.client_errors_summary ?? []}
      initialSorting={[{ id: 'count', desc: true }]}
      searchable
      searchPlaceholder="Filter error messages..."
      pageSize={12}
      emptyMessage="No grouped errors."
    />
  ) : (
    <DataTable
      key="recent"
      columns={errorRecentColumns}
      data={data?.client_errors_recent ?? []}
      initialSorting={[{ id: 'at', desc: true }]}
      searchable
      searchPlaceholder="Filter recent errors..."
      pageSize={15}
      emptyMessage="No recent error events."
    />
  )
}

export function PerformancePage() {
  const { filters, refreshNonce } = useFilters()
  const query = useQuery({
    queryKey: ['performance', filters, refreshNonce],
    queryFn: () => getPerformance(filters),
  })

  const data = query.data
  const loading = query.isPending
  const errorMessage =
    query.error instanceof Error
      ? query.error.message
      : query.isError
        ? 'Failed to load audience and performance.'
        : null

  const attributionRows: AttributionRow[] = (data?.attribution ?? []).map(
    (row) => ({
      referrer: row.referrer,
      utm_source: row.utm_source,
      utm_campaign: row.utm_campaign,
      players: row.players,
      played_match_pct:
        row.players > 0 ? (row.played_match / row.players) * 100 : null,
      d7_returned_pct:
        row.players > 0 ? (row.d7_returned / row.players) * 100 : null,
    }),
  )

  return (
    <Tabs defaultValue="audience" className="gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-lg font-semibold tracking-tight">Audience &amp; performance</h1>
        <TabsList aria-label="Report">
          <TabsTrigger value="audience">Audience</TabsTrigger>
          <TabsTrigger value="performance">FPS &amp; errors</TabsTrigger>
        </TabsList>
      </div>

      {errorMessage && !data ? (
        <Alert variant="destructive">
          <AlertCircle />
          <AlertTitle>Couldn&apos;t load report</AlertTitle>
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      ) : (
        <>
          <TabsContent value="audience" className="space-y-5">
            <Audience data={data} loading={loading} />
            <ChartCard
              title="Acquisition by first reported launch"
              description="Active installs with a launch on record. Match play uses all history. A return is any report at least 7 days after launch, including activity outside the selected dates. Recent installs remain in the denominator."
              loading={loading}
              empty={!loading && attributionRows.length === 0}
              emptyMessage="No attribution rows."
            >
              <DataTable
                columns={attributionColumns}
                data={attributionRows}
                initialSorting={[{ id: 'players', desc: true }]}
                searchable={attributionRows.length > 10}
                searchPlaceholder="Filter referrers..."
                pageSize={12}
                emptyMessage="No attribution recorded."
              />
            </ChartCard>
          </TabsContent>
          <TabsContent value="performance">
            <Diagnostics data={data} loading={loading} />
          </TabsContent>
        </>
      )}
    </Tabs>
  )
}

function Diagnostics({ data, loading }: { data?: PerformanceResponse; loading: boolean }) {
  const [fpsTab, setFpsTab] = React.useState<FpsSlice>('platform')
  const [errorTab, setErrorTab] = React.useState<ErrorTab>('summary')

  const fpsGroups = groupsFor(data, fpsTab)
  const rangeRows: FpsRangeRow[] = fpsGroups
    .filter(
      (group): group is FpsGroup & {
        p10: number
        p25: number
        p50: number
        p90: number
      } =>
        group.p10 != null &&
        group.p25 != null &&
        group.p50 != null &&
        group.p90 != null,
    )
    .sort((a, b) => b.players - a.players)
    .slice(0, 16)
    .map((group) => ({
      label: truncateLabel(group.label || group.key || 'Unknown'),
      p10: group.p10,
      p25: group.p25,
      p50: group.p50,
      // API ships p10/p25/p50/p90; interpolate a p75 band edge from those hinges.
      p75: group.p50 + (group.p90 - group.p50) * 0.625,
      p90: group.p90,
    }))

  const fpsChartDef = React.useMemo(() => {
    if (rangeRows.length === 0) return null
    return buildFpsRangeChart(rangeRows)
  }, [rangeRows])

  const fpsHeight = Math.max(220, rangeRows.length * 36 + 48)

  return (
    <div className="space-y-5">
      <ChartCard
        title="FPS distribution"
        description="Range is p10–p90, band is p25–p75, dot is median p50. Dashed line is the 30 FPS target."
        action={
          <Tabs
            value={fpsTab}
            onValueChange={(value) => {
              if (FPS_TABS.some((tab) => tab.value === value)) {
                setFpsTab(value as FpsSlice)
              }
            }}
          >
            <TabsList className="flex h-auto flex-wrap">
              {FPS_TABS.map((tab) => (
                <TabsTrigger key={tab.value} value={tab.value}>
                  {tab.label}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
        }
        loading={loading}
        empty={!loading && rangeRows.length === 0 && fpsGroups.length === 0}
        emptyMessage="No FPS samples for this slice."
        skeletonHeight={fpsHeight}
      >
        <div className="space-y-5">
          {fpsChartDef ? (
            <div className="min-w-0">
              <Chart
                definition={fpsChartDef}
                height={fpsHeight}
                ariaLabel="FPS percentile ranges"
              />
            </div>
          ) : (
            <p className="text-muted-foreground text-xs">
              Not enough percentile samples to draw a range chart.
            </p>
          )}
          <DataTable
            columns={fpsColumns}
            data={fpsGroups}
            initialSorting={[{ id: 'players', desc: true }]}
            searchable={fpsGroups.length > 12}
            searchPlaceholder="Filter FPS groups..."
            pageSize={12}
            isRowDimmed={(row) => row.matches_with_fps < 10}
            emptyMessage="No FPS groups in this slice."
          />
        </div>
      </ChartCard>

      <ChartCard
        title="Client errors & crashes"
        description="One incident can generate multiple reports. Page warnings may leave the game running. Teardown errors occur as the page closes."
        action={
          <Tabs
            value={errorTab}
            onValueChange={(value) => {
              if (value === 'summary' || value === 'recent') setErrorTab(value)
            }}
          >
            <TabsList aria-label="Client error view">
              <TabsTrigger value="summary">Grouped Summary</TabsTrigger>
              <TabsTrigger value="recent">Recent Feed</TabsTrigger>
            </TabsList>
          </Tabs>
        }
        loading={loading}
        empty={
          !loading &&
          (errorTab === 'summary'
            ? (data?.client_errors_summary.length ?? 0) === 0
            : (data?.client_errors_recent.length ?? 0) === 0)
        }
        emptyMessage="No client errors in this window."
      >
        <ClientErrorTable tab={errorTab} data={data} />
      </ChartCard>
    </div>
  )
}

export default PerformancePage
