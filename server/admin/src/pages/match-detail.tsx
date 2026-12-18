import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import {
  colorLegend,
  defineChart,
  lineY,
  ruleX,
  text,
} from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import type { ColumnDef } from '@tanstack/react-table'
import {
  AlertCircle,
  ArrowLeft,
  Bot,
  Check,
  Clock,
  Copy,
  Crown,
  Download,
  Terminal,
  User,
} from 'lucide-react'
import { Link, useParams } from 'react-router-dom'
import { ChartCard } from '@/components/chart-card'
import { DataTable } from '@/components/data-table'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import {
  ApiError,
  getMatchDetail,
  getMeta,
  replayDownloadUrl,
} from '@/lib/api'
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatNumber,
  labelFor,
} from '@/lib/format'
import type {
  AdminMatchPlayer,
  MatchTimeline,
  MetaResponse,
} from '@/lib/types'

type TimelineMetric = 'population' | 'army' | 'land' | 'income'

const METRIC_LABELS: Record<TimelineMetric, string> = {
  population: 'Population',
  army: 'Army',
  land: 'Land',
  income: 'Income',
}

function resolveLeader(
  meta: MetaResponse | undefined,
  empireId: string,
  leaderId: string,
): string {
  const emp = meta?.empires.find((e) => e.id === empireId)
  const found = emp?.leaders.find((l) => l.id === leaderId)
  if (found) return found.name
  for (const e of meta?.empires ?? []) {
    const l = e.leaders.find((x) => x.id === leaderId)
    if (l) return l.name
  }
  return labelFor(undefined, leaderId)
}

function resolveAgeName(meta: MetaResponse | undefined, ageOrder: number): string {
  const found = meta?.ages.find((a) => a.order === ageOrder)
  return found ? `${found.order}. ${found.name}` : `Age ${ageOrder}`
}

function EndingBadge({ ending }: { ending: string }) {
  if (ending === 'decided') return <Badge variant="success">Decided</Badge>
  if (ending === 'server_error')
    return <Badge variant="destructive">Server error</Badge>
  if (ending === 'running') {
    return (
      <Badge
        variant="outline"
        className="border-blue-500/30 bg-blue-500/15 text-blue-700 dark:text-blue-400"
      >
        <span className="size-1.5 animate-pulse rounded-full bg-blue-500" />
        Running
      </Badge>
    )
  }
  if (ending === 'server_shutdown')
    return <Badge variant="warning">Shutdown</Badge>
  return <Badge variant="secondary">{labelFor(undefined, ending)}</Badge>
}

function OutcomeBadge({
  outcome,
  resigned,
}: {
  outcome: string
  resigned: boolean
}) {
  const variant =
    outcome === 'won'
      ? 'success'
      : outcome === 'defeated'
        ? 'destructive'
        : outcome === 'resigned' || outcome === 'left'
          ? 'warning'
          : 'secondary'
  return (
    <div className="flex items-center gap-1">
      <Badge variant={variant} className="text-[11px]">
        {outcome === 'won' && <Crown className="size-3" />}
        {labelFor(undefined, outcome)}
      </Badge>
      {resigned && outcome !== 'resigned' && (
        <Badge variant="outline" className="text-[10px]">
          Resigned
        </Badge>
      )}
    </div>
  )
}

interface TimelinePoint {
  minute: number
  value: number
  playerLabel: string
}

interface AgeMarkerPoint {
  minute: number
  yPos: number
  label: string
}

