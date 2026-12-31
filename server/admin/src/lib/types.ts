export interface AuthMeResponse {
  authenticated: boolean
  db_ready: boolean
  method?: 'cookie' | 'bearer' | 'basic'
}

interface FeedbackClient {
  version: string
  protocol_version: number
  platform: string
  mode: string
}

// The inbox API returns u64s as strings so operators can reproduce the map.
export interface FeedbackMatch extends FeedbackClient {
  seed: string
  map: string
  opening: string
  opponents: number
  difficulty: string
  victory: string
  requirements: boolean
  goals: boolean
  tick: string
  tick_rate: number
  age: string
  ruler: { empire: string; leader: string } | null
  resources: Record<string, number>
  population: number
  population_cap: number
  camera: { grid: number[]; zoom: number } | null
  selected: {
    id: string
    kind: Record<string, string>
    owner: number | null
    grid: number[]
    health: number[] | null
    construction: number | null
  }[]
}

export interface FeedbackReport {
  id: string
  received_at: number
  message: string
  has_screenshot: boolean
  context: FeedbackClient | FeedbackMatch
}

export interface FeedbackListResponse {
  items: FeedbackReport[]
  total: number
}

export interface StatsFilters {
  days: number
  from?: number
  to?: number
  platform: string
  version: string
  mode: string
  country: string
  exclude_dev: boolean
}

export interface KpiMetric {
  value: number | null
  prev: number | null
  delta_pct: number | null
}

export interface ExclusionEntry {
  id: number
  kind: 'email' | 'install' | 'ip_hash'
  value: string
  note: string
  source: 'env' | 'db'
  created_at: number
}

export interface MetaResponse {
  ages: { order: number; id: string; name: string }[]
  empires: { id: string; name: string; leaders: { id: string; name: string }[] }[]
  maps: { id: string; name: string }[]
  openings: { id: string; name: string }[]
  difficulties: { id: string; name: string }[]
  victories: { id: string; name: string }[]
  tutorial_steps: { step: number; title: string }[]
  filter_options: {
    versions: string[]
    platforms: string[]
    countries: string[]
    modes: string[]
  }
  retention: {
    events_keep_days: number
    history_keep_days: number
    guest_keep_days: number
    email_daily_cap: number
  }
  storage: {
    total_events: number
    total_accounts: number
    signed_in_accounts: number
    total_matches: number
    tables: { name: string; rows: number; bytes: number }[]
  }
  server: {
    protocol_version: number
    started_at: number
    events_status: string
    accounts_status: string
    email_status: string
    email_by: string | null
  }
  exclusions: ExclusionEntry[]
}

export interface OverviewDay {
  day: string
  ts: number
  players: number
  new_players: number
  sessions: number
  matches: number
  hours: number
  dau_7d_avg: number
}

export interface VersionMarker {
  version: string
  first_day: string
  ts: number
}

export interface AlertItem {
  severity: 'info' | 'warn' | 'error'
  title: string
  detail: string
  link?: string
}

export interface OverviewResponse {
  range: { from: number; to: number; days: number }
  generated_at: number
  cached: boolean
  kpis: {
    players: KpiMetric
    new_players: KpiMetric
    sessions: KpiMetric
    matches_started: KpiMetric
    matches_finished: KpiMetric
    hours_played: KpiMetric
    d1_retention_pct: KpiMetric
    d7_retention_pct: KpiMetric
    median_fps: KpiMetric
    slow_fps_pct: KpiMetric
    accounts_total: number
    signed_in_accounts: number
    emails_today: number
    emails_cap: number
  }
  by_day: OverviewDay[]
  version_markers: VersionMarker[]
  alerts: AlertItem[]
  live_summary: {
    connections: number
    sessions: number
    lobbies: number
    live_matches: number
    uptime_secs: number
  }
}

export interface LiveSeat {
  player: number
  name: string
  platform: string
  empire: string
  leader: string
  connected: boolean
  dropped_secs: number | null
  gone: boolean
  is_host: boolean
}

export interface LiveLobby {
  code: string
  name: string
  public: boolean
  map: string
  opening: string
  victory: string
  difficulty: string
  ai_opponents: number
  host: string
  in_match: boolean
  match_id: string | null
  match_elapsed_secs: number | null
  seats: LiveSeat[]
}

export interface ServerSample {
  at: number
  connections: number
  sessions: number
  lobbies: number
  live_matches: number
  slow_ticks: number
  panics: number
  kicked_slow: number
  protocol_mismatches: number
  rate_limited: number
  mail_failures: number
}

export interface PresencePeak {
  /** First observation of the simultaneous peak in this interval, in Unix seconds. */
  at: number
  total: number
  web: number
  native: number
}

