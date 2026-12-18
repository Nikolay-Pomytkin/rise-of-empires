import * as React from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import {
  AlertCircle,
  CheckCircle2,
  Info,
  Lock,
  Plus,
  ShieldBan,
  Trash2,
} from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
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
import { ApiError, createExclusion, deleteExclusion } from '@/lib/api'
import { formatDateTime } from '@/lib/format'
import type { ExclusionEntry } from '@/lib/types'

export interface ExclusionsDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  exclusions: ExclusionEntry[]
}

type InputKind = 'email' | 'install' | 'ip' | 'ip_hash'

const HEX32_RE = /^[0-9a-f]{32}$/i
const HEX64_RE = /^[0-9a-f]{64}$/i
const IPV4_RE =
  /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/
const IPV6_RE = /^[0-9a-f:]+$/i

function validateInput(
  inputKind: InputKind,
  raw: string,
): { ok: true; kind: 'email' | 'install' | 'ip_hash'; value: string } | { ok: false; message: string } {
  const trimmed = raw.trim()
  if (!trimmed) {
    return { ok: false, message: 'Enter a value to exclude.' }
  }

  if (inputKind === 'email') {
    if (!trimmed.includes('@') || trimmed.length < 4) {
      return { ok: false, message: 'Enter a valid email address.' }
    }
    return { ok: true, kind: 'email', value: trimmed.toLowerCase() }
  }

  if (inputKind === 'install') {
    if (!HEX32_RE.test(trimmed)) {
      return {
        ok: false,
        message: 'Install ID must be a 32-character hexadecimal string.',
      }
    }
    return { ok: true, kind: 'install', value: trimmed.toLowerCase() }
  }

  if (inputKind === 'ip') {
    const looksIpv4 = IPV4_RE.test(trimmed)
    const looksIpv6 = trimmed.includes(':') && IPV6_RE.test(trimmed) && trimmed.length >= 2
    if (!looksIpv4 && !looksIpv6) {
      return {
        ok: false,
        message: 'Enter a valid IPv4 (e.g. 203.0.113.42) or IPv6 address.',
      }
    }
    return { ok: true, kind: 'ip_hash', value: trimmed }
  }

  // ip_hash
  if (!HEX64_RE.test(trimmed)) {
    return {
      ok: false,
      message: 'IP Hash must be a 64-character hexadecimal SHA-256 hash.',
    }
  }
  return { ok: true, kind: 'ip_hash', value: trimmed.toLowerCase() }
}

function kindBadgeLabel(kind: ExclusionEntry['kind']): string {
  if (kind === 'email') return 'Email'
  if (kind === 'install') return 'Install ID'
  return 'IP Hash'
}

