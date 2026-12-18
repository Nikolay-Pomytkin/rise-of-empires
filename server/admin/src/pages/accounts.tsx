import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import { barY, defineChart, ruleY } from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import type { ColumnDef } from '@tanstack/react-table'
import {
  AlertCircle,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Mail,
  RotateCcw,
  Search,
  ShieldAlert,
  Users,
} from 'lucide-react'
import { useNavigate } from 'react-router-dom'
import { ChartCard } from '@/components/chart-card'
import { DataTable } from '@/components/data-table'
import { KpiCard } from '@/components/kpi-card'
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
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import {
  ApiError,
  getAccounts,
  getSignins,
  type AccountsQueryParams,
} from '@/lib/api'
import { useFilters } from '@/lib/filters'
import {
  formatDateTime,
  formatHours,
  formatNumber,
  formatPct,
  formatRelativeTime,
} from '@/lib/format'
import type { AdminAccountRow, SigninsResponse } from '@/lib/types'
import { cn } from '@/lib/utils'

const ALL_VALUE = '__all__'
const PAGE_SIZE = 25

type SigninCodeRow = SigninsResponse['recent'][number]
type SigninDayRow = SigninsResponse['by_day'][number]

function DailySigninsChart({
  days,
  dailyCap,
}: {
  days: SigninDayRow[]
  dailyCap: number
}) {
  const definition = React.useMemo(() => {
    if (days.length === 0) return null
    const maxData = days.reduce((m, d) => Math.max(m, d.total), 0)
    const yMax = Math.max(dailyCap * 1.1, maxData * 1.15, 10)
    return defineChart({
      marks: [
        barY(days, {
          x: 'day',
          y: 'total',
          fill: (d) =>
            dailyCap > 0 && d.total >= dailyCap * 0.9
              ? 'var(--destructive)'
              : dailyCap > 0 && d.total >= dailyCap * 0.75
                ? 'var(--chart-3)'
                : 'var(--chart-1)',
          fillOpacity: 0.9,
          radius: { end: 3 },
          maxThickness: 32,
        }),
        ...(dailyCap > 0
          ? [
              ruleY([dailyCap], {
                stroke: 'var(--destructive)',
                strokeDasharray: '4 4',
                strokeWidth: 1.5,
                strokeOpacity: 0.85,
              }),
            ]
          : []),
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
          scale: scaleLinear().domain([0, Math.ceil(yMax)]),
          grid: true,
          axis: {
            label: `Emails / day (dashed cap = ${formatNumber(dailyCap)})`,
          },
        },
      },
      margin: { top: 14, right: 16, bottom: 38, left: 56 },
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as SigninDayRow
          return `${d.day}: ${formatNumber(d.total)} sent · ${formatNumber(d.used)} used · ${formatNumber(d.failed_attempts)} failed`
        },
      },
    })
  }, [days, dailyCap])

  if (!definition) return null

  return (
    <div className="min-w-0">
      <Chart
        definition={definition}
        height={250}
        ariaLabel="Daily sign-in emails sent versus daily cap"
      />
    </div>
  )
}

