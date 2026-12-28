import * as React from 'react'
import { GameplayActivityCard } from './gameplay-activity'
import { DropOffCard } from './drop-off'
import { useQuery } from '@tanstack/react-query'
import {
  barX,
  barY,
  defineChart,
  ruleX,
} from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import {
  AlertTriangle,
  CheckCircle2,
  Crown,
  Info,
  Swords,
  Terminal,
  Zap,
} from 'lucide-react'
import { ChartCard } from '@/components/chart-card'
import { DataTable, type ColumnDef } from '@/components/data-table'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import { ApiError, getGameplay, getMeta } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatDuration,
  formatNumber,
  formatPct,
  labelFor,
} from '@/lib/format'
import type { AuthBalanceRow, MetaResponse, TallyRow } from '@/lib/types'
import { cn } from '@/lib/utils'

interface ResolvedBalanceRow extends AuthBalanceRow {
  empireLabel: string
  leaderLabel: string
  comboLabel: string
}

interface ResolvedEmpireLeaderRow {
  key: string
  empireLabel: string
  leaderLabel: string
  label: string
  started: number
  won: number
  lost: number
  win_rate_pct: number | null
  median_minutes: number | null
}

function resolveEmpireName(meta: MetaResponse | undefined, id: string): string {
  return labelFor(meta?.empires, id)
}

function resolveLeaderName(
  meta: MetaResponse | undefined,
  leaderId: string,
  empireId?: string,
): string {
  if (!leaderId) return '—'
  if (meta?.empires) {
    if (empireId) {
      const emp = meta.empires.find((e) => e.id === empireId)
      const found = emp?.leaders.find((l) => l.id === leaderId)
      if (found) return found.name
    }
    for (const emp of meta.empires) {
      const found = emp.leaders.find((l) => l.id === leaderId)
      if (found) return found.name
    }
  }
  return labelFor(undefined, leaderId)
}

function resolveTallyLabel(
  meta: MetaResponse | undefined,
  category:
    | 'empires'
    | 'leaders'
    | 'maps'
    | 'openings'
    | 'modes'
    | 'difficulties'
    | 'victories'
    | 'plain',
  row: TallyRow,
): string {
  if (category === 'modes' && row.key === 'campaign') return 'Conquest battles'
  if (category === 'empires') return resolveEmpireName(meta, row.key)
  if (category === 'leaders') return resolveLeaderName(meta, row.key)
  if (category === 'maps') return labelFor(meta?.maps, row.key)
  if (category === 'openings') return labelFor(meta?.openings, row.key)
  if (category === 'difficulties') return labelFor(meta?.difficulties, row.key)
  if (category === 'victories') return labelFor(meta?.victories, row.key)
  return row.label || labelFor(undefined, row.key)
}

function WinRatePill({
  value,
  decided,
}: {
  value: number | null
  decided?: number
}) {
  if (value === null || value === undefined || Number.isNaN(value)) {
    return <span className="text-muted-foreground tabular-nums">—</span>
  }
  const lowSample = decided !== undefined && decided < 10
  const variant = lowSample
    ? 'secondary'
    : value >= 55
      ? 'success'
      : value <= 45
        ? 'destructive'
        : 'secondary'
  return (
    <Badge
      variant={variant}
      className="tabular-nums px-1.5 py-0 text-[11px] font-medium"
    >
      {formatPct(value)}
    </Badge>
  )
}

function LowSampleHint({ label = 'n < 10 dimmed' }: { label?: string }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="text-muted-foreground inline-flex cursor-help items-center gap-1 text-[11px]">
          <Info className="size-3" />
          {label}
        </span>
      </TooltipTrigger>
      <TooltipContent>
        Rows with fewer than 10 samples are dimmed to avoid over-interpreting noisy win rates.
      </TooltipContent>
    </Tooltip>
  )
}