function MatchTimelineChart({
  timeline,
  players,
  meta,
}: {
  timeline: MatchTimeline
  players: AdminMatchPlayer[]
  meta?: MetaResponse
}) {
  const [metric, setMetric] = React.useState<TimelineMetric>('population')
  const [selectedPlayer, setSelectedPlayer] = React.useState<'all' | number>(
    'all',
  )
  const [showAges, setShowAges] = React.useState(true)

  const playerLabelMap = React.useMemo(() => {
    const map = new Map<number, string>()
    for (const p of players) {
      const emp = labelFor(meta?.empires, p.empire)
      const tag = p.name || `P${p.player}`
      map.set(p.player, `#${p.player} ${tag} (${emp})`)
    }
    return map
  }, [players, meta])

  const filteredSeries = React.useMemo(() => {
    if (selectedPlayer === 'all') return timeline.series
    return timeline.series.filter((s) => s.player === selectedPlayer)
  }, [timeline.series, selectedPlayer])

  const { points, ageMarkers } = React.useMemo(() => {
    const pts: TimelinePoint[] = []
    let maxVal = 0
    const stepMins = Math.max(1, timeline.interval_seconds) / 60

    for (const series of filteredSeries) {
      const label =
        playerLabelMap.get(series.player) ?? `Player #${series.player}`
      const values = series[metric] ?? []
      for (let i = 0; i < values.length; i++) {
        const v = values[i] ?? 0
        if (v > maxVal) maxVal = v
        pts.push({
          minute: Number((i * stepMins).toFixed(2)),
          value: v,
          playerLabel: label,
        })
      }
    }

    // Age markers: when a single player is selected, show all their age-ups;
    // when 'all' is selected, show the first time each age was reached so lines stay clean.
    const markers: AgeMarkerPoint[] = []
    if (showAges && maxVal > 0) {
      if (selectedPlayer === 'all') {
        const earliestByAge = new Map<number, number>()
        for (const series of filteredSeries) {
          for (const a of series.ages ?? []) {
            const existing = earliestByAge.get(a.age)
            if (existing === undefined || a.at_seconds < existing) {
              earliestByAge.set(a.age, a.at_seconds)
            }
          }
        }
        const sorted = Array.from(earliestByAge.entries()).sort(
          (a, b) => a[1] - b[1],
        )
        sorted.forEach(([ageOrder, secs], idx) => {
          const found = meta?.ages.find((a) => a.order === ageOrder)
          markers.push({
            minute: Number((secs / 60).toFixed(2)),
            yPos: maxVal * (0.96 - (idx % 3) * 0.09),
            label: found ? found.name : `Age ${ageOrder}`,
          })
        })
      } else {
        const series = filteredSeries[0]
        const sorted = [...(series?.ages ?? [])].sort(
          (a, b) => a.at_seconds - b.at_seconds,
        )
        sorted.forEach((a, idx) => {
          const found = meta?.ages.find((m) => m.order === a.age)
          markers.push({
            minute: Number((a.at_seconds / 60).toFixed(2)),
            yPos: maxVal * (0.96 - (idx % 3) * 0.09),
            label: found ? found.name : `Age ${a.age}`,
          })
        })
      }
    }

    return { points: pts, ageMarkers: markers }
  }, [filteredSeries, metric, timeline.interval_seconds, playerLabelMap, showAges, selectedPlayer, meta])

  const definition = React.useMemo(() => {
    if (points.length === 0) return null
    const marks = [
      ...(ageMarkers.length > 0
        ? [
            ruleX(ageMarkers, {
              x: 'minute',
              stroke: 'var(--muted-foreground)',
              strokeDasharray: '3 3',
              strokeWidth: 1,
              strokeOpacity: 0.65,
            }),
            text(ageMarkers, {
              x: 'minute',
              y: 'yPos',
              text: 'label',
              fill: 'var(--muted-foreground)',
              fontSize: 10,
              anchor: 'start',
              dx: 4,
            }),
          ]
        : []),
      lineY(points, {
        x: 'minute',
        y: 'value',
        z: 'playerLabel',
        color: 'playerLabel',
        strokeWidth: 2,
      }),
    ]

    return defineChart({
      marks,
      color: {
        legend: colorLegend({ placement: 'top' }),
      },
      scales: {
        x: {
          scale: scaleLinear,
          nice: true,
          grid: true,
          axis: {
            ticks: {
              format: (v) => `${v}m`,
            },
            label: 'Match elapsed time (minutes)',
          },
        },
        y: {
          scale: scaleLinear,
          nice: true,
          grid: true,
          axis: {
            label: METRIC_LABELS[metric],
          },
        },
      },
      margin: { top: 14, right: 20, bottom: 40, left: 60 },
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as TimelinePoint | undefined
          if (!d || typeof d.value !== 'number') return ''
          return `${d.playerLabel} @ ${d.minute.toFixed(1)}m: ${formatNumber(d.value)}`
        },
      },
    })
  }, [points, ageMarkers, metric])

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Tabs
          value={metric}
          onValueChange={(v) => setMetric(v as TimelineMetric)}
        >
          <TabsList>
            <TabsTrigger value="population">Population</TabsTrigger>
            <TabsTrigger value="army">Army</TabsTrigger>
            <TabsTrigger value="land">Land</TabsTrigger>
            <TabsTrigger value="income">Income</TabsTrigger>
          </TabsList>
        </Tabs>

        <div className="flex flex-wrap items-center gap-1.5">
          <Button
            variant={selectedPlayer === 'all' ? 'secondary' : 'outline'}
            size="xs"
            onClick={() => setSelectedPlayer('all')}
          >
            All players
          </Button>
          {timeline.series.map((s) => {
            const p = players.find((x) => x.player === s.player)
            const shortName = p?.name || `P${s.player}`
            return (
              <Button
                key={s.player}
                variant={selectedPlayer === s.player ? 'secondary' : 'outline'}
                size="xs"
                onClick={() => setSelectedPlayer(s.player)}
              >
                #{s.player} {shortName}
              </Button>
            )
          })}
          <Button
            variant={showAges ? 'secondary' : 'ghost'}
            size="xs"
            onClick={() => setShowAges((v) => !v)}
            className="ml-1"
          >
            {showAges ? 'Hide ages' : 'Show ages'}
          </Button>
        </div>
      </div>

      {definition ? (
        <div className="min-w-0">
          <Chart
            definition={definition}
            height={320}
            ariaLabel={`Match timeline ${METRIC_LABELS[metric]}`}
          />
          {showAges && ageMarkers.length > 0 && (
            <p className="text-muted-foreground mt-1 text-[11px]">
              Dashed vertical lines indicate{' '}
              {selectedPlayer === 'all'
                ? 'first time each age was reached across players'
                : 'age-up milestones for the selected player'}
              . Sampled every {timeline.interval_seconds}s.
            </p>
          )}
        </div>
      ) : (
        <div className="text-muted-foreground rounded-lg border border-dashed py-10 text-center text-xs">
          No timeline samples available for this selection.
        </div>
      )}
    </div>
  )
}

