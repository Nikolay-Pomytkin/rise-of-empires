import * as React from 'react'
import {
  Calendar,
  Download,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
} from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Separator } from '@/components/ui/separator'
import { Switch } from '@/components/ui/switch'
import { csvExportUrl } from '@/lib/api'
import { DAY_PRESETS, useFilters } from '@/lib/filters'
import type { MetaResponse } from '@/lib/types'
import { cn } from '@/lib/utils'

const ALL_VALUE = '__all__'

function toDateInputValue(unixSeconds?: number): string {
  if (!unixSeconds) return ''
  const d = new Date(unixSeconds * 1000)
  const yyyy = d.getUTCFullYear()
  const mm = String(d.getUTCMonth() + 1).padStart(2, '0')
  const dd = String(d.getUTCDate()).padStart(2, '0')
  return `${yyyy}-${mm}-${dd}`
}

function parseDateInputStart(value: string): number | undefined {
  if (!value) return undefined
  const ms = Date.parse(`${value}T00:00:00Z`)
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : undefined
}

function parseDateInputEnd(value: string): number | undefined {
  if (!value) return undefined
  const ms = Date.parse(`${value}T23:59:59Z`)
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : undefined
}

interface FilterBarProps {
  meta?: MetaResponse
}

export function FilterBar({ meta }: FilterBarProps) {
  const {
    filters,
    setFilters,
    resetFilters,
    hasActiveFilters,
    isRefreshing,
    triggerRefresh,
    setExclusionsOpen,
  } = useFilters()

  const [rangeOpen, setRangeOpen] = React.useState(false)
  const [fromDraft, setFromDraft] = React.useState('')
  const [toDraft, setToDraft] = React.useState('')

  const isCustomRange = filters.from !== undefined && filters.to !== undefined

  React.useEffect(() => {
    if (rangeOpen) {
      if (filters.from && filters.to) {
        setFromDraft(toDateInputValue(filters.from))
        setToDraft(toDateInputValue(filters.to))
      } else {
        const now = Math.floor(Date.now() / 1000)
        setFromDraft(toDateInputValue(now - filters.days * 86400))
        setToDraft(toDateInputValue(now))
      }
    }
  }, [rangeOpen, filters.from, filters.to, filters.days])

  function applyCustomRange(e: React.FormEvent) {
    e.preventDefault()
    const from = parseDateInputStart(fromDraft)
    const to = parseDateInputEnd(toDraft)
    if (from !== undefined && to !== undefined && from <= to) {
      setFilters({ from, to })
      setRangeOpen(false)
    }
  }

  const platforms = meta?.filter_options.platforms ?? []
  const versions = meta?.filter_options.versions ?? []
  const modes = meta?.filter_options.modes ?? []
  const countries = meta?.filter_options.countries ?? []
  const exclusionCount = meta?.exclusions.length ?? 0

  return (
    <div className="bg-background/95 supports-[backdrop-filter]:bg-background/80 sticky top-0 z-20 border-b backdrop-blur">
      <div className="flex flex-wrap items-center gap-2 px-4 py-2.5 lg:px-6">
        {/* Date presets */}
        <div className="bg-muted/70 inline-flex items-center rounded-lg border p-0.5">
          {DAY_PRESETS.map((days) => {
            const active = !isCustomRange && filters.days === days
            return (
              <button
                key={days}
                type="button"
                onClick={() => setFilters({ days })}
                className={cn(
                  'cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium transition-colors',
                  active
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {days}d
              </button>
            )
          })}

          <Popover open={rangeOpen} onOpenChange={setRangeOpen}>
            <PopoverTrigger asChild>
              <button
                type="button"
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1 rounded-md px-2.5 py-1 text-xs font-medium transition-colors',
                  isCustomRange
                    ? 'bg-background text-foreground shadow-xs'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                <Calendar className="size-3.5" />
                {isCustomRange
                  ? `${toDateInputValue(filters.from)} – ${toDateInputValue(filters.to)}`
                  : 'Custom'}
              </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-72 space-y-3">
              <div className="space-y-0.5">
                <div className="text-xs font-semibold">Custom UTC date range</div>
                <p className="text-muted-foreground text-[11px]">
                  Inclusive start and end dates in UTC.
                </p>
              </div>
              <form onSubmit={applyCustomRange} className="space-y-2.5">
                <div className="space-y-1">
                  <label className="text-muted-foreground text-[11px] font-medium">
                    From
                  </label>
                  <Input
                    type="date"
                    value={fromDraft}
                    onChange={(e) => setFromDraft(e.target.value)}
                    className="h-8 text-xs"
                    required
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-muted-foreground text-[11px] font-medium">
                    To
                  </label>
                  <Input
                    type="date"
                    value={toDraft}
                    onChange={(e) => setToDraft(e.target.value)}
                    className="h-8 text-xs"
                    required
                  />
                </div>
                <div className="flex items-center justify-end gap-1.5 pt-1">
                  {isCustomRange && (
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      onClick={() => {
                        setFilters({ days: 30 })
                        setRangeOpen(false)
                      }}
                    >
                      Clear
                    </Button>
                  )}
                  <Button type="submit" size="xs">
                    Apply
                  </Button>
                </div>
              </form>
            </PopoverContent>
          </Popover>
        </div>

        <Separator orientation="vertical" className="hidden h-5 sm:block" />

        {/* Dimension selects */}
        <Select
          value={filters.platform || ALL_VALUE}
          onValueChange={(v) =>
            setFilters({ platform: v === ALL_VALUE ? '' : v })
          }
        >
          <SelectTrigger size="sm" aria-label="Platform filter" className="min-w-[110px]">
            <SelectValue placeholder="All platforms" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL_VALUE}>All platforms</SelectItem>
            {platforms.map((p) => (
              <SelectItem key={p} value={p}>
                {p}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        <Select
          value={filters.version || ALL_VALUE}
          onValueChange={(v) =>
            setFilters({ version: v === ALL_VALUE ? '' : v })
          }
        >
          <SelectTrigger size="sm" aria-label="Version filter" className="min-w-[104px]">
            <SelectValue placeholder="All versions" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL_VALUE}>All versions</SelectItem>
            {versions.map((v) => (
              <SelectItem key={v} value={v}>
                {v}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        <Select
          value={filters.mode || ALL_VALUE}
          onValueChange={(v) => setFilters({ mode: v === ALL_VALUE ? '' : v })}
        >
          <SelectTrigger size="sm" aria-label="Mode filter" className="min-w-[104px]">
            <SelectValue placeholder="All modes" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL_VALUE}>All modes</SelectItem>
            {modes.map((m) => (
              <SelectItem key={m} value={m}>
                {m}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        <Select
          value={filters.country || ALL_VALUE}
          onValueChange={(v) =>
            setFilters({ country: v === ALL_VALUE ? '' : v })
          }
        >
          <SelectTrigger size="sm" aria-label="Country filter" className="min-w-[106px]">
            <SelectValue placeholder="All countries" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={ALL_VALUE}>All countries</SelectItem>
            {countries.map((c) => (
              <SelectItem key={c} value={c}>
                {c}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        {hasActiveFilters && (
          <Button
            variant="ghost"
            size="xs"
            onClick={resetFilters}
            className="text-muted-foreground hover:text-foreground"
            title="Reset all filters"
          >
            <RotateCcw className="size-3" />
            Reset
          </Button>
        )}

        <div className="ml-auto flex flex-wrap items-center gap-2">
          {/* Exclude dev switch + manage link */}
          <div className="bg-muted/40 flex items-center gap-2 rounded-md border px-2.5 py-1">
            <Switch
              id="exclude-dev-toggle"
              checked={filters.exclude_dev}
              onCheckedChange={(checked) => setFilters({ exclude_dev: checked })}
            />
            <label
              htmlFor="exclude-dev-toggle"
              className="cursor-pointer text-xs font-medium select-none"
            >
              Exclude dev
            </label>
            <button
              type="button"
              onClick={() => setExclusionsOpen(true)}
              className="text-muted-foreground hover:text-foreground inline-flex cursor-pointer items-center gap-1 border-l pl-2 text-[11px] transition-colors"
              title="Manage dev/test exclusions"
            >
              <SlidersHorizontal className="size-3" />
              Manage{exclusionCount > 0 ? ` (${exclusionCount})` : ''}
            </button>
          </div>

          <Button
            variant="outline"
            size="sm"
            onClick={triggerRefresh}
            disabled={isRefreshing}
            title="Bypass cache and refresh all charts"
          >
            <RefreshCw
              className={cn('size-3.5', isRefreshing && 'animate-spin')}
            />
            <span className="hidden sm:inline">Refresh</span>
          </Button>

          <Button variant="outline" size="sm" asChild>
            <a href={csvExportUrl(filters)} download>
              <Download className="size-3.5" />
              <span className="hidden sm:inline">Export CSV</span>
            </a>
          </Button>
        </div>
      </div>
    </div>
  )
}
