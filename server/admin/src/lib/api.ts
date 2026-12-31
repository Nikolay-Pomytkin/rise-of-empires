import type {
  AccountsListResponse,
  AdminAccountDetail,
  AdminMatchDetail,
  AuthMeResponse,
  ExclusionEntry,
  FeedbackListResponse,
  GameplayResponse,
  LiveResponse,
  MatchesListResponse,
  MetaResponse,
  OverviewResponse,
  PerformanceResponse,
  RetentionResponse,
  SigninsResponse,
  StatsFilters,
} from './types'

export class ApiError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
  }
}

type UnauthorizedListener = () => void
const unauthorizedListeners = new Set<UnauthorizedListener>()

export function subscribeUnauthorized(listener: UnauthorizedListener): () => void {
  unauthorizedListeners.add(listener)
  return () => {
    unauthorizedListeners.delete(listener)
  }
}

function notifyUnauthorized() {
  for (const listener of unauthorizedListeners) {
    listener()
  }
}

let manualRefreshUntilMs = 0

export function markManualRefresh(windowMs = 2500) {
  manualRefreshUntilMs = Date.now() + windowMs
}

function isManualRefreshActive(): boolean {
  return Date.now() < manualRefreshUntilMs
}

export async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  if (init?.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }
  if (!headers.has('Accept')) {
    headers.set('Accept', 'application/json')
  }

  const response = await fetch(path, {
    ...init,
    credentials: 'same-origin',
    headers,
  })

  if (!response.ok) {
    let message = response.statusText || `HTTP ${response.status}`
    try {
      const contentType = response.headers.get('content-type') ?? ''
      if (contentType.includes('application/json')) {
        const body = (await response.json()) as { error?: string; message?: string }
        if (body.error) message = body.error
        else if (body.message) message = body.message
      } else {
        const text = (await response.text()).trim()
        if (text) message = text
      }
    } catch {
      // ignore body parse errors
    }

    if (response.status === 401) {
      notifyUnauthorized()
    } else if (response.status === 429) {
      message = message || 'Too many requests — please wait a moment and try again.'
    } else if (response.status === 503) {
      message = message || 'Stats database is currently unavailable.'
    }

    throw new ApiError(response.status, message)
  }

  if (response.status === 204) {
    return undefined as T
  }

  return (await response.json()) as T
}

export function buildFilterParams(
  filters: StatsFilters,
  extra?: Record<string, string | number | boolean | undefined>,
  refresh?: boolean,
): string {
  const params = new URLSearchParams()

  if (filters.from !== undefined && filters.to !== undefined) {
    params.set('from', String(filters.from))
    params.set('to', String(filters.to))
  } else {
    params.set('days', String(filters.days))
  }

  if (filters.platform) params.set('platform', filters.platform)
  if (filters.version) params.set('version', filters.version)
  if (filters.mode) params.set('mode', filters.mode)
  if (filters.country) params.set('country', filters.country)
  params.set('exclude_dev', filters.exclude_dev ? '1' : '0')

  if (refresh || isManualRefreshActive()) {
    params.set('refresh', '1')
  }

  if (extra) {
    for (const [key, value] of Object.entries(extra)) {
      if (value === undefined || value === '') continue
      params.set(key, typeof value === 'boolean' ? (value ? '1' : '0') : String(value))
    }
  }

  const query = params.toString()
  return query ? `?${query}` : ''
}

export function getAuthMe(): Promise<AuthMeResponse> {
  return apiFetch<AuthMeResponse>('/stats/api/auth/me')
}

export function postLogin(token: string): Promise<AuthMeResponse> {
  return apiFetch<AuthMeResponse>('/stats/api/auth/login', {
    method: 'POST',
    body: JSON.stringify({ token }),
  })
}

export function postLogout(): Promise<void> {
  return apiFetch<void>('/stats/api/auth/logout', { method: 'POST' })
}

export function getMeta(): Promise<MetaResponse> {
  return apiFetch<MetaResponse>('/stats/api/meta')
}

export function getOverview(
  filters: StatsFilters,
  refresh?: boolean,
): Promise<OverviewResponse> {
  return apiFetch<OverviewResponse>(
    `/stats/api/overview${buildFilterParams(filters, undefined, refresh)}`,
  )
}