export function ExclusionsDialog({
  open,
  onOpenChange,
  exclusions,
}: ExclusionsDialogProps) {
  const queryClient = useQueryClient()
  const [inputKind, setInputKind] = React.useState<InputKind>('email')
  const [value, setValue] = React.useState('')
  const [note, setNote] = React.useState('')
  const [error, setError] = React.useState<string | null>(null)
  const [successMsg, setSuccessMsg] = React.useState<string | null>(null)
  const [deletingId, setDeletingId] = React.useState<number | null>(null)

  const invalidateAll = React.useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: ['meta'] })
    void queryClient.invalidateQueries()
  }, [queryClient])

  const addMutation = useMutation({
    mutationFn: createExclusion,
    onSuccess: (created) => {
      const wasRawIp = inputKind === 'ip'
      setValue('')
      setNote('')
      setError(null)
      setSuccessMsg(
        wasRawIp
          ? `IP address hashed on server and saved as ${created.value.slice(0, 16)}…`
          : `Added ${kindBadgeLabel(created.kind).toLowerCase()} exclusion.`,
      )
      invalidateAll()
    },
    onError: (err) => {
      setSuccessMsg(null)
      setError(
        err instanceof ApiError ? err.message : 'Failed to add exclusion.',
      )
    },
  })

  const removeMutation = useMutation({
    mutationFn: deleteExclusion,
    onMutate: (id) => {
      setDeletingId(id)
      setError(null)
      setSuccessMsg(null)
    },
    onSuccess: () => {
      setError(null)
      setSuccessMsg('Exclusion removed.')
      invalidateAll()
    },
    onError: (err) => {
      setError(
        err instanceof ApiError ? err.message : 'Failed to delete exclusion.',
      )
    },
    onSettled: () => {
      setDeletingId(null)
    },
  })

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    setSuccessMsg(null)
    const validated = validateInput(inputKind, value)
    if (!validated.ok) {
      setError(validated.message)
      return
    }
    setError(null)
    addMutation.mutate({
      kind: validated.kind,
      value: validated.value,
      note: note.trim() || undefined,
    })
  }

  const envCount = exclusions.filter((e) => e.source === 'env').length
  const dbCount = exclusions.length - envCount

  const placeholder =
    inputKind === 'email'
      ? 'dev@example.com'
      : inputKind === 'install'
        ? '32-hex install id (e.g. a1b2c3...)'
        : inputKind === 'ip'
          ? '203.0.113.42 or 2001:db8::1'
          : '64-hex sha256 ip hash'

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <ShieldBan className="size-4" />
            Dev &amp; Test Exclusions
          </DialogTitle>
          <DialogDescription>
            Records matching these emails, install IDs, or IP hashes are omitted
            from analytics whenever &ldquo;Exclude dev&rdquo; is enabled.
          </DialogDescription>
        </DialogHeader>

        {error && (
          <Alert variant="destructive">
            <AlertCircle className="size-4" />
            <AlertDescription className="text-xs">{error}</AlertDescription>
          </Alert>
        )}

        {successMsg && (
          <Alert>
            <CheckCircle2 className="size-4 text-emerald-600 dark:text-emerald-400" />
            <AlertDescription className="text-xs">{successMsg}</AlertDescription>
          </Alert>
        )}

        <form onSubmit={handleSubmit} className="space-y-2.5">
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-[210px_1fr_170px_auto]">
            <Select
              value={inputKind}
              onValueChange={(v) => {
                setInputKind(v as InputKind)
                setError(null)
              }}
            >
              <SelectTrigger className="w-full" aria-label="Exclusion type">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="email">Email</SelectItem>
                <SelectItem value="install">Install ID (32-hex)</SelectItem>
                <SelectItem value="ip">
                  IP Address (hashed on server)
                </SelectItem>
                <SelectItem value="ip_hash">IP Hash (64-hex)</SelectItem>
              </SelectContent>
            </Select>

            <Input
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={placeholder}
              className="font-mono text-xs"
              required
            />

            <Input
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="Note (e.g. My laptop)"
              className="text-xs"
            />

            <Button type="submit" size="sm" disabled={addMutation.isPending}>
              <Plus className="size-3.5" />
              {addMutation.isPending ? 'Adding...' : 'Add'}
            </Button>
          </div>

          {inputKind === 'ip' && (
            <div className="bg-muted/50 text-muted-foreground flex items-center gap-2 rounded-md border px-2.5 py-1.5 text-[11px]">
              <Info className="size-3.5 shrink-0" />
              <span>
                The raw IP address is hashed on the server using the telemetry
                salt before saving — the plaintext IP is never stored.
              </span>
            </div>
          )}
        </form>

        <div className="text-muted-foreground flex items-center justify-between text-[11px]">
          <span className="tabular-nums">
            {exclusions.length} active{' '}
            {exclusions.length === 1 ? 'exclusion' : 'exclusions'} ({envCount}{' '}
            env · {dbCount} custom)
          </span>
          <span>Env entries are read-only</span>
        </div>

        <div className="max-h-72 overflow-y-auto rounded-lg border">
          <Table>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead>Type</TableHead>
                <TableHead>Value</TableHead>
                <TableHead>Note</TableHead>
                <TableHead>Source</TableHead>
                <TableHead>Added</TableHead>
                <TableHead className="w-10" />
              </TableRow>
            </TableHeader>
            <TableBody>
              {exclusions.length === 0 ? (
                <TableRow className="hover:bg-transparent">
                  <TableCell
                    colSpan={6}
                    className="text-muted-foreground h-20 text-center text-xs"
                  >
                    No exclusions configured.
                  </TableCell>
                </TableRow>
              ) : (
                exclusions.map((entry) => (
                  <TableRow key={`${entry.source}-${entry.id}-${entry.value}`}>
                    <TableCell className="text-xs">
                      <Badge variant="outline" className="text-[11px]">
                        {kindBadgeLabel(entry.kind)}
                      </Badge>
                    </TableCell>
                    <TableCell className="max-w-[230px] font-mono text-xs">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="block truncate">{entry.value}</span>
                        </TooltipTrigger>
                        <TooltipContent className="font-mono text-[11px]">
                          {entry.value}
                        </TooltipContent>
                      </Tooltip>
                    </TableCell>
                    <TableCell className="text-muted-foreground max-w-[160px] truncate text-xs">
                      {entry.note || '—'}
                    </TableCell>
                    <TableCell className="text-xs">
                      <Badge
                        variant={entry.source === 'env' ? 'secondary' : 'outline'}
                        className="text-[11px]"
                      >
                        {entry.source === 'env' ? 'Env' : 'DB'}
                      </Badge>
                    </TableCell>
                    <TableCell className="text-muted-foreground tabular-nums whitespace-nowrap text-xs">
                      {entry.created_at > 0
                        ? formatDateTime(entry.created_at)
                        : '—'}
                    </TableCell>
                    <TableCell className="text-right">
                      {entry.source === 'env' ? (
                        <Tooltip>
                          <TooltipTrigger asChild>
                            <span className="text-muted-foreground inline-flex items-center justify-center p-1">
                              <Lock className="size-3.5" />
                            </span>
                          </TooltipTrigger>
                          <TooltipContent>
                            Configured via environment variable (read-only)
                          </TooltipContent>
                        </Tooltip>
                      ) : (
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          onClick={() => removeMutation.mutate(entry.id)}
                          disabled={
                            removeMutation.isPending && deletingId === entry.id
                          }
                          aria-label={`Remove exclusion ${entry.value}`}
                        >
                          <Trash2 className="text-destructive size-3.5" />
                        </Button>
                      )}
                    </TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
        </div>
      </DialogContent>
    </Dialog>
  )
}
