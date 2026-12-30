import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import {
  AlertCircle,
  Bot,
  ChevronLeft,
  ChevronRight,
  Crown,
  Download,
  Mail,
  RotateCcw,
  Search,
  Terminal,
} from 'lucide-react'
import { useNavigate } from 'react-router-dom'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import {
  ApiError,
  getMatches,
  getMeta,
  replayDownloadUrl,
  type MatchesQueryParams,
} from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatNumber,
  formatRelativeTime,
  labelFor,
} from '@/lib/format'
import type { AdminMatchRow, MatchReport, MetaResponse } from '@/lib/types'
import { cn } from '@/lib/utils'

const ALL_VALUE = '__all__'
const PAGE_SIZE = 25

const kindLabels = new Map([
  ['multiplayer', 'MP'],
  ['single', 'SP'],
  ['tutorial', 'Tutorial'],
  ['campaign', 'Campaign battle'],
])
const exitLabels = new Map([
  ['menu', 'Returned to menu'],
  ['load', 'Loaded another game'],
  ['desktop', 'Exited to desktop'],
])

function TutorialProgress({ report, meta }: { report: MatchReport; meta?: MetaResponse }) {
  const { step, of, skipped } = report
  const title = meta?.tutorial_steps.find((s) => s.step === step)?.title
  return (
    <div className="text-muted-foreground text-[11px] whitespace-normal">
      {step ? (
        <span>
          Completed step {step}{of ? `/${of}` : ''}{title && ` · ${title}`}
        </span>
      ) : 'Progress unavailable'}
      {skipped != null && skipped > 0 && <div>Started at step {skipped + 1}</div>}
    </div>
  )
}

function EndingBadge({ ending, report }: { ending: string; report?: MatchReport }) {
  if (ending === 'decided') {
    const result = report?.result
    return (
      <Badge
        variant={result === 'lost' ? 'destructive' : result === 'draw' ? 'secondary' : 'success'}
        className="text-[11px]"
      >
        {result ? labelFor(undefined, result) : 'Decided'}
      </Badge>
    )
  }
  if (ending === 'server_error') {
    return (
      <Badge variant="destructive" className="text-[11px]">
        Server error
      </Badge>
    )
  }
  if (ending === 'running') {
    return (
      <Badge
        variant="outline"
        className="border-blue-500/30 bg-blue-500/15 text-[11px] text-blue-700 dark:text-blue-400"
      >
        <span className="size-1.5 animate-pulse rounded-full bg-blue-500" />
        Running
      </Badge>
    )
  }
  if (ending === 'server_shutdown') {
    return (
      <Badge variant="warning" className="text-[11px]">
        Shutdown
      </Badge>
    )
  }
  const reason = ending === 'left' && report?.exit ? exitLabels.get(report.exit) : undefined
  return (
    <Badge variant="secondary" className="text-[11px]">
      {ending === 'no_end' ? 'No end reported' : reason ?? labelFor(undefined, ending)}
    </Badge>
  )
}

