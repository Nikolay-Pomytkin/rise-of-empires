import * as React from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  AlertCircle,
  ArrowLeft,
  Bot,
  Check,
  CheckCircle2,
  Copy,
  Crown,
  Download,
  Laptop,
  ShieldBan,
  Terminal,
} from 'lucide-react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { ChartCard } from '@/components/chart-card'
import { KpiCard } from '@/components/kpi-card'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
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
  createExclusion,
  getAccountDetail,
  getMeta,
  replayDownloadUrl,
} from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatHours,
  formatNumber,
  formatPct,
  formatRelativeTime,
  labelFor,
} from '@/lib/format'
import type { AdminMatchRow } from '@/lib/types'
import { cn } from '@/lib/utils'

function EndingBadge({ ending }: { ending: string }) {
  if (ending === 'decided') {
    return (
      <Badge variant="success" className="text-[11px]">
        Decided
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
  return (
    <Badge variant="secondary" className="text-[11px]">
      {labelFor(undefined, ending)}
    </Badge>
  )
}

export function AccountDetailPage() {
  const { id = '' } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const { setExclusionsOpen } = useFilters()

  const [copied, setCopied] = React.useState(false)
  const [actionMsg, setActionMsg] = React.useState<string | null>(null)
  const [actionError, setActionError] = React.useState<string | null>(null)
  const [excludingKey, setExcludingKey] = React.useState<string | null>(null)

  const metaQuery = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
  })
  const meta = metaQuery.data

  const detailQuery = useQuery({
    queryKey: ['account-detail', id],
    queryFn: () => getAccountDetail(id),
    enabled: Boolean(id),
  })

  const data = detailQuery.data
  const account = data?.account
  const telemetry = data?.telemetry
  const loading = detailQuery.isPending

  const errorMessage =
    detailQuery.error instanceof ApiError
      ? detailQuery.error.message
      : detailQuery.error
        ? 'Failed to load account details.'
        : null

  const excludedEmails = React.useMemo(() => {
    const set = new Set<string>()
    for (const ex of meta?.exclusions ?? []) {
      if (ex.kind === 'email') set.add(ex.value.toLowerCase())
    }
    return set
  }, [meta?.exclusions])

  const excludedInstalls = React.useMemo(() => {
    const set = new Set<string>()
    for (const ex of meta?.exclusions ?? []) {
      if (ex.kind === 'install') set.add(ex.value.toLowerCase())
    }
    return set
  }, [meta?.exclusions])

  const emailIsExcluded = Boolean(
    account?.email && excludedEmails.has(account.email.toLowerCase()),
  )

  const excludeMutation = useMutation({
    mutationFn: createExclusion,
    onMutate: (vars) => {
      setExcludingKey(`${vars.kind}:${vars.value}`)
      setActionError(null)
      setActionMsg(null)
    },
    onSuccess: (entry) => {
      setActionMsg(
        `Added ${entry.kind} exclusion (${entry.value}). Dashboard stats will update automatically.`,
      )
      void queryClient.invalidateQueries({ queryKey: ['meta'] })
      void queryClient.invalidateQueries()
    },
    onError: (err) => {
      setActionError(
        err instanceof ApiError ? err.message : 'Failed to add exclusion.',
      )
    },
    onSettled: () => {
      setExcludingKey(null)
    },
  })

  function handleExcludeEmail() {
    if (!account?.email) {
      setExclusionsOpen(true)
      return
    }
    excludeMutation.mutate({
      kind: 'email',
      value: account.email,
      note: `Account ${account.id.slice(0, 8)}`,
    })
  }

  function handleExcludeInstall(installId: string) {
    excludeMutation.mutate({
      kind: 'install',
      value: installId,
      note: account?.email
        ? `Install for ${account.email}`
        : `Guest ${id.slice(0, 8)}`,
    })
  }

  function copyUuid() {
    if (!id) return
    void navigator.clipboard?.writeText(id)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1800)
  }

  const winRate =
    account && account.matches_total > 0
      ? (account.wins / account.matches_total) * 100
      : null

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" asChild>
              <Link to="/accounts">
                <ArrowLeft className="size-3.5" />
                Accounts
              </Link>
            </Button>

            {loading ? (
              <Skeleton className="h-6 w-48" />
            ) : account?.email ? (
              <h1 className="text-lg font-semibold tracking-tight">
                {account.email}
              </h1>
            ) : (
              <div className="flex items-center gap-2">
                <h1 className="text-lg font-semibold tracking-tight">
                  Guest Account
                </h1>
                <Badge variant="secondary">Guest</Badge>
              </div>
            )}

            {account?.email && account.email_verified_at && (
              <Badge variant="success" className="gap-1">
                <CheckCircle2 className="size-3" />
                Verified
              </Badge>
            )}

            {emailIsExcluded && (
              <Badge variant="warning" className="gap-1">
                <ShieldBan className="size-3" />
                Excluded from stats
              </Badge>
            )}
          </div>

          <div className="text-muted-foreground flex flex-wrap items-center gap-2 text-xs">
            <button
              type="button"
              onClick={copyUuid}
              className="hover:text-foreground inline-flex cursor-pointer items-center gap-1.5 rounded border px-2 py-0.5 font-mono text-[11px] transition-colors"
              title="Copy account UUID"
            >
              <span>{id}</span>
              {copied ? (
                <Check className="size-3 text-emerald-500" />
              ) : (
                <Copy className="size-3" />
              )}
            </button>
            {account && (
              <>
                <span className="tabular-nums">
                  Created {formatDateTime(account.created_at)}
                </span>
                <span>·</span>
                <span className="tabular-nums">
                  Last seen {formatRelativeTime(account.last_seen_at)} (
                  {formatDateTime(account.last_seen_at)})
                </span>
              </>
            )}
          </div>
        </div>

        {/* Quick Exclude Button */}
        {!loading && account && (
          <div className="flex items-center gap-2">
            {account.email ? (
              <Button
                variant={emailIsExcluded ? 'secondary' : 'outline'}
                size="sm"
                onClick={handleExcludeEmail}
                disabled={
                  emailIsExcluded ||
                  excludingKey === `email:${account.email}`
                }
              >
                <ShieldBan className="size-3.5" />
                {emailIsExcluded
                  ? 'Excluded from stats'
                  : excludingKey === `email:${account.email}`
                    ? 'Excluding...'
                    : 'Exclude from stats'}
              </Button>
            ) : (
              <Button
                variant="outline"
                size="sm"
                onClick={() => setExclusionsOpen(true)}
              >
                <ShieldBan className="size-3.5" />
                Manage Exclusions
              </Button>
            )}
          </div>
        )}
      </div>

      {errorMessage && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {actionError && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{actionError}</AlertDescription>
        </Alert>
      )}

      {actionMsg && (
        <Alert>
          <CheckCircle2 className="size-4 text-emerald-600 dark:text-emerald-400" />
          <AlertDescription className="text-xs">{actionMsg}</AlertDescription>
        </Alert>
      )}

      {/* Stats Summary Row */}
      <div className="grid grid-cols-2 gap-3 md:grid-cols-4 xl:grid-cols-7">
        <KpiCard
          label="Total Matches"
          value={formatNumber(account?.matches_total ?? 0)}
          subtitle={
            account
              ? `${formatNumber(account.mp_matches)} MP · ${formatNumber(account.sp_matches)} SP`
              : undefined
          }
          loading={loading}
        />
        <KpiCard
          label="Wins & Win Rate"
          value={formatNumber(account?.wins ?? 0)}
          subtitle={winRate !== null ? `${formatPct(winRate)} win rate` : 'No matches'}
          loading={loading}
        />
        <KpiCard
          label="Hours Played"
          value={
            account ? formatHours(account.seconds_played / 3600) : '—'
          }
          subtitle={
            account ? formatDuration(account.seconds_played) : undefined
          }
          loading={loading}
        />
        <KpiCard
          label="Devices"
          value={formatNumber(account?.device_count ?? 0)}
          subtitle={
            account?.platforms.length
              ? account.platforms.join(', ')
              : 'No devices'
          }
          loading={loading}
        />
        <KpiCard
          label="Linked Events"
          value={formatNumber(telemetry?.total_events ?? 0, { compact: true })}
          subtitle={
            telemetry
              ? `${telemetry.installs.length} ${telemetry.installs.length === 1 ? 'install' : 'installs'}`
              : undefined
          }
          loading={loading}
        />
        <KpiCard
          label="Median FPS"
          value={
            telemetry?.median_fps !== null && telemetry?.median_fps !== undefined
              ? formatNumber(telemetry.median_fps, { decimals: 1 })
              : '—'
          }
          subtitle="Across telemetry matches"
          loading={loading}
        />
        <KpiCard
          label="Client Errors"
          value={
            <span
              className={cn(
                (telemetry?.recent_errors ?? 0) > 0 && 'text-destructive',
              )}
            >
              {formatNumber(telemetry?.recent_errors ?? 0)}
            </span>
          }
          subtitle="Recent error reports"
          loading={loading}
        />
      </div>

      {/* 2-Column Detail Section: Devices & Linked Telemetry Profile */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* Devices Table */}
        <Card className="min-w-0">
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-sm">
              <Laptop className="size-4" />
              Linked Devices
            </CardTitle>
          </CardHeader>
          <CardContent className="min-w-0">
            {loading ? (
              <Skeleton className="h-44 w-full" />
            ) : (
              <div className="rounded-lg border">
                <Table>
                  <TableHeader>
                    <TableRow className="hover:bg-transparent">
                      <TableHead>Key Hash</TableHead>
                      <TableHead>Platform</TableHead>
                      <TableHead>Created</TableHead>
                      <TableHead>Last Seen</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {(data?.devices.length ?? 0) === 0 ? (
                      <TableRow className="hover:bg-transparent">
                        <TableCell
                          colSpan={4}
                          className="text-muted-foreground h-20 text-center text-xs"
                        >
                          No devices linked to this account.
                        </TableCell>
                      </TableRow>
                    ) : (
                      data?.devices.map((dev) => (
                        <TableRow key={`${dev.key_hash_prefix}-${dev.created_at}`}>
                          <TableCell className="font-mono text-xs">
                            {dev.key_hash_prefix.slice(0, 12)}
                          </TableCell>
                          <TableCell className="text-xs">
                            <Badge variant="outline" className="text-[11px]">
                              {dev.platform}
                            </Badge>
                          </TableCell>
                          <TableCell className="text-muted-foreground tabular-nums text-xs">
                            {formatDateTime(dev.created_at)}
                          </TableCell>
                          <TableCell className="text-xs">
                            <Tooltip>
                              <TooltipTrigger asChild>
                                <span className="tabular-nums">
                                  {formatRelativeTime(dev.last_seen_at)}
                                </span>
                              </TooltipTrigger>
                              <TooltipContent>
                                {formatDateTime(dev.last_seen_at)}
                              </TooltipContent>
                            </Tooltip>
                          </TableCell>
                        </TableRow>
                      ))
                    )}
                  </TableBody>
                </Table>
              </div>
            )}
          </CardContent>
        </Card>

        {/* Linked Telemetry Profile Card */}
        <Card className="min-w-0">
          <CardHeader>
            <CardTitle className="text-sm">Linked Telemetry Profile</CardTitle>
          </CardHeader>
          <CardContent className="space-y-4 text-xs">
            {loading ? (
              <Skeleton className="h-44 w-full" />
            ) : !telemetry ? (
              <div className="text-muted-foreground py-8 text-center">
                No telemetry profile linked to this account.
              </div>
            ) : (
              <>
                <div className="space-y-1.5">
                  <div className="text-muted-foreground text-[11px] font-medium">
                    Install IDs ({telemetry.installs.length})
                  </div>
                  {telemetry.installs.length === 0 ? (
                    <span className="text-muted-foreground">None detected</span>
                  ) : (
                    <div className="flex flex-wrap gap-1.5">
                      {telemetry.installs.map((installId) => {
                        const isExcl = excludedInstalls.has(
                          installId.toLowerCase(),
                        )
                        const isPending =
                          excludingKey === `install:${installId}`
                        return (
                          <div
                            key={installId}
                            className="bg-muted/60 inline-flex items-center gap-1.5 rounded-md border px-2 py-1"
                          >
                            <span
                              className="font-mono text-[11px]"
                              title={installId}
                            >
                              {installId.length > 16
                                ? `${installId.slice(0, 12)}…${installId.slice(-4)}`
                                : installId}
                            </span>
                            {isExcl ? (
                              <Badge
                                variant="warning"
                                className="px-1 py-0 text-[10px]"
                              >
                                Excluded
                              </Badge>
                            ) : (
                              <button
                                type="button"
                                onClick={() => handleExcludeInstall(installId)}
                                disabled={isPending}
                                className="text-muted-foreground hover:text-foreground inline-flex cursor-pointer items-center gap-0.5 border-l pl-1.5 text-[10px] font-medium transition-colors disabled:opacity-50"
                                title={`Exclude install ${installId} from analytics`}
                              >
                                <ShieldBan className="size-2.5" />
                                {isPending ? '...' : 'Exclude'}
                              </button>
                            )}
                          </div>
                        )
                      })}
                    </div>
                  )}
                </div>

                <div className="grid grid-cols-2 gap-3 border-t pt-3">
                  <div>
                    <div className="text-muted-foreground text-[11px] font-medium">
                      Last Game Version
                    </div>
                    <div className="mt-0.5 font-mono">
                      {telemetry.last_version
                        ? `v${telemetry.last_version}`
                        : '—'}
                    </div>
                  </div>
                  <div>
                    <div className="text-muted-foreground text-[11px] font-medium">
                      Countries
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1">
                      {telemetry.countries.length === 0 ? (
                        <span className="text-muted-foreground">—</span>
                      ) : (
                        telemetry.countries.map((c) => (
                          <Badge
                            key={c}
                            variant="secondary"
                            className="px-1.5 py-0 text-[10px]"
                          >
                            {c}
                          </Badge>
                        ))
                      )}
                    </div>
                  </div>
                </div>

                <div className="space-y-1 border-t pt-3">
                  <div className="text-muted-foreground text-[11px] font-medium">
                    Browser / OS Agents
                  </div>
                  {telemetry.agents.length === 0 ? (
                    <span className="text-muted-foreground">—</span>
                  ) : (
                    <div className="flex flex-wrap gap-1">
                      {telemetry.agents.map((a) => (
                        <Badge
                          key={a}
                          variant="outline"
                          className="font-normal text-[11px]"
                        >
                          {a}
                        </Badge>
                      ))}
                    </div>
                  )}
                </div>

                <div className="space-y-1 border-t pt-3">
                  <div className="text-muted-foreground text-[11px] font-medium">
                    GPUs Detected
                  </div>
                  {telemetry.gpus.length === 0 ? (
                    <span className="text-muted-foreground">—</span>
                  ) : (
                    <ul className="space-y-0.5">
                      {telemetry.gpus.map((gpu) => (
                        <li
                          key={gpu}
                          className="text-foreground/90 truncate font-mono text-[11px]"
                          title={gpu}
                        >
                          {gpu}
                        </li>
                      ))}
                    </ul>
                  )}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t pt-3 text-[11px]">
                  <span className="text-muted-foreground">
                    Median FPS:{' '}
                    <strong className="text-foreground tabular-nums">
                      {telemetry.median_fps !== null
                        ? formatNumber(telemetry.median_fps, { decimals: 1 })
                        : '—'}
                    </strong>
                  </span>
                  <span className="text-muted-foreground">
                    Recent Client Errors:{' '}
                    <strong
                      className={cn(
                        'tabular-nums',
                        telemetry.recent_errors > 0
                          ? 'text-destructive'
                          : 'text-foreground',
                      )}
                    >
                      {formatNumber(telemetry.recent_errors)}
                    </strong>
                  </span>
                </div>
              </>
            )}
          </CardContent>
        </Card>
      </div>

      {/* Recent Matches Table */}
      <ChartCard
        title="Recent Matches"
        description="Authoritative matches played by this account."
        loading={loading}
        error={errorMessage}
        empty={!loading && (data?.recent_matches.length ?? 0) === 0}
        emptyMessage="No recorded matches for this account."
        skeletonHeight={220}
      >
        <div className="rounded-lg border">
          <Table>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead>Started</TableHead>
                <TableHead>Kind</TableHead>
                <TableHead>Map / Opening</TableHead>
                <TableHead>Victory / Difficulty</TableHead>
                <TableHead>Players</TableHead>
                <TableHead className="text-right">Duration</TableHead>
                <TableHead>Ending</TableHead>
                <TableHead className="text-right">Replay</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {(data?.recent_matches ?? []).map((m: AdminMatchRow) => {
                const humans = m.players.filter((p) => p.human)
                const aiCount =
                  m.computers || m.players.filter((p) => !p.human).length
                return (
                  <TableRow
                    key={m.id}
                    onClick={() => navigate(`/matches/${m.id}`)}
                    className="cursor-pointer"
                  >
                    <TableCell className="whitespace-nowrap text-xs">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="tabular-nums font-medium">
                            {formatRelativeTime(m.started_at)}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent>
                          {formatDateTime(m.started_at)} UTC
                        </TooltipContent>
                      </Tooltip>
                    </TableCell>
                    <TableCell className="text-xs">
                      <div className="flex items-center gap-1">
                        <Badge
                          variant={
                            m.kind === 'multiplayer' ? 'default' : 'secondary'
                          }
                          className="text-[11px]"
                        >
                          {m.kind === 'multiplayer' ? 'MP' : 'SP'}
                        </Badge>
                        {m.console_used && (
                          <Badge
                            variant="warning"
                            className="px-1 py-0 text-[10px]"
                          >
                            <Terminal className="size-2.5" />
                          </Badge>
                        )}
                      </div>
                    </TableCell>
                    <TableCell className="text-xs">
                      <div className="font-medium">
                        {labelFor(meta?.maps, m.map)}
                      </div>
                      <div className="text-muted-foreground text-[11px]">
                        {labelFor(meta?.openings, m.opening)}
                      </div>
                    </TableCell>
                    <TableCell className="text-xs">
                      <div>{labelFor(meta?.victories, m.victory)}</div>
                      <div className="text-muted-foreground text-[11px]">
                        {labelFor(meta?.difficulties, m.difficulty)}
                      </div>
                    </TableCell>
                    <TableCell className="max-w-[300px] text-xs">
                      <div className="flex flex-wrap items-center gap-1">
                        {humans.map((p) => {
                          const isThisAccount = p.account_id === id
                          const isWinner = p.outcome === 'won'
                          return (
                            <span
                              key={p.player}
                              className={cn(
                                'bg-muted/60 inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[11px]',
                                isThisAccount && 'border-primary/40 font-semibold',
                                isWinner && 'bg-emerald-500/10',
                              )}
                            >
                              {isWinner && (
                                <Crown className="size-2.5 text-amber-500" />
                              )}
                              <span>{p.name || 'Player'}</span>
                              <span className="text-muted-foreground text-[10px]">
                                {labelFor(meta?.empires, p.empire)}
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
                    </TableCell>
                    <TableCell className="tabular-nums whitespace-nowrap text-right text-xs">
                      {formatDuration(m.seconds)}
                    </TableCell>
                    <TableCell className="text-xs">
                      <EndingBadge ending={m.ending} />
                    </TableCell>
                    <TableCell className="text-right text-xs">
                      {m.replay_bytes !== null ? (
                        <Button
                          variant="outline"
                          size="xs"
                          asChild
                          onClick={(e) => e.stopPropagation()}
                        >
                          <a href={replayDownloadUrl(m.id)} download>
                            <Download className="size-3" />
                            <span className="tabular-nums">
                              {formatBytes(m.replay_bytes)}
                            </span>
                          </a>
                        </Button>
                      ) : (
                        <span className="text-muted-foreground">—</span>
                      )}
                    </TableCell>
                  </TableRow>
                )
              })}
            </TableBody>
          </Table>
        </div>
      </ChartCard>
    </div>
  )
}

export default AccountDetailPage