export interface LiveResponse {
  presence?: {
    total: number
    web: number
    native: number
    expires_after_secs: number
    modes?: {
      menu: number
      tutorial: number
      campaign: number
      single_player: number
      multiplayer: number
      replay: number
      unknown: number
    }
  }
  presence_history?: PresencePeak[]
  daily_peaks?: PresencePeak[]
  now: number
  started_at: number
  uptime_secs: number
  counts: {
    connections: number
    max_connections: number
    sessions: number
    lobbies: number
    max_lobbies: number
    live_matches: number
    max_matches: number
  }
  counters: {
    slow_ticks: number
    match_panics: number
    kicked_slow: number
    protocol_mismatches: number
    rate_limited_events: number
    rate_limited_api: number
    rate_limited_auth: number
    mail_failures: number
    dropped_records: number
  }
  lobbies: LiveLobby[]
  samples: ServerSample[]
}

export interface RetentionRate {
  returned: number
  eligible: number
  pct: number | null
}

export interface CohortRow {
  cohort: string
  size: number
  d1: number | null
  d3: number | null
  d7: number | null
  d14: number | null
  d30: number | null
}

export interface RetentionResponse {
  generated_at: number
  cached: boolean
  stickiness: {
    dau: number
    wau: number
    mau: number
    dau_wau_pct: number | null
    dau_mau_pct: number | null
  }
  headline: {
    d1: RetentionRate
    d3: RetentionRate
    d7: RetentionRate
    d14: RetentionRate
    d30: RetentionRate
  }
  cohorts: CohortRow[]
  funnel: {
    stage: string
    players: number
    pct_of_top: number | null
    step_conversion_pct: number | null
  }[]
  lobby_funnel: {
    action: string
    players: number
    events: number
    empty_lobby_pct: number | null
  }[]
  tutorial: {
    started: number
    steps: {
      step: number
      title: string
      players: number
      pct_of_started: number | null
      drop_from_prev_pct: number | null
    }[]
  }
  match_survival: {
    bucket: string
    min_seconds: number
    matches: number
    pct: number
  }[]
  activity_heatmap: {
    dow: number
    hour: number
    players: number
    matches: number
  }[]
}

export interface TallyRow {
  key: string
  label: string
  started: number
  won: number
  lost: number
  left: number
  open: number
  win_rate_pct: number | null
  median_minutes: number | null
  resign_rate_pct: number | null
}

export interface AuthBalanceRow {
  empire: string
  leader: string
  matches: number
  wins: number
  defeats: number
  resigned: number
  left: number
  win_rate_pct: number | null
  resign_pct: number | null
  avg_minutes: number | null
  avg_age: number | null
  avg_population: number | null
  avg_army: number | null
  avg_land: number | null
  avg_income: number | null
  avg_wonders: number | null
  avg_goals: number | null
  avg_loot: number | null
}

export interface GameplayActivity {
  matches: number
  sampled: number
  features: Record<string, number>
  classic_wins: Record<string, number>
  setups: number
  start_ages: Record<string, number>
  final_ages: Record<string, number>
  stock: Record<string, number>
  peace: Record<string, number>
  economy: Record<string, number>
}

export interface CampaignDiscovery {
  reporting: number
  supported: number
  setup: number
  started: number
  resumed: number
  first_order: number
  first_order_after_resume: number
}

export interface CampaignStat {
  action: string
  events: number
  installs: number
  median_turn: number | null
}

export interface PlayerOutcomes {
  starts: number
  sampled: number
  decided: number
  resigned: number
  intentional: number
  part_complete: number
  fatal: number
  unexplained: number
  missing_end: number
  skipped: number
}

export interface DropOff {
  modes: Record<string, PlayerOutcomes>
  placements: Record<string, {
    attempts: number
    rejected: number
    affected: number
    reasons: Record<string, number>
  }>
}

export interface GameplayResponse {
  drop_off?: DropOff
  activity: GameplayActivity
  campaign: CampaignStat[]
  campaign_discovery?: CampaignDiscovery
  generated_at: number
  cached: boolean
  modes: TallyRow[]
  maps: TallyRow[]
  openings: TallyRow[]
  difficulties: TallyRow[]
  victories: TallyRow[]
  opponents: TallyRow[]
  humans: TallyRow[]
  empires: TallyRow[]
  leaders: TallyRow[]
  empire_leaders: {
    empire: string
    leader: string
    started: number
    won: number
    lost: number
    win_rate_pct: number | null
    median_minutes: number | null
  }[]
  rules: {
    requirements_on: number
    requirements_off: number
    goals_on: number
    goals_off: number
    quick_battle: number
    custom_setup: number
    console_used: number
  }
  ages: { age: number; name: string; matches: number; pct: number }[]
  authoritative_pvp: AuthBalanceRow[]
  authoritative_pve: AuthBalanceRow[]
  authoritative_endings: { kind: string; ending: string; matches: number }[]
}