export function MatchesPage() {
  const { filters } = useFilters()
  const navigate = useNavigate()

  const [searchInput, setSearchInput] = React.useState('')
  const [debouncedQ, setDebouncedQ] = React.useState('')
  const [kind, setKind] = React.useState('')
  const [ending, setEnding] = React.useState('')
  const [map, setMap] = React.useState('')
  const [empire, setEmpire] = React.useState('')
  const [consoleFilter, setConsoleFilter] = React.useState<'' | '0' | '1'>('')
  const [offset, setOffset] = React.useState(0)

  React.useEffect(() => {
    const id = window.setTimeout(() => {
      setDebouncedQ(searchInput.trim())
    }, 250)
    return () => window.clearTimeout(id)
  }, [searchInput])

  // Reset pagination whenever filters change
  React.useEffect(() => {
    setOffset(0)
  }, [
    filters.days,
    filters.from,
    filters.to,
    filters.platform,
    filters.version,
    filters.mode,
    filters.country,
    filters.exclude_dev,
    debouncedQ,
    kind,
    ending,
    map,
    empire,
    consoleFilter,
  ])

  const metaQuery = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
  })
  const meta = metaQuery.data

  const queryParams = React.useMemo(
    () =>
      ({
        kind: kind || undefined,
        ending: ending || undefined,
        map: map || undefined,
        empire: empire || undefined,
        version: filters.version || undefined,
        q: debouncedQ || undefined,
        console: consoleFilter || undefined,
        limit: PAGE_SIZE,
        offset,
      }) as MatchesQueryParams,
    [kind, ending, map, empire, filters.version, debouncedQ, consoleFilter, offset],
  )

  const matchesQuery = useQuery({
    queryKey: ['matches', filters, queryParams],
    queryFn: () => getMatches(filters, queryParams),
    placeholderData: (prev) => prev,
  })

  const items = matchesQuery.data?.items ?? []
  const total = matchesQuery.data?.total ?? 0
  const hasLocalFilters = Boolean(
    searchInput || kind || ending || map || empire || consoleFilter,
  )

  const errorMessage =
    matchesQuery.error instanceof ApiError
      ? matchesQuery.error.message
      : matchesQuery.error
        ? 'Failed to load matches.'
        : null

  const startIdx = total === 0 ? 0 : offset + 1
  const endIdx = Math.min(offset + PAGE_SIZE, total)
  const canPrev = offset > 0
  const canNext = offset + PAGE_SIZE < total

  function resetLocalFilters() {
    setSearchInput('')
    setDebouncedQ('')
    setKind('')
    setEnding('')
    setMap('')
    setEmpire('')
    setConsoleFilter('')
    setOffset(0)
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-2">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Matches</h1>
          <p className="text-muted-foreground text-xs">
            Tutorials and campaign battles appear when players share usage reports.
            Resuming a campaign battle counts as another attempt.
          </p>
        </div>
        {matchesQuery.data && (
          <span className="text-muted-foreground tabular-nums text-xs">
            {formatNumber(total)} matching{' '}
            {total === 1 ? 'match' : 'matches'}
          </span>
        )}
      </div>

      {/* Filter Controls Row */}
      <Card className="py-3">
        <CardContent className="flex flex-wrap items-center gap-2 px-4">
          <div className="relative min-w-[220px] flex-1 sm:max-w-xs">
            <Search className="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" />
            <Input
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search player, email, or match UUID..."
              className="h-8 pl-8 text-xs"
            />
          </div>

          <Select
            value={kind || ALL_VALUE}
            onValueChange={(v) => setKind(v === ALL_VALUE ? '' : v)}
          >
            <SelectTrigger size="sm" aria-label="Match kind" className="min-w-[120px]">
              <SelectValue placeholder="All kinds" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>All kinds</SelectItem>
              <SelectItem value="multiplayer">Multiplayer</SelectItem>
              <SelectItem value="single">Single-Player</SelectItem>
              <SelectItem value="tutorial">Tutorial</SelectItem>
              <SelectItem value="campaign">Campaign battle</SelectItem>
            </SelectContent>
          </Select>

          <Select
            value={ending || ALL_VALUE}
            onValueChange={(v) => setEnding(v === ALL_VALUE ? '' : v)}
          >
            <SelectTrigger size="sm" aria-label="Match ending" className="min-w-[130px]">
              <SelectValue placeholder="All endings" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>All endings</SelectItem>
              <SelectItem value="decided">Decided</SelectItem>
              <SelectItem value="part_complete">Part complete</SelectItem>
              <SelectItem value="resigned">Resigned</SelectItem>
              <SelectItem value="left">Left</SelectItem>
              <SelectItem value="no_end">No end reported</SelectItem>
              <SelectItem value="abandoned">Abandoned</SelectItem>
              <SelectItem value="unfinished">Unfinished</SelectItem>
              <SelectItem value="running">Running</SelectItem>
              <SelectItem value="server_error">Server error</SelectItem>
              <SelectItem value="server_shutdown">Server shutdown</SelectItem>
            </SelectContent>
          </Select>

          <Select
            value={map || ALL_VALUE}
            onValueChange={(v) => setMap(v === ALL_VALUE ? '' : v)}
          >
            <SelectTrigger size="sm" aria-label="Map filter" className="min-w-[124px]">
              <SelectValue placeholder="All maps" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>All maps</SelectItem>
              {(meta?.maps ?? []).map((m) => (
                <SelectItem key={m.id} value={m.id}>
                  {m.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select
            value={empire || ALL_VALUE}
            onValueChange={(v) => setEmpire(v === ALL_VALUE ? '' : v)}
          >
            <SelectTrigger size="sm" aria-label="Empire filter" className="min-w-[124px]">
              <SelectValue placeholder="All empires" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>All empires</SelectItem>
              {(meta?.empires ?? []).map((e) => (
                <SelectItem key={e.id} value={e.id}>
                  {e.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select
            value={consoleFilter || ALL_VALUE}
            onValueChange={(v) =>
              setConsoleFilter(v === ALL_VALUE ? '' : (v as '0' | '1'))
            }
          >
            <SelectTrigger size="sm" aria-label="Console filter" className="min-w-[124px]">
              <SelectValue placeholder="Console: All" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>Console: All</SelectItem>
              <SelectItem value="0">No console</SelectItem>
              <SelectItem value="1">Console only</SelectItem>
            </SelectContent>
          </Select>

          {hasLocalFilters && (
            <Button
              variant="ghost"
              size="xs"
              onClick={resetLocalFilters}
              className="text-muted-foreground hover:text-foreground"
            >
              <RotateCcw className="size-3" />
              Clear
            </Button>
          )}
        </CardContent>
      </Card>

      {errorMessage && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {/* Matches Table */}
      <div className="bg-card rounded-lg border">
        <Table>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead>Started</TableHead>
              <TableHead>Kind</TableHead>
              <TableHead>Map / Opening</TableHead>
              <TableHead>Victory / Difficulty</TableHead>
              <TableHead>Players / Progress</TableHead>
              <TableHead className="text-right">Duration</TableHead>
              <TableHead>Ending</TableHead>
              <TableHead className="text-right">Replay</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {matchesQuery.isPending ? (
              Array.from({ length: 8 }).map((_, i) => (
                <TableRow key={`skel-${i}`}>
                  {Array.from({ length: 8 }).map((__, j) => (
                    <TableCell key={j}>
                      <Skeleton className="h-4 w-full max-w-[120px]" />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            ) : items.length === 0 ? (
              <TableRow className="hover:bg-transparent">
                <TableCell
                  colSpan={8}
                  className="text-muted-foreground h-28 text-center text-xs"
                >
                  No matches found for the selected filters.
                </TableCell>
              </TableRow>
            ) : (
              items.map((row: AdminMatchRow) => {
                const { report } = row
                const humans = report ? [] : row.players.filter((p) => p.human)
                const empire = report && meta?.empires.find((e) => e.id === report.empire)
                const aiCount =
                  row.computers || row.players.filter((p) => !p.human).length
                return (
                  <TableRow
                    key={row.id}
                    onClick={report ? undefined : () => navigate(`/matches/${row.id}`)}
                    className={cn(
                      report ? 'hover:bg-transparent' : 'cursor-pointer',
                      matchesQuery.isFetching && 'opacity-70',
                    )}
                  >
                    <TableCell className="whitespace-nowrap text-xs">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="tabular-nums font-medium">
                            {formatRelativeTime(row.started_at)}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent>
                          {formatDateTime(row.started_at)} UTC
                        </TooltipContent>
                      </Tooltip>
                      {row.game_version && (
                        <div className="text-muted-foreground font-mono text-[10px]">
                          v{row.game_version}
                        </div>
                      )}
                    </TableCell>

                    <TableCell className="text-xs">
                      <div className="flex flex-col gap-1">
                        <Badge
                          variant={
                            row.kind === 'multiplayer' ? 'default' : 'secondary'
                          }
                          className="text-[11px]"
                        >
                          {kindLabels.get(row.kind) ?? row.kind}
                        </Badge>
                        {report && (
                          <span className="text-muted-foreground text-[11px]">
                            {report.platform === 'macos' ? 'macOS' : labelFor(undefined, report.platform)}
                          </span>
                        )}
                        {row.console_used && (
                          <Badge
                            variant="warning"
                            className="gap-0.5 px-1.5 text-[10px]"
                          >
                            <Terminal className="size-2.5" />
                            Console
                          </Badge>
                        )}
                      </div>
                    </TableCell>

                    <TableCell className="text-xs">
                      <div className="font-medium">
                        {labelFor(meta?.maps, row.map)}
                      </div>
                      <div className="text-muted-foreground text-[11px]">
                        {labelFor(meta?.openings, row.opening)}
                      </div>
                    </TableCell>

                    <TableCell className="text-xs">
                      <div>{labelFor(meta?.victories, row.victory)}</div>
                      <div className="text-muted-foreground text-[11px]">
                        {labelFor(meta?.difficulties, row.difficulty)}
                      </div>
                    </TableCell>

                    <TableCell className="max-w-[360px] text-xs">
                      <div className="flex flex-wrap items-center gap-1.5">
                        {report && (
                          <span>
                            {empire?.name ?? labelFor(undefined, report.empire)}
                            {report.leader && ` · ${labelFor(empire?.leaders, report.leader)}`}
                          </span>
                        )}
                        {humans.map((p) => {
                          const isWinner = p.outcome === 'won'
                          const empName = labelFor(meta?.empires, p.empire)
                          return (
                            <span
                              key={p.player}
                              className={cn(
                                'bg-muted/60 inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[11px]',
                                isWinner &&
                                  'border-emerald-500/30 bg-emerald-500/10',
                              )}
                            >
                              {isWinner && (
                                <Crown className="size-3 shrink-0 text-amber-500" />
                              )}
                              {p.account_id ? (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation()
                                    navigate(`/accounts/${p.account_id}`)
                                  }}
                                  className="cursor-pointer font-medium hover:underline"
                                >
                                  {p.name || 'Player'}
                                </button>
                              ) : (
                                <span className="font-medium">
                                  {p.name || 'Player'}
                                </span>
                              )}
                              {p.email && (
                                <Tooltip>
                                  <TooltipTrigger asChild>
                                    <Mail className="text-muted-foreground size-2.5 shrink-0" />
                                  </TooltipTrigger>
                                  <TooltipContent>{p.email}</TooltipContent>
                                </Tooltip>
                              )}
                              <span className="text-muted-foreground text-[10px]">
                                {empName}
                              </span>
                            </span>
                          )
                        })}
                        {aiCount > 0 && (
                          <span className="text-muted-foreground inline-flex items-center gap-0.5 text-[11px]">
                            <Bot className="size-3" />+{aiCount} AI
                          </span>
                        )}
                      </div>
                      {report && row.kind === 'tutorial' && (
                        <TutorialProgress report={report} meta={meta} />
                      )}
                    </TableCell>

                    <TableCell className="tabular-nums whitespace-nowrap text-right text-xs">
                      {row.ending === 'no_end' && row.seconds != null && '≥ '}
                      {formatDuration(row.seconds)}
                    </TableCell>

                    <TableCell className="text-xs">
                      <EndingBadge ending={row.ending} report={report} />
                      {report?.skipped_tutorial && (
                        <div className="text-muted-foreground mt-1 text-[11px]">Skipped tutorial</div>
                      )}
                    </TableCell>

                    <TableCell className="text-right text-xs">
                      {!report && row.replay_bytes !== null ? (
                        <Button
                          variant="outline"
                          size="xs"
                          asChild
                          onClick={(e) => e.stopPropagation()}
                        >
                          <a
                            href={replayDownloadUrl(row.id)}
                            download
                            title={`Download ${row.id}.rrpl`}
                          >
                            <Download className="size-3" />
                            <span className="tabular-nums">
                              {formatBytes(row.replay_bytes)}
                            </span>
                          </a>
                        </Button>
                      ) : (
                        <span className="text-muted-foreground">—</span>
                      )}
                    </TableCell>
                  </TableRow>
                )
              })
            )}
          </TableBody>
        </Table>
      </div>

      {/* Server-side Pagination */}
      <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-2 text-xs">
        <span className="tabular-nums">
          {total > 0
            ? `Showing ${formatNumber(startIdx)}–${formatNumber(endIdx)} of ${formatNumber(total)}`
            : 'Showing 0 of 0'}
        </span>
        <div className="flex items-center gap-1.5">
          <Button
            variant="outline"
            size="xs"
            onClick={() => setOffset((o) => Math.max(0, o - PAGE_SIZE))}
            disabled={!canPrev || matchesQuery.isPending}
          >
            <ChevronLeft className="size-3.5" />
            Previous
          </Button>
          <Button
            variant="outline"
            size="xs"
            onClick={() => setOffset((o) => o + PAGE_SIZE)}
            disabled={!canNext || matchesQuery.isPending}
          >
            Next
            <ChevronRight className="size-3.5" />
          </Button>
        </div>
      </div>
    </div>
  )
}

export default MatchesPage