function SplitSummaryCard({
  title,
  icon: Icon,
  leftLabel,
  leftValue,
  rightLabel,
  rightValue,
  loading,
}: {
  title: string
  icon: typeof Swords
  leftLabel: string
  leftValue: number
  rightLabel: string
  rightValue: number
  loading: boolean
}) {
  const total = leftValue + rightValue
  const leftPct = total > 0 ? (leftValue / total) * 100 : 0
  const rightPct = total > 0 ? 100 - leftPct : 0

  return (
    <Card className="gap-2 py-3.5">
      <CardContent className="space-y-2 px-4">
        <div className="flex items-center justify-between gap-2">
          <span className="text-muted-foreground inline-flex items-center gap-1.5 text-xs font-medium">
            <Icon className="size-3.5" />
            {title}
          </span>
          {loading ? (
            <Skeleton className="h-4 w-12" />
          ) : (
            <span className="text-muted-foreground tabular-nums text-[11px]">
              {formatNumber(total)} total
            </span>
          )}
        </div>

        {loading ? (
          <div className="space-y-2">
            <Skeleton className="h-5 w-36" />
            <Skeleton className="h-1.5 w-full" />
          </div>
        ) : (
          <>
            <div className="flex items-baseline justify-between gap-2 text-xs">
              <div className="tabular-nums">
                <span className="font-semibold">{formatPct(leftPct, 0)}</span>{' '}
                <span className="text-muted-foreground">
                  {leftLabel} ({formatNumber(leftValue)})
                </span>
              </div>
              <div className="text-muted-foreground tabular-nums text-[11px]">
                {formatPct(rightPct, 0)} {rightLabel} ({formatNumber(rightValue)})
              </div>
            </div>
            <div className="bg-muted flex h-1.5 w-full overflow-hidden rounded-full">
              <div
                className="bg-primary/80 h-full transition-all"
                style={{ width: `${leftPct}%` }}
              />
            </div>
          </>
        )}
      </CardContent>
    </Card>
  )
}

interface EmpireWinRatePoint {
  empire: string
  winRate: number
  decided: number
  wins: number
  defeats: number
}

function EmpireWinRateChart({ rows }: { rows: ResolvedBalanceRow[] }) {
  const data = React.useMemo<EmpireWinRatePoint[]>(() => {
    const map = new Map<
      string,
      { empire: string; wins: number; defeats: number }
    >()
    for (const r of rows) {
      const entry = map.get(r.empireLabel) ?? {
        empire: r.empireLabel,
        wins: 0,
        defeats: 0,
      }
      entry.wins += r.wins
      entry.defeats += r.defeats
      map.set(r.empireLabel, entry)
    }
    return Array.from(map.values())
      .map((e) => {
        const decided = e.wins + e.defeats
        return {
          empire: e.empire,
          wins: e.wins,
          defeats: e.defeats,
          decided,
          winRate: decided > 0 ? Number(((e.wins / decided) * 100).toFixed(1)) : 0,
        }
      })
      .filter((e) => e.decided >= 3)
      .sort((a, b) => b.winRate - a.winRate)
  }, [rows])

  const definition = React.useMemo(() => {
    if (data.length === 0) return null
    return defineChart({
      marks: [
        barX(data, {
          x: 'winRate',
          y: 'empire',
          fill: (d) =>
            d.decided < 10
              ? 'var(--muted-foreground)'
              : d.winRate >= 55
                ? 'var(--chart-2)'
                : d.winRate <= 45
                  ? 'var(--chart-5)'
                  : 'var(--chart-1)',
          fillOpacity: 0.88,
          radius: { end: 4 },
          maxThickness: 22,
        }),
        ruleX([50], {
          stroke: 'var(--muted-foreground)',
          strokeDasharray: '4 4',
          strokeWidth: 1.5,
          strokeOpacity: 0.8,
        }),
      ],
      scales: {
        x: {
          scale: scaleLinear().domain([0, 100]),
          grid: true,
          axis: {
            ticks: {
              values: [0, 25, 50, 75, 100],
              format: (v) => `${v}%`,
            },
            label: 'Win Rate % (dashed = 50% balance)',
          },
        },
        y: {
          scale: scaleBand,
          grid: false,
        },
      },
      margin: { top: 8, right: 20, bottom: 38, left: 110 },
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as EmpireWinRatePoint
          return `${d.empire}: ${formatPct(d.winRate)} (${formatNumber(d.wins)}W / ${formatNumber(d.defeats)}L, n=${formatNumber(d.decided)})`
        },
      },
    })
  }, [data])

  if (!definition) {
    return (
      <div className="text-muted-foreground rounded-lg border border-dashed py-8 text-center text-xs">
        Need at least 3 decided matches for an empire to plot balance win rates.
      </div>
    )
  }

  const chartHeight = Math.max(180, Math.min(420, data.length * 30 + 60))

  return (
    <div className="min-w-0">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-xs font-medium">
          Empire Win Rate (empires with &ge; 3 decided matches)
        </span>
        <span className="text-muted-foreground text-[11px]">
          50% reference line · muted bars have n &lt; 10
        </span>
      </div>
      <div className="min-w-0">
        <Chart
          definition={definition}
          height={chartHeight}
          ariaLabel="Win rate by empire"
        />
      </div>
    </div>
  )
}

interface PickBarPoint {
  label: string
  started: number
  sharePct: number
}

