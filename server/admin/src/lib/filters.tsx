import * as React from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useSearchParams } from 'react-router-dom'
import { markManualRefresh } from './api'
import type { StatsFilters } from './types'

export const DEFAULT_FILTERS: StatsFilters = {
  days: 30,
  from: undefined,
  to: undefined,
  platform: '',
  version: '',
  mode: '',
  country: '',
  exclude_dev: true,
}

export const DAY_PRESETS = [1, 7, 30, 90, 365] as const

function parseNumberParam(raw: string | null): number | undefined {
  if (!raw) return undefined
  const n = Number(raw)
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : undefined
}

function readFiltersFromSearch(searchParams: URLSearchParams): StatsFilters {
  const from = parseNumberParam(searchParams.get('from'))
  const to = parseNumberParam(searchParams.get('to'))
  const parsedDays = parseNumberParam(searchParams.get('days'))
  const excludeRaw = searchParams.get('exclude_dev')

  return {
    days: parsedDays ?? DEFAULT_FILTERS.days,
    from: from !== undefined && to !== undefined ? from : undefined,
    to: from !== undefined && to !== undefined ? to : undefined,
    platform: searchParams.get('platform') ?? '',
    version: searchParams.get('version') ?? '',
    mode: searchParams.get('mode') ?? '',
    country: searchParams.get('country') ?? '',
    exclude_dev:
      excludeRaw === null
        ? DEFAULT_FILTERS.exclude_dev
        : excludeRaw !== '0' && excludeRaw !== 'false',
  }
}

export interface FilterContextValue {
  filters: StatsFilters
  setFilters: (patch: Partial<StatsFilters>) => void
  resetFilters: () => void
  hasActiveFilters: boolean
  refreshNonce: number
  isRefreshing: boolean
  triggerRefresh: () => void
  exclusionsOpen: boolean
  setExclusionsOpen: (open: boolean) => void
}

const FilterContext = React.createContext<FilterContextValue | null>(null)

export function FilterProvider({ children }: { children: React.ReactNode }) {
  const [searchParams, setSearchParams] = useSearchParams()
  const queryClient = useQueryClient()
  const [refreshNonce, setRefreshNonce] = React.useState(0)
  const [isRefreshing, setIsRefreshing] = React.useState(false)
  const [exclusionsOpen, setExclusionsOpen] = React.useState(false)

  const filters = React.useMemo(
    () => readFiltersFromSearch(searchParams),
    [searchParams],
  )

  const setFilters = React.useCallback(
    (patch: Partial<StatsFilters>) => {
      setSearchParams(
        (prev) => {
          const current = readFiltersFromSearch(prev)
          const next: StatsFilters = { ...current, ...patch }

          // If switching to a preset `days` without explicit from/to, clear custom range.
          if ('days' in patch && !('from' in patch) && !('to' in patch)) {
            next.from = undefined
            next.to = undefined
          }

          const out = new URLSearchParams(prev)
          const managedKeys = [
            'days',
            'from',
            'to',
            'platform',
            'version',
            'mode',
            'country',
            'exclude_dev',
          ]
          for (const key of managedKeys) out.delete(key)

          if (next.from !== undefined && next.to !== undefined) {
            out.set('from', String(next.from))
            out.set('to', String(next.to))
          } else if (next.days !== DEFAULT_FILTERS.days) {
            out.set('days', String(next.days))
          }

          if (next.platform) out.set('platform', next.platform)
          if (next.version) out.set('version', next.version)
          if (next.mode) out.set('mode', next.mode)
          if (next.country) out.set('country', next.country)
          if (!next.exclude_dev) out.set('exclude_dev', '0')

          return out
        },
        { replace: true },
      )
    },
    [setSearchParams],
  )

  const resetFilters = React.useCallback(() => {
    setFilters(DEFAULT_FILTERS)
  }, [setFilters])

  const hasActiveFilters = React.useMemo(() => {
    return (
      filters.from !== undefined ||
      filters.to !== undefined ||
      filters.days !== DEFAULT_FILTERS.days ||
      filters.platform !== '' ||
      filters.version !== '' ||
      filters.mode !== '' ||
      filters.country !== '' ||
      filters.exclude_dev !== DEFAULT_FILTERS.exclude_dev
    )
  }, [filters])

  const triggerRefresh = React.useCallback(() => {
    markManualRefresh(3000)
    setRefreshNonce((n) => n + 1)
    setIsRefreshing(true)
    void queryClient.invalidateQueries().finally(() => {
      window.setTimeout(() => setIsRefreshing(false), 250)
    })
  }, [queryClient])

  const value = React.useMemo<FilterContextValue>(
    () => ({
      filters,
      setFilters,
      resetFilters,
      hasActiveFilters,
      refreshNonce,
      isRefreshing,
      triggerRefresh,
      exclusionsOpen,
      setExclusionsOpen,
    }),
    [
      filters,
      setFilters,
      resetFilters,
      hasActiveFilters,
      refreshNonce,
      isRefreshing,
      triggerRefresh,
      exclusionsOpen,
    ],
  )

  return <FilterContext.Provider value={value}>{children}</FilterContext.Provider>
}

export function useFilters(): FilterContextValue {
  const ctx = React.useContext(FilterContext)
  if (!ctx) {
    throw new Error('useFilters must be used inside FilterProvider')
  }
  return ctx
}