export interface FpsGroup {
  key: string
  label: string
  players: number
  sessions: number
  matches_with_fps: number
  p10: number | null
  p25: number | null
  p50: number | null
  p90: number | null
  slow_pct: number | null
}

export interface AudienceMetrics {
  players: number
  sessions: number
  matches: number
  new_installs: number
  activated: number
  activation_pct: number | null
  starters: number
  return_eligible: number
  returned: number
  return_pct: number | null
}

export interface PerformanceResponse {
  generated_at: number
  cached: boolean
  by_platform: FpsGroup[]
  by_agent: FpsGroup[]
  by_version: FpsGroup[]
  by_age: FpsGroup[]
  by_gpu: FpsGroup[]
  by_render_scale: FpsGroup[]
  audience: AudienceMetrics
  countries: (AudienceMetrics & { country: string })[]
  languages: { lang: string; players: number }[]
  attribution: {
    referrer: string
    utm_source: string
    utm_campaign: string
    players: number
    played_match: number
    d7_returned: number
  }[]
  client_errors_summary: {
    source: string
    message: string
    count: number
    players: number
    last_seen: number
    platforms: string[]
    versions: string[]
  }[]
  client_errors_recent: {
    at: number
    source: string
    message: string
    platform: string
    agent: string
    version: string
    country: string
    install: string
  }[]
}

export interface AdminMatchPlayerBrief {
  player: number
  name: string
  email: string | null
  account_id: string | null
  human: boolean
  empire: string
  leader: string
  outcome: string
  resigned: boolean
}

export interface MatchReport {
  platform: string
  empire: string
  leader: string
  result: string | null
  exit: string | null
  skipped_tutorial: boolean
  step: number | null
  of: number | null
  skipped: number | null
}

export interface AdminMatchRow {
  id: string
  kind: string
  started_at: number
  ended_at: number | null
  seconds: number | null
  map: string
  opening: string
  victory: string
  difficulty: string
  ending: string
  game_version: string
  humans: number
  computers: number
  console_used: boolean
  has_timeline: boolean
  replay_bytes: number | null
  players: AdminMatchPlayerBrief[]
  report?: MatchReport
}

export interface AdminMatchPlayer {
  player: number
  account_id: string | null
  email: string | null
  name: string
  human: boolean
  empire: string
  leader: string
  colour: number
  outcome: string
  resigned: boolean
  left_at: number | null
  defeated_at: number | null
  age: number
  population: number
  army: number
  land: number
  income: number
  wonders: number
  goals: number
  loot: number
}

export interface MatchTimelineSeries {
  player: number
  population: number[]
  army: number[]
  land: number[]
  income: number[]
  ages: { age: number; at_seconds: number }[]
}

export interface MatchTimeline {
  interval_seconds: number
  series: MatchTimelineSeries[]
}

export interface AdminMatchDetail {
  id: string
  kind: string
  started_at: number
  ended_at: number | null
  seconds: number
  map: string
  opening: string
  victory: string
  difficulty: string
  requirements: boolean
  goals: boolean
  ending: string
  game_version: string
  protocol_version: number
  humans: number
  computers: number
  console_used: boolean
  replay_bytes: number | null
  players: AdminMatchPlayer[]
  timeline: MatchTimeline | null
}

export interface MatchesListResponse {
  total: number
  items: AdminMatchRow[]
}

export interface AdminAccountRow {
  id: string
  email: string | null
  email_verified_at: number | null
  created_at: number
  last_seen_at: number
  device_count: number
  platforms: string[]
  names: string[]
  matches_total: number
  mp_matches: number
  sp_matches: number
  wins: number
  seconds_played: number
  linked_events: number
}

export interface AccountsListResponse {
  total: number
  items: AdminAccountRow[]
}

export interface AdminAccountDetail {
  account: AdminAccountRow
  devices: {
    key_hash_prefix: string
    platform: string
    created_at: number
    last_seen_at: number
  }[]
  recent_matches: AdminMatchRow[]
  telemetry: {
    installs: string[]
    total_events: number
    last_version: string | null
    countries: string[]
    agents: string[]
    gpus: string[]
    median_fps: number | null
    recent_errors: number
  }
}

export interface SigninsResponse {
  today_total: number
  today_signin: number
  today_change: number
  today_delete: number
  daily_cap: number
  by_day: {
    day: string
    total: number
    used: number
    failed_attempts: number
  }[]
  recent: {
    id: number
    email: string
    purpose: string
    created_at: number
    expires_at: number
    used_at: number | null
    attempts: number
  }[]
}