function AccountsDirectoryTab() {
  const navigate = useNavigate()
  const { filters } = useFilters()
  const [searchInput, setSearchInput] = React.useState('')
  const [debouncedQ, setDebouncedQ] = React.useState('')
  const [kind, setKind] = React.useState<'all' | 'signed_in' | 'guest'>('all')
  const [platform, setPlatform] = React.useState('')
  const [offset, setOffset] = React.useState(0)

  React.useEffect(() => {
    const id = window.setTimeout(() => {
      setDebouncedQ(searchInput.trim())
    }, 250)
    return () => window.clearTimeout(id)
  }, [searchInput])

  React.useEffect(() => {
    setOffset(0)
  }, [debouncedQ, kind, platform, filters.exclude_dev])

  const queryParams = React.useMemo<AccountsQueryParams>(
    () => ({
      q: debouncedQ || undefined,
      kind: kind === 'all' ? undefined : kind,
      platform: platform || undefined,
      exclude_dev: filters.exclude_dev,
      limit: PAGE_SIZE,
      offset,
    }),
    [debouncedQ, kind, platform, filters.exclude_dev, offset],
  )

  const accountsQuery = useQuery({
    queryKey: ['accounts', queryParams],
    queryFn: () => getAccounts(queryParams),
    placeholderData: (prev) => prev,
  })

  const rawItems = accountsQuery.data?.items ?? []
  const items = React.useMemo(() => {
    if (!platform) return rawItems
    return rawItems.filter((row) => row.platforms.includes(platform))
  }, [rawItems, platform])

  const total = accountsQuery.data?.total ?? 0
  const hasFilters = Boolean(searchInput || kind !== 'all' || platform)

  const errorMessage =
    accountsQuery.error instanceof ApiError
      ? accountsQuery.error.message
      : accountsQuery.error
        ? 'Failed to load accounts.'
        : null

  const startIdx = total === 0 ? 0 : offset + 1
  const endIdx = Math.min(offset + PAGE_SIZE, total)
  const canPrev = offset > 0
  const canNext = offset + PAGE_SIZE < total

  function resetFilters() {
    setSearchInput('')
    setDebouncedQ('')
    setKind('all')
    setPlatform('')
    setOffset(0)
  }

  return (
    <div className="space-y-4">
      {/* Filter Controls */}
      <Card className="py-3">
        <CardContent className="flex flex-wrap items-center gap-2 px-4">
          <div className="relative min-w-[220px] flex-1 sm:max-w-sm">
            <Search className="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" />
            <Input
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search email, player name, or account UUID..."
              className="h-8 pl-8 text-xs"
            />
          </div>

          <Select
            value={kind}
            onValueChange={(v) => setKind(v as 'all' | 'signed_in' | 'guest')}
          >
            <SelectTrigger size="sm" aria-label="Account type" className="min-w-[130px]">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="all">All accounts</SelectItem>
              <SelectItem value="signed_in">Signed in</SelectItem>
              <SelectItem value="guest">Guest</SelectItem>
            </SelectContent>
          </Select>

          <Select
            value={platform || ALL_VALUE}
            onValueChange={(v) => setPlatform(v === ALL_VALUE ? '' : v)}
          >
            <SelectTrigger size="sm" aria-label="Platform filter" className="min-w-[120px]">
              <SelectValue placeholder="All platforms" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_VALUE}>All platforms</SelectItem>
              <SelectItem value="web">Web</SelectItem>
              <SelectItem value="desktop">Desktop</SelectItem>
            </SelectContent>
          </Select>

          {hasFilters && (
            <Button
              variant="ghost"
              size="xs"
              onClick={resetFilters}
              className="text-muted-foreground hover:text-foreground"
            >
              <RotateCcw className="size-3" />
              Clear
            </Button>
          )}

          {accountsQuery.data && (
            <span className="text-muted-foreground ml-auto tabular-nums text-xs">
              {formatNumber(total)} {total === 1 ? 'account' : 'accounts'}
            </span>
          )}
        </CardContent>
      </Card>

      {errorMessage && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {/* Accounts Table */}
      <div className="bg-card rounded-lg border">
        <Table>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead>Account</TableHead>
              <TableHead>Known Names</TableHead>
              <TableHead>Platforms</TableHead>
              <TableHead className="text-right">Devices</TableHead>
              <TableHead className="text-right">Matches</TableHead>
              <TableHead className="text-right">Win Rate</TableHead>
              <TableHead className="text-right">Time Played</TableHead>
              <TableHead className="text-right">Events</TableHead>
              <TableHead>Last Seen</TableHead>
              <TableHead>Created</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {accountsQuery.isPending ? (
              Array.from({ length: 8 }).map((_, i) => (
                <TableRow key={`skel-${i}`}>
                  {Array.from({ length: 10 }).map((__, j) => (
                    <TableCell key={j}>
                      <Skeleton className="h-4 w-full max-w-[100px]" />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            ) : items.length === 0 ? (
              <TableRow className="hover:bg-transparent">
                <TableCell
                  colSpan={10}
                  className="text-muted-foreground h-28 text-center text-xs"
                >
                  No accounts match the current filters.
                </TableCell>
              </TableRow>
            ) : (
              items.map((row: AdminAccountRow) => {
                const winRate =
                  row.matches_total > 0
                    ? (row.wins / row.matches_total) * 100
                    : null
                return (
                  <TableRow
                    key={row.id}
                    onClick={() => navigate(`/accounts/${row.id}`)}
                    className={cn(
                      'cursor-pointer',
                      accountsQuery.isFetching && 'opacity-70',
                    )}
                  >
                    <TableCell className="text-xs">
                      <div className="flex items-center gap-1.5">
                        {row.email ? (
                          <span className="max-w-[200px] truncate font-medium">
                            {row.email}
                          </span>
                        ) : (
                          <Badge variant="secondary" className="text-[10px]">
                            Guest
                          </Badge>
                        )}
                        {row.email && row.email_verified_at && (
                          <Tooltip>
                            <TooltipTrigger asChild>
                              <CheckCircle2 className="size-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
                            </TooltipTrigger>
                            <TooltipContent>
                              Verified {formatDateTime(row.email_verified_at)}
                            </TooltipContent>
                          </Tooltip>
                        )}
                      </div>
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="text-muted-foreground font-mono text-[10px]">
                            {row.id.slice(0, 8)}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent className="font-mono text-[11px]">
                          {row.id}
                        </TooltipContent>
                      </Tooltip>
                    </TableCell>

                    <TableCell className="max-w-[180px] text-xs">
                      {row.names.length === 0 ? (
                        <span className="text-muted-foreground">—</span>
                      ) : (
                        <div className="flex flex-wrap items-center gap-1">
                          {row.names.slice(0, 2).map((n) => (
                            <span
                              key={n}
                              className="bg-muted max-w-[120px] truncate rounded px-1.5 py-0.5 text-[11px]"
                            >
                              {n}
                            </span>
                          ))}
                          {row.names.length > 2 && (
                            <span className="text-muted-foreground text-[11px]">
                              +{row.names.length - 2}
                            </span>
                          )}
                        </div>
                      )}
                    </TableCell>

                    <TableCell className="text-xs">
                      <div className="flex flex-wrap gap-1">
                        {row.platforms.length === 0 ? (
                          <span className="text-muted-foreground">—</span>
                        ) : (
                          row.platforms.map((p) => (
                            <Badge
                              key={p}
                              variant="outline"
                              className="px-1.5 py-0 text-[10px]"
                            >
                              {p}
                            </Badge>
                          ))
                        )}
                      </div>
                    </TableCell>

                    <TableCell className="tabular-nums text-right text-xs">
                      {formatNumber(row.device_count)}
                    </TableCell>

                    <TableCell className="tabular-nums text-right text-xs">
                      <div className="font-medium">
                        {formatNumber(row.matches_total)}
                      </div>
                      <div className="text-muted-foreground text-[10px]">
                        {formatNumber(row.mp_matches)} MP /{' '}
                        {formatNumber(row.sp_matches)} SP
                      </div>
                    </TableCell>

                    <TableCell className="tabular-nums text-right text-xs">
                      {winRate !== null ? (
                        <div>
                          <span className="font-medium">
                            {formatPct(winRate, 0)}
                          </span>
                          <div className="text-muted-foreground text-[10px]">
                            {formatNumber(row.wins)}W
                          </div>
                        </div>
                      ) : (
                        <span className="text-muted-foreground">—</span>
                      )}
                    </TableCell>

                    <TableCell className="tabular-nums whitespace-nowrap text-right text-xs">
                      {formatHours(row.seconds_played / 3600)}
                    </TableCell>

                    <TableCell className="tabular-nums text-right text-xs">
                      {formatNumber(row.linked_events, { compact: true })}
                    </TableCell>

                    <TableCell className="whitespace-nowrap text-xs">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="tabular-nums">
                            {formatRelativeTime(row.last_seen_at)}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent>
                          {formatDateTime(row.last_seen_at)}
                        </TooltipContent>
                      </Tooltip>
                    </TableCell>

                    <TableCell className="text-muted-foreground tabular-nums whitespace-nowrap text-xs">
                      {formatDateTime(row.created_at)}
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
            disabled={!canPrev || accountsQuery.isPending}
          >
            <ChevronLeft className="size-3.5" />
            Previous
          </Button>
          <Button
            variant="outline"
            size="xs"
            onClick={() => setOffset((o) => o + PAGE_SIZE)}
            disabled={!canNext || accountsQuery.isPending}
          >
            Next
            <ChevronRight className="size-3.5" />
          </Button>
        </div>
      </div>
    </div>
  )
}

function SigninsAuditTab() {
  const { filters } = useFilters()

  const signinsQuery = useQuery({
    queryKey: ['signins', filters.days],
    queryFn: () => getSignins(filters.days),
  })

  const data = signinsQuery.data
  const loading = signinsQuery.isPending
  const errorMessage =
    signinsQuery.error instanceof ApiError
      ? signinsQuery.error.message
      : signinsQuery.error
        ? 'Failed to load sign-in email audit data.'
        : null

  const nowSeconds = Math.floor(Date.now() / 1000)

  const capUtilization =
    data && data.daily_cap > 0
      ? Math.min(100, (data.today_total / data.daily_cap) * 100)
      : 0
  const capWarn = capUtilization >= 75
  const capDanger = capUtilization >= 90

  const auditColumns = React.useMemo<ColumnDef<SigninCodeRow, unknown>[]>(
    () => [
      {
        accessorKey: 'created_at',
        header: 'Time',
        cell: ({ row }) => (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="tabular-nums whitespace-nowrap">
                {formatRelativeTime(row.original.created_at, nowSeconds)}
              </span>
            </TooltipTrigger>
            <TooltipContent>
              {formatDateTime(row.original.created_at)}
            </TooltipContent>
          </Tooltip>
        ),
      },
      {
        accessorKey: 'email',
        header: 'Email',
        cell: ({ row }) => (
          <span className="font-mono text-xs">{row.original.email}</span>
        ),
      },
      {
        accessorKey: 'purpose',
        header: 'Purpose',
        cell: ({ row }) => {
          const p = row.original.purpose
          const variant =
            p === 'delete'
              ? 'destructive'
              : p === 'change'
                ? 'warning'
                : 'secondary'
          return (
            <Badge variant={variant} className="text-[11px]">
              {p}
            </Badge>
          )
        },
      },
      {
        id: 'status',
        header: 'Status',
        accessorFn: (r) =>
          r.used_at !== null
            ? 'used'
            : r.expires_at < nowSeconds
              ? 'expired'
              : 'pending',
        cell: ({ row }) => {
          const r = row.original
          if (r.used_at !== null) {
            return (
              <Tooltip>
                <TooltipTrigger asChild>
                  <Badge variant="success" className="text-[11px]">
                    Used
                  </Badge>
                </TooltipTrigger>
                <TooltipContent>
                  Used {formatDateTime(r.used_at)}
                </TooltipContent>
              </Tooltip>
            )
          }
          if (r.expires_at < nowSeconds) {
            return (
              <Badge variant="outline" className="text-muted-foreground text-[11px]">
                Expired
              </Badge>
            )
          }
          return (
            <Badge variant="warning" className="text-[11px]">
              Pending
            </Badge>
          )
        },
      },
      {
        accessorKey: 'attempts',
        header: 'Attempts',
        cell: ({ row }) => {
          const attempts = row.original.attempts
          if (attempts >= 5) {
            return (
              <Badge variant="destructive" className="tabular-nums text-[11px]">
                <ShieldAlert className="size-3" />
                {attempts}
              </Badge>
            )
          }
          if (attempts >= 3) {
            return (
              <Badge variant="warning" className="tabular-nums text-[11px]">
                {attempts}
              </Badge>
            )
          }
          return <span className="tabular-nums">{attempts}</span>
        },
      },
      {
        accessorKey: 'expires_at',
        header: 'Expires At',
        cell: ({ row }) => (
          <span className="text-muted-foreground tabular-nums whitespace-nowrap">
            {formatDateTime(row.original.expires_at)}
          </span>
        ),
      },
    ],
    [nowSeconds],
  )

  return (
    <div className="space-y-6">
      {errorMessage && (
        <Alert variant="destructive">
          <AlertCircle className="size-4" />
          <AlertDescription className="text-xs">{errorMessage}</AlertDescription>
        </Alert>
      )}

      {/* KPI Row */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Card className="gap-2 py-4">
          <CardContent className="flex h-full flex-col justify-between gap-2 px-4">
            <div className="flex items-center justify-between gap-2">
              <span className="text-muted-foreground text-xs font-medium">
                Today&apos;s Emails
              </span>
              {!loading && capWarn && (
                <Badge
                  variant={capDanger ? 'destructive' : 'warning'}
                  className="tabular-nums text-[10px]"
                >
                  {formatPct(capUtilization, 0)} cap
                </Badge>
              )}
            </div>
            {loading ? (
              <Skeleton className="h-7 w-28" />
            ) : (
              <div className="tabular-nums text-2xl font-semibold tracking-tight">
                {formatNumber(data?.today_total ?? 0)}{' '}
                <span className="text-muted-foreground text-sm font-normal">
                  / {formatNumber(data?.daily_cap ?? 0)}
                </span>
              </div>
            )}
            <div className="space-y-1">
              <div className="bg-muted h-1.5 w-full overflow-hidden rounded-full">
                <div
                  className={cn(
                    'h-full transition-all',
                    capDanger
                      ? 'bg-destructive'
                      : capWarn
                        ? 'bg-amber-500'
                        : 'bg-primary',
                  )}
                  style={{ width: `${capUtilization}%` }}
                />
              </div>
              <div className="text-muted-foreground tabular-nums text-[11px]">
                {formatPct(capUtilization, 1)} of daily email quota used
              </div>
            </div>
          </CardContent>
        </Card>

        <KpiCard
          label="Sign-In Codes Today"
          value={formatNumber(data?.today_signin ?? 0)}
          subtitle="Login verification emails"
          loading={loading}
        />

        <KpiCard
          label="Email Changes Today"
          value={formatNumber(data?.today_change ?? 0)}
          subtitle="Account email updates"
          loading={loading}
        />

        <KpiCard
          label="Account Deletions Today"
          value={formatNumber(data?.today_delete ?? 0)}
          subtitle="Deletion confirmation emails"
          loading={loading}
        />
      </div>

      {/* Daily Codes Chart */}
      <ChartCard
        title="Daily Sign-In Emails"
        description={`Transactional codes sent per day over the last ${filters.days} days against the daily cap.`}
        loading={loading}
        error={errorMessage}
        empty={!loading && (data?.by_day.length ?? 0) === 0}
        emptyMessage="No sign-in emails sent during this period."
        skeletonHeight={260}
      >
        <DailySigninsChart
          days={data?.by_day ?? []}
          dailyCap={data?.daily_cap ?? 0}
        />
      </ChartCard>

      {/* Recent Sign-In Codes Audit Table */}
      <ChartCard
        title="Recent Sign-In Codes Audit Log"
        description="Latest email verification codes, status, and verification attempt counts."
        loading={loading}
        error={errorMessage}
        skeletonHeight={260}
      >
        <DataTable
          columns={auditColumns}
          data={data?.recent ?? []}
          initialSorting={[{ id: 'created_at', desc: true }]}
          searchable
          searchPlaceholder="Filter by email..."
          pageSize={20}
          emptyMessage="No recent sign-in code records."
        />
      </ChartCard>
    </div>
  )
}

export function AccountsPage() {
  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-lg font-semibold tracking-tight">
          Players &amp; Accounts
        </h1>
        <p className="text-muted-foreground text-xs">
          Inspect signed-in and guest accounts, devices, telemetry linkage, and email sign-in audit logs.
        </p>
      </div>

      <Tabs defaultValue="directory">
        <TabsList>
          <TabsTrigger value="directory">
            <Users className="size-3.5" />
            Accounts Directory
          </TabsTrigger>
          <TabsTrigger value="signins">
            <Mail className="size-3.5" />
            Sign-In Emails &amp; Audit Log
          </TabsTrigger>
        </TabsList>

        <TabsContent value="directory" className="pt-1">
          <AccountsDirectoryTab />
        </TabsContent>

        <TabsContent value="signins" className="pt-1">
          <SigninsAuditTab />
        </TabsContent>
      </Tabs>
    </div>
  )
}

export default AccountsPage
