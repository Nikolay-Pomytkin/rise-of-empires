import * as React from 'react'
import { useQuery } from '@tanstack/react-query'
import { ChevronLeft, ChevronRight, ImageIcon, RefreshCw } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Skeleton } from '@/components/ui/skeleton'
import { getFeedback, getFeedbackScreenshot } from '@/lib/api'
import { formatDateTime, formatNumber, formatPct, labelFor } from '@/lib/format'
import type { FeedbackMatch, FeedbackReport } from '@/lib/types'

const PAGE_SIZE = 25

function label(key: string) {
  return labelFor(undefined, key.replace(/([a-z])([A-Z])/g, '$1 $2'))
}

function MatchDetails({ match }: { match: FeedbackMatch }) {
  const { ruler, camera, selected } = match
  const fields = [
    ['Map seed', match.seed],
    ['Opening', match.opening],
    ['Opponents', `${match.opponents} · ${match.difficulty}`],
    ['Victory', match.victory],
    ['Building requirements', match.requirements ? 'On' : 'Off'],
    ['Goals', match.goals ? 'On' : 'Off'],
    ['Tick rate', `${match.tick_rate} per second`],
    ['Ruler', ruler ? `${label(ruler.leader)} · ${label(ruler.empire)}` : '—'],
    ['Population', `${match.population} / ${match.population_cap}`],
    ['Camera', camera ? `(${camera.grid.join(', ')}) · ${camera.zoom}×` : '—'],
  ]
  return (
    <details>
      <summary className="cursor-pointer font-medium">
        Match details · {label(match.map)} · {label(match.age)} · Tick {match.tick}
      </summary>
      <dl className="bg-muted mt-2 grid gap-3 rounded-md p-3 tabular-nums sm:grid-cols-2 xl:grid-cols-4">
        {fields.map(([name, value]) => (
          <div key={name}>
            <dt className="text-muted-foreground">{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
        <div className="sm:col-span-2">
          <dt className="text-muted-foreground">Resources</dt>
          <dd>
            {Object.entries(match.resources)
              .map(([key, count]) => `${formatNumber(count)} ${key}`).join(' · ')}
          </dd>
        </div>
        <div className="col-span-full">
          <dt className="text-muted-foreground">Selection</dt>
          {selected.length === 0 && <dd>None</dd>}
          {selected.map((entity, index) => (
            <dd key={index}>
              {label(Object.values(entity.kind)[0])} #{entity.id} at ({entity.grid.join(', ')})
              {entity.owner != null && ` · Player ${entity.owner}`}
              {entity.health && ` · ${entity.health.join('/')} HP`}
              {entity.construction != null && ` · ${formatPct(entity.construction * 100)} built`}
            </dd>
          ))}
        </div>
      </dl>
    </details>
  )
}

// Mounted only while the operator is viewing this attachment. Cancel in-flight
// requests on close and discard private data as soon as the view unmounts.
function Screenshot({ id }: { id: string }) {
  const query = useQuery({
    queryKey: ['feedback', 'screenshot', id],
    queryFn: ({ signal }) => getFeedbackScreenshot(id, signal),
    gcTime: 0,
    retry: false,
  })
  const [broken, setBroken] = React.useState(false)

  if (query.isPending) return <p role="status" className="text-xs">Loading screenshot…</p>
  if (query.isError || broken) {
    return (
      <Alert variant="destructive">
        <AlertDescription>
          Unable to display the screenshot. Close it and try again.
        </AlertDescription>
      </Alert>
    )
  }

  return (
    <img
      src={`data:image/png;base64,${query.data.screenshot}`}
      alt="Game window shared by the player"
      className="mx-auto max-h-[70dvh] min-w-0 max-w-full rounded-md object-contain"
      onError={() => setBroken(true)}
    />
  )
}

function Report({ report }: { report: FeedbackReport }) {
  const { id, message, received_at, context, has_screenshot } = report
  return (
    <li className="space-y-2 py-4 text-xs wrap-anywhere">
      <div className="text-muted-foreground flex flex-wrap items-center gap-2">
        <Badge variant="secondary">{label(context.mode)}</Badge>
        <span>
          {context.platform === 'macos' ? 'macOS' : label(context.platform)} · v{context.version} · Protocol {context.protocol_version}
        </span>
        <time className="tabular-nums sm:ml-auto" dateTime={new Date(received_at * 1000).toISOString()}>
          {formatDateTime(received_at)}
        </time>
      </div>
      <p dir="auto" className="text-sm leading-relaxed whitespace-pre-wrap">{message}</p>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-muted-foreground">Report ID <code className="select-all">{id}</code></span>
        {has_screenshot && (
          <Dialog>
            <DialogTrigger asChild>
              <Button variant="outline" size="xs">
                <ImageIcon className="size-3.5" />
                View screenshot
                <span className="sr-only"> for report {id}</span>
              </Button>
            </DialogTrigger>
            <DialogContent className="max-h-[95dvh] overflow-y-auto sm:max-w-5xl">
              <DialogHeader className="min-w-0 pr-5">
                <DialogTitle>Player screenshot</DialogTitle>
                <DialogDescription className="wrap-anywhere">Report ID {id}</DialogDescription>
              </DialogHeader>
              <Screenshot id={id} />
            </DialogContent>
          </Dialog>
        )}
      </div>
      {'map' in context && <MatchDetails match={context} />}
    </li>
  )
}

export function FeedbackPage() {
  const [offset, setOffset] = React.useState(0)
  const query = useQuery({
    queryKey: ['feedback', offset],
    queryFn: ({ signal }) => getFeedback(PAGE_SIZE, offset, signal),
    gcTime: 0,
  })
  const { items, total } = query.data ?? { items: [], total: 0 }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Feedback inbox</h1>
          <p className="text-muted-foreground text-xs">
            Private reports sent by players, newest first.
          </p>
        </div>
        <Button variant="outline" size="sm" disabled={query.isFetching} onClick={() => query.refetch()}>
          <RefreshCw className={query.isFetching ? 'animate-spin' : ''} />
          Refresh
        </Button>
      </div>

      {query.isError ? (
        <Alert variant="destructive">
          <AlertDescription>Unable to load feedback. Refresh to try again.</AlertDescription>
        </Alert>
      ) : query.isPending ? (
        <div role="status">
          <span className="sr-only">Loading feedback…</span>
          <Skeleton className="h-40 w-full" />
        </div>
      ) : (
        <Card className="py-0">
          <CardContent>
            {items.length === 0 ? (
              <p role="status" className="text-muted-foreground py-8 text-center text-sm">
                {offset > 0 ? 'No more reports on this page.' : 'No feedback received yet.'}
              </p>
            ) : (
              <ol className="divide-y" aria-label="Player reports">
                {items.map((report) => <Report key={report.id} report={report} />)}
              </ol>
            )}
          </CardContent>
        </Card>
      )}

      {(total > PAGE_SIZE || offset > 0) && (
        <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-2 text-xs">
          <span role="status" className="tabular-nums">
            {items.length > 0 && !query.isError &&
              `Showing ${formatNumber(offset + 1)}–${formatNumber(offset + items.length)} of ${formatNumber(total)}`}
          </span>
          <div className="flex items-center gap-1.5">
            <Button
              variant="outline"
              size="xs"
              disabled={offset === 0 || query.isFetching}
              onClick={() => setOffset(offset - PAGE_SIZE)}
            >
              <ChevronLeft className="size-3.5" />
              Previous
            </Button>
            <Button
              variant="outline"
              size="xs"
              disabled={offset + PAGE_SIZE >= total || query.isFetching}
              onClick={() => setOffset(offset + PAGE_SIZE)}
            >
              Next
              <ChevronRight className="size-3.5" />
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}
