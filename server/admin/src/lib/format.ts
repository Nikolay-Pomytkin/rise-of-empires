const intFmt = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 })
const dec1Fmt = new Intl.NumberFormat('en-US', {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
})
const compactFmt = new Intl.NumberFormat('en-US', {
  notation: 'compact',
  maximumFractionDigits: 1,
})
const dateTimeFmt = new Intl.DateTimeFormat('en-US', {
  year: 'numeric',
  month: 'short',
  day: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
})

export function formatNumber(
  value: number | null | undefined,
  options?: { decimals?: number; compact?: boolean },
): string {
  if (value === null || value === undefined || Number.isNaN(value)) return '—'
  if (options?.compact && Math.abs(value) >= 10_000) {
    return compactFmt.format(value)
  }
  if (options?.decimals !== undefined) {
    return new Intl.NumberFormat('en-US', {
      minimumFractionDigits: options.decimals,
      maximumFractionDigits: options.decimals,
    }).format(value)
  }
  return Number.isInteger(value) ? intFmt.format(value) : dec1Fmt.format(value)
}

export function formatPct(
  value: number | null | undefined,
  decimals = 1,
): string {
  if (value === null || value === undefined || Number.isNaN(value)) return '—'
  return `${value.toFixed(decimals)}%`
}

export function formatDelta(deltaPct: number | null | undefined): string {
  if (deltaPct === null || deltaPct === undefined || Number.isNaN(deltaPct)) {
    return '—'
  }
  const sign = deltaPct > 0 ? '+' : ''
  return `${sign}${deltaPct.toFixed(1)}%`
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || Number.isNaN(seconds)) {
    return '—'
  }
  const total = Math.max(0, Math.round(seconds))
  if (total < 60) return `${total}s`
  const days = Math.floor(total / 86400)
  const hours = Math.floor((total % 86400) / 3600)
  const mins = Math.floor((total % 3600) / 60)
  const secs = total % 60
  if (days > 0) return hours > 0 ? `${days}d ${hours}h` : `${days}d`
  if (hours > 0) return mins > 0 ? `${hours}h ${mins}m` : `${hours}h`
  return secs > 0 && mins < 10 ? `${mins}m ${secs}s` : `${mins}m`
}

export function formatHours(hours: number | null | undefined): string {
  if (hours === null || hours === undefined || Number.isNaN(hours)) return '—'
  if (hours < 1) return `${Math.round(hours * 60)}m`
  if (hours < 100) return `${dec1Fmt.format(hours)}h`
  return `${intFmt.format(Math.round(hours))}h`
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || Number.isNaN(bytes)) return '—'
  if (bytes === 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let size = bytes
  let idx = 0
  while (size >= 1024 && idx < units.length - 1) {
    size /= 1024
    idx += 1
  }
  return `${size >= 10 || idx === 0 ? Math.round(size) : size.toFixed(1)} ${units[idx]}`
}

export function formatDateTime(unixSeconds: number | null | undefined): string {
  if (unixSeconds === null || unixSeconds === undefined || unixSeconds <= 0) {
    return '—'
  }
  return dateTimeFmt.format(new Date(unixSeconds * 1000))
}

export function formatRelativeTime(
  unixSeconds: number | null | undefined,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  if (unixSeconds === null || unixSeconds === undefined || unixSeconds <= 0) {
    return '—'
  }
  const diff = nowSeconds - unixSeconds
  if (diff < 0) {
    return `in ${formatDuration(-diff)}`
  }
  if (diff < 15) return 'just now'
  if (diff < 60) return `${diff}s ago`
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`
  if (diff < 86400 * 30) return `${Math.floor(diff / 86400)}d ago`
  return dateTimeFmt.format(new Date(unixSeconds * 1000))
}

export function labelFor(
  list: readonly { id: string; name: string }[] | undefined,
  key: string | null | undefined,
): string {
  if (!key) return '—'
  const found = list?.find((item) => item.id === key)
  if (found) return found.name
  return key
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (c) => c.toUpperCase())
}
