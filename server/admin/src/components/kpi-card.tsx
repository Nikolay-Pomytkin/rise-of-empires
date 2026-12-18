import * as React from 'react'
import { areaY, defineChart, lineY } from '@tanstack/charts'
import { Chart } from '@tanstack/charts/react'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { ArrowDownRight, ArrowUpRight, Minus } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { formatDelta } from '@/lib/format'
import { cn } from '@/lib/utils'

export interface KpiCardProps {
  label: string
  value: React.ReactNode
  deltaPct?: number | null
  /** When true, negative deltas are shown as positive/green (e.g. slow FPS %, error rate). */
  invertDelta?: boolean
  subtitle?: React.ReactNode
  sparkline?: readonly number[]
  sparklineColor?: string
  loading?: boolean
  className?: string
}

interface SparkPoint {
  i: number
  v: number
}

function MiniSparkline({
  values,
  color = 'var(--chart-1)',
  label,
}: {
  values: readonly number[]
  color?: string
  label: string
}) {
  const definition = React.useMemo(() => {
    const rows: SparkPoint[] = values.map((v, i) => ({ i, v }))
    return defineChart({
      marks: [
        areaY(rows, {
          x: 'i',
          y: 'v',
          fill: color,
          fillOpacity: 0.14,
        }),
        lineY(rows, {
          x: 'i',
          y: 'v',
          stroke: color,
          strokeWidth: 1.75,
        }),
      ],
      scales: {
        x: {
          scale: scaleLinear,
          axis: false,
          grid: false,
        },
        y: {
          scale: scaleLinear,
          axis: false,
          grid: false,
          nice: false,
        },
      },
      margin: { top: 2, right: 2, bottom: 2, left: 2 },
    })
  }, [values, color])

  if (values.length < 2) return null

  return (
    <div className="mt-2 h-8 w-full min-w-0">
      <Chart definition={definition} height={32} ariaLabel={`${label} trend`} />
    </div>
  )
}

export function KpiCard({
  label,
  value,
  deltaPct,
  invertDelta = false,
  subtitle,
  sparkline,
  sparklineColor,
  loading = false,
  className,
}: KpiCardProps) {
  const hasDelta =
    deltaPct !== null && deltaPct !== undefined && !Number.isNaN(deltaPct)
  const isFlat = hasDelta && Math.abs(deltaPct) < 0.05
  const isGood = hasDelta && (invertDelta ? deltaPct < 0 : deltaPct > 0)
  const isBad = hasDelta && (invertDelta ? deltaPct > 0 : deltaPct < 0)

  const badgeVariant = isFlat
    ? 'secondary'
    : isGood
      ? 'success'
      : isBad
        ? 'destructive'
        : 'secondary'

  return (
    <Card className={cn('gap-2 py-4', className)}>
      <CardContent className="flex h-full flex-col justify-between gap-1.5 px-4">
        <div className="flex items-center justify-between gap-2">
          <span className="text-muted-foreground truncate text-xs font-medium">
            {label}
          </span>
          {loading ? (
            <Skeleton className="h-5 w-12" />
          ) : hasDelta ? (
            <Badge variant={badgeVariant} className="tabular-nums px-1.5 py-0 text-[11px]">
              {isFlat ? (
                <Minus className="size-3" />
              ) : deltaPct > 0 ? (
                <ArrowUpRight className="size-3" />
              ) : (
                <ArrowDownRight className="size-3" />
              )}
              {formatDelta(deltaPct)}
            </Badge>
          ) : null}
        </div>

        {loading ? (
          <Skeleton className="h-7 w-24" />
        ) : (
          <div className="tabular-nums text-2xl font-semibold tracking-tight">
            {value}
          </div>
        )}

        {loading ? (
          <Skeleton className="h-3.5 w-32" />
        ) : subtitle ? (
          <div className="text-muted-foreground truncate text-xs">
            {subtitle}
          </div>
        ) : null}

        {!loading && sparkline && sparkline.length >= 2 && (
          <MiniSparkline
            values={sparkline}
            color={sparklineColor}
            label={label}
          />
        )}
      </CardContent>
    </Card>
  )
}
