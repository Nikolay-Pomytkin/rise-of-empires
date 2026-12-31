import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import {
  Activity,
  BarChart3,
  Database,
  Gauge,
  Inbox,
  LogOut,
  Menu,
  Radio,
  ShieldBan,
  Swords,
  TrendingUp,
  Users,
  X,
} from 'lucide-react'
import { NavLink, Outlet, useLocation, useMatch } from 'react-router-dom'
import { FilterBar } from '@/components/filter-bar'
import { ModeToggle } from '@/components/mode-toggle'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/separator'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import { getMeta } from '@/lib/api'
import { useFilters } from '@/lib/filters'
import { formatBytes, formatNumber } from '@/lib/format'
import { cn } from '@/lib/utils'
import { ExclusionsDialog } from '@/pages/exclusions-dialog'

const GLOBAL_FILTER_KEYS = [
  'days',
  'from',
  'to',
  'platform',
  'version',
  'mode',
  'country',
  'exclude_dev',
] as const

interface NavItem {
  to: string
  label: string
  icon: typeof BarChart3
  end?: boolean
}

const NAV_ITEMS: NavItem[] = [
  { to: '/', label: 'Overview', icon: BarChart3, end: true },
  { to: '/live', label: 'Live Ops', icon: Radio },
  { to: '/retention', label: 'Retention', icon: TrendingUp },
  { to: '/gameplay', label: 'Gameplay', icon: Swords },
  { to: '/performance', label: 'Audience & Performance', icon: Gauge },
  { to: '/matches', label: 'Matches', icon: Activity },
  { to: '/accounts', label: 'Players & Accounts', icon: Users },
  { to: '/feedback', label: 'Feedback', icon: Inbox },
]

interface AppShellProps {
  onSignOut: () => void
  dbReady: boolean
}