function PickRateChart({
  rows,
  ariaLabel,
  color = 'var(--chart-1)',
}: {
  rows: PickBarPoint[]
  ariaLabel: string
  color?: string
}) {
  const topRows = React.useMemo(
    () =>
      [...rows]
        .filter((r) => r.started > 0)
        .sort((a, b) => b.started - a.started)
        .slice(0, 14),
    [rows],
  )

  const definition = React.useMemo(() => {
    if (topRows.length === 0) return null
    return defineChart({
      marks: [
        barX(topRows, {
          x: 'sharePct',
          y: 'label',
          fill: color,
          fillOpacity: 0.88,
          radius: { end: 4 },
          maxThickness: 20,
        }),
      ],
      scales: {
        x: {
          scale: scaleLinear,
          nice: true,
          grid: true,
          axis: {
            ticks: {
              format: (v) => `${v}%`,
            },
            label: 'Pick share (%)',
          },
        },
        y: {
          scale: scaleBand,
          grid: false,
        },
      },
      margin: { top: 8, right: 20, bottom: 36, left: 130 },
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as PickBarPoint
          return `${d.label}: ${formatPct(d.sharePct)} (${formatNumber(d.started)} started)`
        },
      },
    })
  }, [topRows, color])

  if (!definition) {
    return (
      <div className="text-muted-foreground rounded-lg border border-dashed py-8 text-center text-xs">
        No pick-rate data for the current filters.
      </div>
    )
  }

  const height = Math.max(170, Math.min(380, topRows.length * 26 + 56))
  return (
    <div className="min-w-0">
      <Chart definition={definition} height={height} ariaLabel={ariaLabel} />
    </div>
  )
}