export function MatchDetailPage() {
  const { id = '' } = useParams<{ id: string }>()
  const [copied, setCopied] = React.useState(false)

  const metaQuery = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
  })
  const meta = metaQuery.data

  const detailQuery = useQuery({
    queryKey: ['match-detail', id],
    queryFn: () => getMatchDetail(id),
    enabled: Boolean(id),
  })

  const match = detailQuery.data
  const loading = detailQuery.isPending
  const errorMessage =
    detailQuery.error instanceof ApiError
      ? detailQuery.error.message
      : detailQuery.error
        ? 'Failed to load match details.'
        : null

  function copyId() {
    if (!id) return
    void navigator.clipboard?.writeText(id)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1800)
  }

  const scoreboardColumns = React.useMemo<
    ColumnDef<AdminMatchPlayer, unknown>[]
  >(
    () => [
      {
        accessorKey: 'player',
        header: '#',
        cell: ({ row }) => (
          <span className="text-muted-foreground tabular-nums font-mono">
            {row.original.player}
          </span>
        ),
      },
      {
        accessorKey: 'name',
        header: 'Player',
        cell: ({ row }) => {
          const p = row.original
          return (
            <div className="min-w-[140px]">
              <div className="flex items-center gap-1.5">
                {p.account_id ? (
                  <Link
                    to={`/accounts/${p.account_id}`}
                    className="font-medium hover:underline"
                  >
                    {p.name || 'Unnamed'}
                  </Link>
                ) : (
                  <span className="font-medium">{p.name || 'Unnamed'}</span>
                )}
                <Badge
                  variant={p.human ? 'secondary' : 'outline'}
                  className="gap-0.5 px-1.5 py-0 text-[10px]"
                >
                  {p.human ? (
                    <>
                      <User className="size-2.5" />
                      Human
                    </>
                  ) : (
                    <>
                      <Bot className="size-2.5" />
                      AI
                    </>
                  )}
                </Badge>
              </div>
              {p.email && (
                <div className="text-muted-foreground truncate text-[11px]">
                  {p.email}
                </div>
              )}
            </div>
          )
        },
      },
      {
        accessorKey: 'empire',
        header: 'Empire / Leader',
        cell: ({ row }) => (
          <div className="min-w-[120px]">
            <div className="font-medium">
              {labelFor(meta?.empires, row.original.empire)}
            </div>
            <div className="text-muted-foreground text-[11px]">
              {resolveLeader(meta, row.original.empire, row.original.leader)}
            </div>
          </div>
        ),
      },
      {
        accessorKey: 'outcome',
        header: 'Outcome',
        cell: ({ row }) => (
          <OutcomeBadge
            outcome={row.original.outcome}
            resigned={row.original.resigned}
          />
        ),
      },
      {
        id: 'exit_time',
        header: 'Left / Defeated',
        accessorFn: (row) => row.left_at ?? row.defeated_at ?? null,
        cell: ({ row }) => {
          const t = row.original.left_at ?? row.original.defeated_at
          return (
            <span className="text-muted-foreground tabular-nums whitespace-nowrap">
              {t !== null ? formatDuration(t) : '—'}
            </span>
          )
        },
      },
      {
        accessorKey: 'age',
        header: 'Age',
        cell: ({ row }) => (
          <span className="whitespace-nowrap">
            {resolveAgeName(meta, row.original.age)}
          </span>
        ),
      },
      {
        accessorKey: 'population',
        header: 'Pop',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.population)}
          </span>
        ),
      },
      {
        accessorKey: 'army',
        header: 'Army',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.army)}</span>
        ),
      },
      {
        accessorKey: 'land',
        header: 'Land',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.land)}</span>
        ),
      },
      {
        accessorKey: 'income',
        header: 'Income',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.income)}
          </span>
        ),
      },
      {
        accessorKey: 'wonders',
        header: 'Wonders',
        cell: ({ row }) => (
          <span className="tabular-nums">
            {formatNumber(row.original.wonders)}
          </span>
        ),
      },
      {
        accessorKey: 'goals',
        header: 'Goals',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.goals)}</span>
        ),
      },
      {
        accessorKey: 'loot',
        header: 'Loot',
        cell: ({ row }) => (
          <span className="tabular-nums">{formatNumber(row.original.loot)}</span>
        ),
      },
    ],
    [meta],
  )

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" asChild>
              <Link to="/matches">
                <ArrowLeft className="size-3.5" />
                Matches
              </Link>
            </Button>
            <h1 className="text-lg font-semibold tracking-tight">
              Match Detail
            </h1>
            {match && (
              <>
                <Badge
                  variant={
                    match.kind === 'multiplayer' ? 'default' : 'secondary'
                  }
                >
                  {match.kind === 'multiplayer' ? 'Multiplayer' : 'Single-Player'}
                </Badge>
                <EndingBadge ending={match.ending} />
                {match.console_used && (
                  <Badge variant="warning" className="gap-1">
                    <Terminal className="size-3" />
                    Console used
                  </Badge>
                )}
              </>
            )}
          </div>

          <div className="text-muted-foreground flex flex-wrap items-center gap-2 text-xs">
            <button
              type="button"
              onClick={copyId}
              className="hover:text-foreground inline-flex cursor-pointer items-center gap-1.5 rounded border px-2 py-0.5 font-mono text-[11px] transition-colors"
              title="Copy match UUID"
            >
              <span>{id}</span>
              {copied ? (
                <Check className="size-3 text-emerald-500" />
              ) : (
                <Copy className="size-3" />
              )}
            </button>
            {match && (
              <>
                <span className="font-mono text-[11px]">
                  v{match.game_version} · p{match.protocol_version}
                </span>
                <span>·</span>
                <span className="tabular-nums">
                  Started {formatDateTime(match.started_at)}
                </span>
                {match.ended_at && (
                  <>
                    <span>·</span>
                    <span className="tabular-nums">
                      Ended {formatDateTime(match.ended_at)}
                    </span>
                  </>
                )}
                <span>·</span>
                <span className="inline-flex items-center gap-1 tabular-nums font-medium text-foreground">
                  <Clock className="size-3" />
                  {formatDuration(match.seconds)}
                </span>
              </>
            )}
          </div>
        </div>

        {/* Replay Download Action */}
        <div className="flex flex-col items-end gap-1">
          {loading ? (
            <Skeleton className="h-9 w-44" />
          ) : match && match.replay_bytes !== null ? (
            <Button size="sm" asChild>
              <a href={replayDownloadUrl(match.id)} download>
                <Download className="size-3.5" />
                Download .rrpl Replay
                <Badge
                  variant="secondary"
                  className="ml-1 tabular-nums text-[10px]"
                >
                  {formatBytes(match.replay_bytes)}
                </Badge>
              </a>
            </Button>
          ) : (
            <div className="flex flex-col items-end gap-1">
              <Button size="sm" variant="outline" disabled>
                <Download className="size-3.5" />
                Replay unavailable
              </Button>
              <span className="text-muted-foreground text-[11px]">
                Replay expired or not recorded
              </span>
            </div>
          )}
        </div>
      </div>

      {errorMessage && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {/* Settings Pills */}
      {loading ? (
        <Skeleton className="h-14 w-full rounded-lg" />
      ) : (
        match && (
          <Card className="py-3">
            <CardContent className="flex flex-wrap items-center gap-2 px-4 text-xs">
              <Badge variant="outline">
                Map: <strong className="ml-1">{labelFor(meta?.maps, match.map)}</strong>
              </Badge>
              <Badge variant="outline">
                Opening:{' '}
                <strong className="ml-1">
                  {labelFor(meta?.openings, match.opening)}
                </strong>
              </Badge>
              <Badge variant="outline">
                Victory:{' '}
                <strong className="ml-1">
                  {labelFor(meta?.victories, match.victory)}
                </strong>
              </Badge>
              <Badge variant="outline">
                Difficulty:{' '}
                <strong className="ml-1">
                  {labelFor(meta?.difficulties, match.difficulty)}
                </strong>
              </Badge>
              <Badge variant={match.requirements ? 'secondary' : 'outline'}>
                Requirements: {match.requirements ? 'On' : 'Off'}
              </Badge>
              <Badge variant={match.goals ? 'secondary' : 'outline'}>
                Goals: {match.goals ? 'On' : 'Off'}
              </Badge>
              <Badge variant="secondary" className="tabular-nums">
                {match.humans} {match.humans === 1 ? 'human' : 'humans'} ·{' '}
                {match.computers} AI
              </Badge>
            </CardContent>
          </Card>
        )
      )}

      {/* Interactive Match Timeline */}
      <ChartCard
        title="Match Timeline"
        description="Per-player economy, military, territory, and population trajectories over match time."
        loading={loading}
        error={errorMessage}
        skeletonHeight={340}
      >
        {match?.timeline ? (
          <MatchTimelineChart
            timeline={match.timeline}
            players={match.players}
            meta={meta}
          />
        ) : (
          <div className="text-muted-foreground rounded-lg border border-dashed py-10 text-center text-xs">
            Timeline expired after 90 days or unavailable for this match.
          </div>
        )}
      </ChartCard>

      {/* Player Scoreboard Table */}
      <ChartCard
        title="Player Scoreboard"
        description="Final recorded metrics for every human and AI seat in this match."
        loading={loading}
        error={errorMessage}
        skeletonHeight={220}
      >
        <DataTable
          columns={scoreboardColumns}
          data={match?.players ?? []}
          initialSorting={[{ id: 'player', desc: false }]}
          pageSize={20}
          emptyMessage="No player rows recorded for this match."
        />
      </ChartCard>
    </div>
  )
}

export default MatchDetailPage