export function getLive(): Promise<LiveResponse> {
  return apiFetch<LiveResponse>('/stats/api/live')
}

export function getRetention(
  filters: StatsFilters,
  refresh?: boolean,
): Promise<RetentionResponse> {
  return apiFetch<RetentionResponse>(
    `/stats/api/retention${buildFilterParams(filters, undefined, refresh)}`,
  )
}

export function getGameplay(
  filters: StatsFilters,
  refresh?: boolean,
): Promise<GameplayResponse> {
  return apiFetch<GameplayResponse>(
    `/stats/api/gameplay${buildFilterParams(filters, undefined, refresh)}`,
  )
}

export function getPerformance(
  filters: StatsFilters,
  refresh?: boolean,
): Promise<PerformanceResponse> {
  return apiFetch<PerformanceResponse>(
    `/stats/api/performance${buildFilterParams(filters, undefined, refresh)}`,
  )
}

export interface MatchesQueryParams {
  kind?: string
  map?: string
  ending?: string
  empire?: string
  version?: string
  console?: string
  q?: string
  limit?: number
  offset?: number
  from?: number
  to?: number
}

export function getMatches(
  filters: StatsFilters,
  params?: MatchesQueryParams,
  refresh?: boolean,
): Promise<MatchesListResponse> {
  return apiFetch<MatchesListResponse>(
    `/stats/api/matches${buildFilterParams(
      filters,
      params as Record<string, string | number | boolean | undefined>,
      refresh,
    )}`,
  )
}

export function getMatchDetail(id: string): Promise<AdminMatchDetail> {
  return apiFetch<AdminMatchDetail>(`/stats/api/matches/${encodeURIComponent(id)}`)
}

export interface AccountsQueryParams {
  q?: string
  kind?: 'all' | 'signed_in' | 'guest'
  platform?: string
  exclude_dev?: boolean
  sort?: string
  order?: 'asc' | 'desc'
  limit?: number
  offset?: number
}

export function getAccounts(
  params?: AccountsQueryParams,
): Promise<AccountsListResponse> {
  const qs = new URLSearchParams()
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      if (v === undefined || v === '') continue
      qs.set(k, typeof v === 'boolean' ? (v ? '1' : '0') : String(v))
    }
  }
  const suffix = qs.toString() ? `?${qs.toString()}` : ''
  return apiFetch<AccountsListResponse>(`/stats/api/accounts${suffix}`)
}

export function getAccountDetail(id: string): Promise<AdminAccountDetail> {
  return apiFetch<AdminAccountDetail>(`/stats/api/accounts/${encodeURIComponent(id)}`)
}

export function getSignins(days = 30): Promise<SigninsResponse> {
  return apiFetch<SigninsResponse>(`/stats/api/signins?days=${days}`)
}

export function getFeedback(limit: number, offset: number, signal?: AbortSignal) {
  return apiFetch<FeedbackListResponse>(
    `/stats/api/feedback?limit=${limit}&offset=${offset}`,
    { cache: 'no-store', signal },
  )
}

export function getFeedbackScreenshot(id: string, signal?: AbortSignal) {
  return apiFetch<{ screenshot: string }>(
    `/stats/api/feedback/${encodeURIComponent(id)}/screenshot`,
    { cache: 'no-store', signal },
  )
}

export function createExclusion(input: {
  kind: 'email' | 'install' | 'ip_hash' | 'ip'
  value: string
  note?: string
}): Promise<ExclusionEntry> {
  return apiFetch<ExclusionEntry>('/stats/api/exclusions', {
    method: 'POST',
    body: JSON.stringify(input),
  })
}

export function deleteExclusion(id: number): Promise<void> {
  return apiFetch<void>(`/stats/api/exclusions/${id}`, {
    method: 'DELETE',
  })
}

export function csvExportUrl(filters: StatsFilters): string {
  return `/stats/events.csv${buildFilterParams(filters)}`
}

export function replayDownloadUrl(matchId: string): string {
  return `/stats/api/matches/${encodeURIComponent(matchId)}/replay`
}