function AgesChart({
  ages,
}: {
  ages: { age: number; name: string; matches: number; pct: number }[]
}) {
  const rows = React.useMemo(
    () =>
      [...ages]
        .sort((a, b) => a.age - b.age)
        .map((a) => ({
          ...a,
          label: `${a.age}. ${a.name}`,
        })),
    [ages],
  )

  const definition = React.useMemo(() => {
    if (rows.length === 0) return null
    return defineChart({
      marks: [
        barY(rows, {
          x: 'label',
          y: 'matches',
          fill: 'var(--chart-2)',
          fillOpacity: 0.9,
          radius: { end: 4 },
          maxThickness: 44,
        }),
      ],
      scales: {
        x: {
          scale: scaleBand,
          grid: false,
          axis: {
            tickLabels: {
              thin: true,
            },
          },
        },
        y: {
          scale: scaleLinear,
          nice: true,
          grid: true,
          axis: {
            label: 'Matches',
          },
        },
      },
      margin: { top: 12, right: 16, bottom: 44, left: 54 },
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as (typeof rows)[number]
          return `${d.label}: ${formatNumber(d.matches)} matches (${formatPct(d.pct)})`
        },
      },
    })
  }, [rows])

  if (!definition) return null

  return (
    <div className="space-y-3">
      <div className="min-w-0">
        <Chart
          definition={definition}
          height={250}
          ariaLabel="Matches reaching each age"
        />
      </div>
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-6">
        {rows.map((r) => (
          <div
            key={r.age}
            className="bg-muted/40 flex flex-col gap-0.5 rounded-md border px-2.5 py-2 text-xs"
          >
            <span className="truncate font-medium">{r.label}</span>
            <div className="text-muted-foreground tabular-nums text-[11px]">
              {formatNumber(r.matches)} · {formatPct(r.pct)}
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}

const ENDING_ORDER = [
  'decided',
  'abandoned',
  'unfinished',
  'running',
  'server_shutdown',
  'server_error',
] as const

const ENDING_LABELS: Record<string, string> = {
  decided: 'Decided',
  abandoned: 'Abandoned',
  unfinished: 'Unfinished',
  running: 'Running',
  server_shutdown: 'Server Shutdown',
  server_error: 'Server Error',
}

function EndingsBreakdown({
  endings,
}: {
  endings: { kind: string; ending: string; matches: number }[]
}) {
  const { rows, mpTotal, spTotal, serverErrors } = React.useMemo(() => {
    const map = new Map<string, { mp: number; sp: number }>()
    for (const key of ENDING_ORDER) {
      map.set(key, { mp: 0, sp: 0 })
    }
    let mpSum = 0
    let spSum = 0
    let errors = 0
    for (const row of endings) {
      const entry = map.get(row.ending) ?? { mp: 0, sp: 0 }
      if (row.kind === 'multiplayer' || row.kind === 'mp') {
        entry.mp += row.matches
        mpSum += row.matches
      } else {
        entry.sp += row.matches
        spSum += row.matches
      }
      if (row.ending === 'server_error') errors += row.matches
      map.set(row.ending, entry)
    }

    const items = Array.from(map.entries())
      .map(([ending, counts]) => ({
        ending,
        label: ENDING_LABELS[ending] ?? labelFor(undefined, ending),
        mp: counts.mp,
        sp: counts.sp,
        total: counts.mp + counts.sp,
      }))
      .filter(
        (r) =>
          r.total > 0 ||
          (ENDING_ORDER as readonly string[]).includes(r.ending),
      )

    return {
      rows: items,
      mpTotal: mpSum,
      spTotal: spSum,
      serverErrors: errors,
    }
  }, [endings])

  const grandTotal = mpTotal + spTotal

  return (
    <div className="space-y-4">
      {serverErrors > 0 && (
        <Alert variant="destructive">
          <AlertTriangle className="size-4" />
          <AlertDescription className="text-xs">
            <strong className="tabular-nums">
              {formatNumber(serverErrors)}
            </strong>{' '}
            authoritative {serverErrors === 1 ? 'match ended' : 'matches ended'}{' '}
            with <code className="font-mono">server_error</code> in this window.
          </AlertDescription>
        </Alert>
      )}

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div className="rounded-lg border p-3">
          <div className="text-muted-foreground text-xs">Total Recorded</div>
          <div className="tabular-nums mt-1 text-xl font-semibold">
            {formatNumber(grandTotal)}
          </div>
        </div>
        <div className="rounded-lg border p-3">
          <div className="text-muted-foreground text-xs">Multiplayer</div>
          <div className="tabular-nums mt-1 text-xl font-semibold">
            {formatNumber(mpTotal)}
            <span className="text-muted-foreground ml-1.5 text-xs font-normal">
              ({grandTotal > 0 ? formatPct((mpTotal / grandTotal) * 100) : '—'})
            </span>
          </div>
        </div>
        <div className="rounded-lg border p-3">
          <div className="text-muted-foreground text-xs">Single-Player</div>
          <div className="tabular-nums mt-1 text-xl font-semibold">
            {formatNumber(spTotal)}
            <span className="text-muted-foreground ml-1.5 text-xs font-normal">
              ({grandTotal > 0 ? formatPct((spTotal / grandTotal) * 100) : '—'})
            </span>
          </div>
        </div>
      </div>

      <div className="overflow-x-auto rounded-lg border">
        <table className="w-full text-xs">
          <thead>
            <tr className="text-muted-foreground border-b bg-muted/40 text-left">
              <th className="px-3 py-2 font-medium">Ending</th>
              <th className="px-3 py-2 text-right font-medium">Multiplayer</th>
              <th className="px-3 py-2 text-right font-medium">MP Share</th>
              <th className="px-3 py-2 text-right font-medium">Single-Player</th>
              <th className="px-3 py-2 text-right font-medium">SP Share</th>
              <th className="px-3 py-2 text-right font-medium">Total</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const isError = r.ending === 'server_error' && r.total > 0
              const isDecided = r.ending === 'decided'
              return (
                <tr
                  key={r.ending}
                  className={cn(
                    'border-b last:border-0',
                    isError && 'bg-destructive/10',
                  )}
                >
                  <td className="px-3 py-2 font-medium">
                    <Badge
                      variant={
                        isError
                          ? 'destructive'
                          : isDecided
                            ? 'success'
                            : r.ending === 'running'
                              ? 'default'
                              : 'secondary'
                      }
                      className="text-[11px]"
                    >
                      {r.label}
                    </Badge>
                  </td>
                  <td
                    className={cn(
                      'tabular-nums px-3 py-2 text-right',
                      isError && r.mp > 0 && 'text-destructive font-semibold',
                    )}
                  >
                    {formatNumber(r.mp)}
                  </td>
                  <td className="text-muted-foreground tabular-nums px-3 py-2 text-right">
                    {mpTotal > 0 ? formatPct((r.mp / mpTotal) * 100) : '—'}
                  </td>
                  <td
                    className={cn(
                      'tabular-nums px-3 py-2 text-right',
                      isError && r.sp > 0 && 'text-destructive font-semibold',
                    )}
                  >
                    {formatNumber(r.sp)}
                  </td>
                  <td className="text-muted-foreground tabular-nums px-3 py-2 text-right">
                    {spTotal > 0 ? formatPct((r.sp / spTotal) * 100) : '—'}
                  </td>
                  <td
                    className={cn(
                      'tabular-nums px-3 py-2 text-right font-semibold',
                      isError && 'text-destructive',
                    )}
                  >
                    {formatNumber(r.total)}
                  </td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}

export function GameplayPage() {
  const { filters } = useFilters()

  const metaQuery = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
  })

  const gameplayQuery = useQuery({
    queryKey: ['gameplay', filters],
    queryFn: () => getGameplay(filters),
  })

  const meta = metaQuery.data
  const data = gameplayQuery.data
  const loading = gameplayQuery.isPending
  const errorMessage =
    gameplayQuery.error instanceof ApiError
      ? gameplayQuery.error.message
      : gameplayQuery.error
        ? 'Failed to load gameplay metrics.'
        : null

  const resolveRows = React.useCallback(
    (rows: AuthBalanceRow[] | undefined): ResolvedBalanceRow[] => {
      if (!rows) return []
      return rows.map((r) => {
        const empireLabel = resolveEmpireName(meta, r.empire)
        const leaderLabel = resolveLeaderName(meta, r.leader, r.empire)
        return {
          ...r,
          empireLabel,
          leaderLabel,
          comboLabel: `${empireLabel} — ${leaderLabel}`,
        }
      })
    },
    [meta],
  )

  const pvpRows = React.useMemo(
    () => resolveRows(data?.authoritative_pvp),
    [data?.authoritative_pvp, resolveRows],
  )
  const pveRows = React.useMemo(
    () => resolveRows(data?.authoritative_pve),
    [data?.authoritative_pve, resolveRows],
  )

  const balanceColumns = React.useMemo<ColumnDef<ResolvedBalanceRow, unknown>[]>(
    () => [
      {
        accessorKey: 'empireLabel',
        header: 'Empire',
        cell: ({ row }) => (
          <div className="min-w-[120px]">
            <div className="font-medium">{row.original.empireLabel}</div>
            <div className="text-muted-foreground text-[11px]">
              {row.original.leaderLabel}
            </div>
          </div>
        ),
      },
      {
        accessorKey: 'matches',
        header: 'Matches',
        cell: ({ row }) => (
          <span className="tabular-nums font-medium">
            {formatNumber(row.original.matches)}
          </span>
        ),
      },
      {
        accessorKey: 'wins',
        header: 'Wins',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.wins)}</span>
        ),
      },
      {
        accessorKey: 'defeats',
        header: 'Defeats',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.defeats)}
          </span>
        ),
      },
      {
        accessorKey: 'win_rate_pct',
        header: 'Win %',
        cell: ({ row }) => (
          <WinRatePill
            value={row.original.win_rate_pct}
            decided={row.original.wins + row.original.defeats}
          />
        ),
      },
      {
        accessorKey: 'resign_pct',
        header: 'Resign %',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatPct(row.original.resign_pct)}
          </span>
        ),
      },
      {
        accessorKey: 'left',
        header: 'Left',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.left)}</span>
        ),
      },
      {
        accessorKey: 'avg_minutes',
        header: 'Avg Dur',
        cell: ({ row }) => (
          <span className="tabular-nums whitespace-nowrap">
            {row.original.avg_minutes !== null
              ? formatDuration(row.original.avg_minutes * 60)
              : '—'}
          </span>
        ),
      },
      {
        accessorKey: 'avg_age',
        header: 'Avg Age',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_age, { decimals: 1 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_population',
        header: 'Avg Pop',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_population, { decimals: 0 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_army',
        header: 'Avg Army',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_army, { decimals: 0 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_land',
        header: 'Avg Land',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_land, { decimals: 0 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_income',
        header: 'Avg Income',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_income, { decimals: 0 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_wonders',
        header: 'Wonders',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_wonders, { decimals: 1 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_goals',
        header: 'Goals',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_goals, { decimals: 1 })}
          </span>
        ),
      },
      {
        accessorKey: 'avg_loot',
        header: 'Loot',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.avg_loot, { decimals: 0 })}
          </span>
        ),
      },
    ],
    [],
  )

  const tallyColumns = React.useMemo<ColumnDef<TallyRow, unknown>[]>(
    () => [
      {
        accessorKey: 'label',
        header: 'Name',
        cell: ({ row }) => (
          <span className="font-medium">{row.original.label}</span>
        ),
      },
      {
        accessorKey: 'started',
        header: 'Started',
        cell: ({ row }) => (
          <span className="tabular-nums font-medium">
            {formatNumber(row.original.started)}
          </span>
        ),
      },
      {
        accessorKey: 'won',
        header: 'Won',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.won)}</span>
        ),
      },
      {
        accessorKey: 'lost',
        header: 'Lost',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.lost)}</span>
        ),
      },
      {
        accessorKey: 'left',
        header: 'Left (any cause)',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.left)}</span>
        ),
      },
      {
        accessorKey: 'open',
        header: 'No end report',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.open)}</span>
        ),
      },
      {
        accessorKey: 'win_rate_pct',
        header: 'Win %',
        cell: ({ row }) => (
          <WinRatePill
            value={row.original.win_rate_pct}
            decided={row.original.won + row.original.lost}
          />
        ),
      },
      {
        accessorKey: 'resign_rate_pct',
        header: 'Resign %',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatPct(row.original.resign_rate_pct)}
          </span>
        ),
      },
      {
        accessorKey: 'median_minutes',
        header: 'Median Min',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {row.original.median_minutes !== null
              ? `${formatNumber(row.original.median_minutes, { decimals: 1 })}m`
              : '—'}
          </span>
        ),
      },
    ],
    [],
  )

  const empireLeaderColumns = React.useMemo<
    ColumnDef<ResolvedEmpireLeaderRow, unknown>[]
  >(
    () => [
      {
        accessorKey: 'label',
        header: 'Empire × Leader',
        cell: ({ row }) => (
          <div>
            <span className="font-medium">{row.original.empireLabel}</span>
            <span className="text-muted-foreground"> · </span>
            <span>{row.original.leaderLabel}</span>
          </div>
        ),
      },
      {
        accessorKey: 'started',
        header: 'Started',
        cell: ({ row }) => (
          <span className="tabular-nums font-medium">
            {formatNumber(row.original.started)}
          </span>
        ),
      },
      {
        accessorKey: 'won',
        header: 'Won',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.won)}</span>
        ),
      },
      {
        accessorKey: 'lost',
        header: 'Lost',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.lost)}</span>
        ),
      },
      {
        accessorKey: 'win_rate_pct',
        header: 'Win %',
        cell: ({ row }) => (
          <WinRatePill
            value={row.original.win_rate_pct}
            decided={row.original.won + row.original.lost}
          />
        ),
      },
      {
        accessorKey: 'median_minutes',
        header: 'Median Min',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {row.original.median_minutes !== null
              ? `${formatNumber(row.original.median_minutes, { decimals: 1 })}m`
              : '—'}
          </span>
        ),
      },
    ],
    [],
  )

  const prepareTally = React.useCallback(
    (
      rows: TallyRow[] | undefined,
      category:
        | 'empires'
        | 'leaders'
        | 'maps'
        | 'openings'
        | 'modes'
        | 'difficulties'
        | 'victories'
        | 'plain',
    ) => {
      const resolved = (rows ?? []).map((r) => ({
        ...r,
        label: resolveTallyLabel(meta, category, r),
      }))
      const total = resolved.reduce((s, r) => s + r.started, 0)
      const bars: PickBarPoint[] = resolved.map((r) => ({
        label: r.label,
        started: r.started,
        sharePct: total > 0 ? Number(((r.started / total) * 100).toFixed(1)) : 0,
      }))
      return { resolved, bars }
    },
    [meta],
  )

  const empiresTally = React.useMemo(
    () => prepareTally(data?.empires, 'empires'),
    [data?.empires, prepareTally],
  )
  const leadersTally = React.useMemo(
    () => prepareTally(data?.leaders, 'leaders'),
    [data?.leaders, prepareTally],
  )
  const mapsTally = React.useMemo(
    () => prepareTally(data?.maps, 'maps'),
    [data?.maps, prepareTally],
  )
  const openingsTally = React.useMemo(
    () => prepareTally(data?.openings, 'openings'),
    [data?.openings, prepareTally],
  )
  const modesTally = React.useMemo(
    () => prepareTally(data?.modes, 'modes'),
    [data?.modes, prepareTally],
  )
  const difficultiesTally = React.useMemo(
    () => prepareTally(data?.difficulties, 'difficulties'),
    [data?.difficulties, prepareTally],
  )
  const victoriesTally = React.useMemo(
    () => prepareTally(data?.victories, 'victories'),
    [data?.victories, prepareTally],
  )
  const opponentsTally = React.useMemo(
    () => prepareTally(data?.opponents, 'plain'),
    [data?.opponents, prepareTally],
  )
  const humansTally = React.useMemo(
    () => prepareTally(data?.humans, 'plain'),
    [data?.humans, prepareTally],
  )

  const empireLeadersResolved = React.useMemo(() => {
    const raw = data?.empire_leaders ?? []
    const rows: ResolvedEmpireLeaderRow[] = raw.map((r) => {
      const empireLabel = resolveEmpireName(meta, r.empire)
      const leaderLabel = resolveLeaderName(meta, r.leader, r.empire)
      return {
        key: `${r.empire}:${r.leader}`,
        empireLabel,
        leaderLabel,
        label: `${empireLabel} · ${leaderLabel}`,
        started: r.started,
        won: r.won,
        lost: r.lost,
        win_rate_pct: r.win_rate_pct,
        median_minutes: r.median_minutes,
      }
    })
    const total = rows.reduce((s, r) => s + r.started, 0)
    const bars: PickBarPoint[] = rows.map((r) => ({
      label: r.label,
      started: r.started,
      sharePct: total > 0 ? Number(((r.started / total) * 100).toFixed(1)) : 0,
    }))
    return { rows, bars }
  }, [data?.empire_leaders, meta])

  const rules = data?.rules

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-lg font-semibold tracking-tight">
          Gameplay &amp; Balance
        </h1>
        <p className="text-muted-foreground text-xs">
          Authoritative empire &amp; leader balance, setup splits, telemetry pick rates, and age progression.
        </p>
      </div>

      {errorMessage && (
        <Alert variant="destructive">
          <AlertTriangle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {/* Rules & Setup Summary Strip */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <SplitSummaryCard
          title="Requirements"
          icon={CheckCircle2}
          leftLabel="On"
          leftValue={rules?.requirements_on ?? 0}
          rightLabel="Off"
          rightValue={rules?.requirements_off ?? 0}
          loading={loading}
        />
        <SplitSummaryCard
          title="Goals"
          icon={Crown}
          leftLabel="On"
          leftValue={rules?.goals_on ?? 0}
          rightLabel="Off"
          rightValue={rules?.goals_off ?? 0}
          loading={loading}
        />
        <SplitSummaryCard
          title="Match Setup"
          icon={Zap}
          leftLabel="Quick Battle"
          leftValue={rules?.quick_battle ?? 0}
          rightLabel="Custom"
          rightValue={rules?.custom_setup ?? 0}
          loading={loading}
        />
        <Card className="gap-2 py-3.5">
          <CardContent className="space-y-1.5 px-4">
            <div className="flex items-center justify-between gap-2">
              <span className="text-muted-foreground inline-flex items-center gap-1.5 text-xs font-medium">
                <Terminal className="size-3.5" />
                Developer Console Used
              </span>
              {!loading && (rules?.console_used ?? 0) > 0 && (
                <Badge variant="warning" className="text-[10px]">
                  Excluded
                </Badge>
              )}
            </div>
            {loading ? (
              <Skeleton className="h-7 w-20" />
            ) : (
              <div className="tabular-nums text-2xl font-semibold tracking-tight">
                {formatNumber(rules?.console_used ?? 0)}
              </div>
            )}
            <p className="text-muted-foreground text-[11px]">
              Matches with console commands are omitted from authoritative balance.
            </p>
          </CardContent>
        </Card>
      </div>

      <DropOffCard data={data?.drop_off} loading={loading} error={errorMessage} />

      <GameplayActivityCard
        data={data}
        ages={meta?.ages}
        mode={filters.mode}
        loading={loading}
        error={errorMessage}
      />

      {/* Authoritative Balance Section */}
      <ChartCard
        title="Authoritative Match Balance"
        description="Server-recorded matches and player outcomes (excluding console-modified matches)."
        action={<LowSampleHint />}
        loading={loading}
        error={errorMessage}
        skeletonHeight={320}
      >
        <Tabs defaultValue="pvp">
          <TabsList className="flex-wrap h-auto">
            <TabsTrigger value="pvp">
              PvP (Multiplayer Humans)
              <Badge variant="secondary" className="ml-1 tabular-nums text-[10px]">
                {pvpRows.length}
              </Badge>
            </TabsTrigger>
            <TabsTrigger value="pve">
              PvE (Single-Player &amp; vs AI)
              <Badge variant="secondary" className="ml-1 tabular-nums text-[10px]">
                {pveRows.length}
              </Badge>
            </TabsTrigger>
            <TabsTrigger value="endings">Match Endings</TabsTrigger>
          </TabsList>

          <TabsContent value="pvp" className="space-y-5 pt-2">
            <EmpireWinRateChart rows={pvpRows} />
            <DataTable
              columns={balanceColumns}
              data={pvpRows}
              initialSorting={[{ id: 'matches', desc: true }]}
              searchable
              searchPlaceholder="Filter empire or leader..."
              pageSize={15}
              isRowDimmed={(r) => r.matches < 10}
              toolbarExtra={<LowSampleHint />}
              emptyMessage="No authoritative PvP matches recorded for this period."
            />
          </TabsContent>

          <TabsContent value="pve" className="space-y-5 pt-2">
            <EmpireWinRateChart rows={pveRows} />
            <DataTable
              columns={balanceColumns}
              data={pveRows}
              initialSorting={[{ id: 'matches', desc: true }]}
              searchable
              searchPlaceholder="Filter empire or leader..."
              pageSize={15}
              isRowDimmed={(r) => r.matches < 10}
              toolbarExtra={<LowSampleHint />}
              emptyMessage="No authoritative PvE matches recorded for this period."
            />
          </TabsContent>

          <TabsContent value="endings" className="pt-2">
            <EndingsBreakdown endings={data?.authoritative_endings ?? []} />
          </TabsContent>
        </Tabs>
      </ChartCard>

      {/* Telemetry Match Breakdown Tabs */}
      <ChartCard
        title="Telemetry Match Breakdown"
        description="Client telemetry pick rates, win/resign rates, and median match lengths across setup dimensions."
        action={<LowSampleHint />}
        loading={loading}
        error={errorMessage}
        skeletonHeight={320}
      >
        <Tabs defaultValue="empires">
          <TabsList className="h-auto w-full flex-wrap justify-start">
            <TabsTrigger value="empires" className="flex-none">
              Empires
            </TabsTrigger>
            <TabsTrigger value="leaders" className="flex-none">
              Leaders
            </TabsTrigger>
            <TabsTrigger value="empire_leaders" className="flex-none">
              Empire × Leader
            </TabsTrigger>
            <TabsTrigger value="maps" className="flex-none">
              Maps
            </TabsTrigger>
            <TabsTrigger value="openings" className="flex-none">
              Openings
            </TabsTrigger>
            <TabsTrigger value="modes" className="flex-none">
              Modes
            </TabsTrigger>
            <TabsTrigger value="difficulties" className="flex-none">
              Difficulties
            </TabsTrigger>
            <TabsTrigger value="victories" className="flex-none">
              Victory
            </TabsTrigger>
            <TabsTrigger value="players" className="flex-none">
              Opponents &amp; Humans
            </TabsTrigger>
          </TabsList>

          {(
            [
              ['empires', empiresTally, 'Empire pick rate', 'var(--chart-1)'],
              ['leaders', leadersTally, 'Leader pick rate', 'var(--chart-4)'],
              ['maps', mapsTally, 'Map pick rate', 'var(--chart-2)'],
              ['openings', openingsTally, 'Opening pick rate', 'var(--chart-3)'],
              ['modes', modesTally, 'Mode pick rate', 'var(--chart-6)'],
              [
                'difficulties',
                difficultiesTally,
                'Difficulty pick rate',
                'var(--chart-5)',
              ],
              ['victories', victoriesTally, 'Victory condition pick rate', 'var(--chart-1)'],
            ] as const
          ).map(([tabKey, tally, ariaLabel, color]) => (
            <TabsContent key={tabKey} value={tabKey} className="space-y-4 pt-2">
              <PickRateChart
                rows={tally.bars}
                ariaLabel={ariaLabel}
                color={color}
              />
              <DataTable
                columns={tallyColumns}
                data={tally.resolved}
                initialSorting={[{ id: 'started', desc: true }]}
                searchable={tally.resolved.length > 8}
                searchPlaceholder={`Filter ${tabKey}...`}
                pageSize={15}
                isRowDimmed={(r) => r.started < 10}
                toolbarExtra={<LowSampleHint />}
              />
            </TabsContent>
          ))}

          <TabsContent value="empire_leaders" className="space-y-4 pt-2">
            <PickRateChart
              rows={empireLeadersResolved.bars}
              ariaLabel="Empire and leader combo pick rate"
              color="var(--chart-4)"
            />
            <DataTable
              columns={empireLeaderColumns}
              data={empireLeadersResolved.rows}
              initialSorting={[{ id: 'started', desc: true }]}
              searchable
              searchPlaceholder="Filter empire or leader..."
              pageSize={15}
              isRowDimmed={(r) => r.started < 10}
              toolbarExtra={<LowSampleHint />}
            />
          </TabsContent>

          <TabsContent value="players" className="space-y-6 pt-2">
            <div className="grid grid-cols-1 gap-6 xl:grid-cols-2">
              <div className="min-w-0 space-y-3">
                <h3 className="text-xs font-semibold">AI Opponents</h3>
                <PickRateChart
                  rows={opponentsTally.bars}
                  ariaLabel="AI opponents distribution"
                  color="var(--chart-3)"
                />
                <DataTable
                  columns={tallyColumns}
                  data={opponentsTally.resolved}
                  initialSorting={[{ id: 'started', desc: true }]}
                  pageSize={12}
                  isRowDimmed={(r) => r.started < 10}
                  toolbarExtra={<LowSampleHint />}
                />
              </div>
              <div className="min-w-0 space-y-3">
                <h3 className="text-xs font-semibold">Human Players</h3>
                <PickRateChart
                  rows={humansTally.bars}
                  ariaLabel="Human players distribution"
                  color="var(--chart-6)"
                />
                <DataTable
                  columns={tallyColumns}
                  data={humansTally.resolved}
                  initialSorting={[{ id: 'started', desc: true }]}
                  pageSize={12}
                  isRowDimmed={(r) => r.started < 10}
                  toolbarExtra={<LowSampleHint />}
                />
              </div>
            </div>
          </TabsContent>
        </Tabs>
      </ChartCard>

      {/* Ages Reached Chart */}
      <ChartCard
        title="Ages Reached"
        description="Distribution of highest age reached across matches."
        loading={loading}
        error={errorMessage}
        empty={!loading && (data?.ages.length ?? 0) === 0}
        emptyMessage="No age progression data recorded for this period."
        skeletonHeight={260}
      >
        <AgesChart ages={data?.ages ?? []} />
      </ChartCard>
    </div>
  )
}

export default GameplayPage
