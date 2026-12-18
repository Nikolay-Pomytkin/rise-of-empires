import * as React from 'react'
import { AlertCircle, BarChart3 } from 'lucide-react'
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { cn } from '@/lib/utils'

export interface ChartCardProps {
  title: React.ReactNode
  description?: React.ReactNode
  action?: React.ReactNode
  loading?: boolean
  empty?: boolean
  emptyMessage?: string
  error?: string | null
  skeletonHeight?: number
  className?: string
  contentClassName?: string
  children: React.ReactNode
}

export function ChartCard({
  title,
  description,
  action,
  loading = false,
  empty = false,
  emptyMessage = 'No data for the selected filters.',
  error = null,
  skeletonHeight = 240,
  className,
  contentClassName,
  children,
}: ChartCardProps) {
  return (
    <Card className={cn('min-w-0', className)}>
      <CardHeader>
        <CardTitle className="text-sm">{title}</CardTitle>
        {description && <CardDescription>{description}</CardDescription>}
        {action && <CardAction>{action}</CardAction>}
      </CardHeader>

      <CardContent className={cn('min-w-0', contentClassName)}>
        {loading ? (
          <Skeleton
            className="w-full rounded-lg"
            style={{ height: skeletonHeight }}
          />
        ) : error ? (
          <div
            className="text-destructive flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed py-10 text-center text-xs"
            style={{ minHeight: Math.min(skeletonHeight, 180) }}
          >
            <AlertCircle className="size-4" />
            <span>{error}</span>
          </div>
        ) : empty ? (
          <div
            className="text-muted-foreground flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed py-10 text-center text-xs"
            style={{ minHeight: Math.min(skeletonHeight, 180) }}
          >
            <BarChart3 className="size-4 opacity-60" />
            <span>{emptyMessage}</span>
          </div>
        ) : (
          <div className="min-w-0">{children}</div>
        )}
      </CardContent>
    </Card>
  )
}