export function AppShell({ onSignOut, dbReady }: AppShellProps) {
  const location = useLocation()
  const inFeedback = useMatch('/feedback')
  const { exclusionsOpen, setExclusionsOpen } = useFilters()
  const [mobileMenuOpen, setMobileMenuOpen] = React.useState(false)

  const { data: meta } = useQuery({
    queryKey: ['meta'],
    queryFn: getMeta,
    staleTime: 60_000,
    retry: 1,
  })

  // Preserve global filter query params when switching top-level views.
  const preservedSearch = React.useMemo(() => {
    const incoming = new URLSearchParams(location.search)
    const kept = new URLSearchParams()
    for (const key of GLOBAL_FILTER_KEYS) {
      const value = incoming.get(key)
      if (value !== null) kept.set(key, value)
    }
    const qs = kept.toString()
    return qs ? `?${qs}` : ''
  }, [location.search])

  const totalStorageBytes = React.useMemo(() => {
    if (!meta?.storage.tables.length) return 0
    return meta.storage.tables.reduce((sum, t) => sum + t.bytes, 0)
  }, [meta])

  const serverHealthy =
    dbReady &&
    meta?.server.events_status !== 'error' &&
    meta?.server.accounts_status !== 'error'

  const sidebarContent = (
    <div className="flex h-full flex-col">
      {/* Brand header */}
      <div className="flex h-14 items-center justify-between gap-2 border-b px-4">
        <div className="flex items-center gap-2.5 overflow-hidden">
          <div className="bg-primary text-primary-foreground flex size-7 shrink-0 items-center justify-center rounded-md text-xs font-bold tracking-tight">
            RE
          </div>
          <div className="min-w-0">
            <div className="truncate text-sm font-semibold tracking-tight">
              Rise of Empires
            </div>
            <div className="text-muted-foreground truncate text-[11px]">
              Stats &amp; Admin
            </div>
          </div>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          className="lg:hidden"
          onClick={() => setMobileMenuOpen(false)}
          aria-label="Close navigation"
        >
          <X className="size-4" />
        </Button>
      </div>

      {/* Navigation */}
      <nav className="flex-1 space-y-1 overflow-y-auto p-3" aria-label="Primary">
        {NAV_ITEMS.map(({ to, label, icon: Icon, end }) => (
          <NavLink
            key={to}
            to={{ pathname: to, search: preservedSearch }}
            end={end}
            onClick={() => setMobileMenuOpen(false)}
            className={({ isActive }) =>
              cn(
                'flex items-center gap-2.5 rounded-md px-2.5 py-2 text-xs font-medium transition-colors',
                isActive
                  ? 'bg-sidebar-accent text-sidebar-accent-foreground shadow-2xs'
                  : 'text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-foreground',
              )
            }
          >
            <Icon className="size-4 shrink-0" />
            <span className="truncate">{label}</span>
          </NavLink>
        ))}
      </nav>

      {/* Footer status & controls */}
      <div className="space-y-3 border-t p-3">
        <div className="space-y-2 rounded-lg border bg-background/60 p-2.5 text-xs">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <span
                className={cn(
                  'size-2 shrink-0 rounded-full',
                  serverHealthy ? 'bg-emerald-500' : 'bg-amber-500',
                )}
              />
              <span className="font-medium">
                {serverHealthy ? 'Server online' : 'Degraded'}
              </span>
            </div>
            {meta && (
              <span className="text-muted-foreground tabular-nums text-[11px]">
                p{meta.server.protocol_version}
              </span>
            )}
          </div>

          <Tooltip>
            <TooltipTrigger asChild>
              <div className="flex items-center justify-between gap-2">
                <Badge
                  variant={dbReady ? 'secondary' : 'warning'}
                  className="tabular-nums gap-1 font-normal"
                >
                  <Database className="size-3" />
                  {dbReady
                    ? totalStorageBytes > 0
                      ? formatBytes(totalStorageBytes)
                      : 'DB ready'
                    : 'DB offline'}
                </Badge>
                {meta && (
                  <span className="text-muted-foreground tabular-nums text-[11px]">
                    {formatNumber(meta.storage.total_events, { compact: true })}{' '}
                    ev
                  </span>
                )}
              </div>
            </TooltipTrigger>
            <TooltipContent side="right" className="space-y-1">
              <div className="font-medium">Storage summary</div>
              {meta ? (
                <div className="text-muted-foreground space-y-0.5 tabular-nums">
                  <div>Events: {formatNumber(meta.storage.total_events)}</div>
                  <div>Matches: {formatNumber(meta.storage.total_matches)}</div>
                  <div>
                    Accounts: {formatNumber(meta.storage.total_accounts)} (
                    {formatNumber(meta.storage.signed_in_accounts)} signed in)
                  </div>
                </div>
              ) : (
                <div className="text-muted-foreground">Loading metadata...</div>
              )}
            </TooltipContent>
          </Tooltip>
        </div>

        <Button
          variant="outline"
          size="sm"
          className="w-full justify-start"
          onClick={() => {
            setMobileMenuOpen(false)
            setExclusionsOpen(true)
          }}
        >
          <ShieldBan className="size-3.5" />
          <span>Exclusions</span>
          {meta && meta.exclusions.length > 0 && (
            <Badge variant="secondary" className="ml-auto tabular-nums text-[10px]">
              {meta.exclusions.length}
            </Badge>
          )}
        </Button>

        <Separator />

        <div className="flex items-center justify-between gap-1">
          <ModeToggle />
          <Button
            variant="ghost"
            size="sm"
            onClick={onSignOut}
            className="text-muted-foreground hover:text-foreground"
          >
            <LogOut className="size-3.5" />
            Sign out
          </Button>
        </div>
      </div>
    </div>
  )

  return (
    <div className="bg-background flex min-h-screen w-full">
      {/* Desktop sidebar */}
      <aside className="bg-sidebar text-sidebar-foreground sticky top-0 hidden h-screen w-60 shrink-0 border-r lg:block">
        {sidebarContent}
      </aside>

      {/* Mobile sidebar overlay */}
      {mobileMenuOpen && (
        <div className="fixed inset-0 z-40 flex lg:hidden">
          <div
            className="fixed inset-0 bg-black/50 backdrop-blur-[1px]"
            onClick={() => setMobileMenuOpen(false)}
          />
          <aside className="bg-sidebar text-sidebar-foreground relative z-50 h-full w-64 border-r shadow-xl">
            {sidebarContent}
          </aside>
        </div>
      )}

      {/* Main content area */}
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Mobile top header */}
        <header className="bg-background flex h-12 items-center justify-between border-b px-4 lg:hidden">
          <div className="flex items-center gap-2">
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => setMobileMenuOpen(true)}
              aria-label="Open navigation"
            >
              <Menu className="size-4" />
            </Button>
            <span className="text-sm font-semibold">Rise of Empires Stats</span>
          </div>
          <ModeToggle />
        </header>

        {/* Manual feedback is independent of event filters and CSV export. */}
        {!inFeedback && <FilterBar meta={meta} />}

        <main className="mx-auto w-full max-w-[1440px] min-w-0 flex-1 p-4 lg:p-6">
          <Outlet />
        </main>
      </div>

      <ExclusionsDialog
        open={exclusionsOpen}
        onOpenChange={setExclusionsOpen}
        exclusions={meta?.exclusions ?? []}
      />
    </div>
  )
}
