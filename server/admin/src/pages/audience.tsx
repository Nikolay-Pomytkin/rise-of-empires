import type { ColumnDef } from '@tanstack/react-table'
import { Filter } from 'lucide-react'
import { ChartCard } from '@/components/chart-card'
import { DataTable } from '@/components/data-table'
import { KpiCard } from '@/components/kpi-card'
import { Button } from '@/components/ui/button'
import { useFilters } from '@/lib/filters'
import { formatNumber, formatPct } from '@/lib/format'
import type { PerformanceResponse } from '@/lib/types'

type Country = PerformanceResponse['countries'][number]
type Language = PerformanceResponse['languages'][number]

const regions = new Intl.DisplayNames('en', { type: 'region' })
const languages = new Intl.DisplayNames('en', { type: 'language' })

function label(names: Intl.DisplayNames, code: string) {
  if (!code) return 'Unknown'
  try {
    const name = names.of(code)
    if (name && name !== code) return `${name} · ${code}`
  } catch {
    // Some short or truncated Accept-Language tags aren't valid locales.
  }
  return code
}

function share(count: number, total: number) {
  return total ? (100 * count) / total : null
}

function Reach({ count, total }: { count: number; total: number }) {
  const pct = share(count, total)
  return (
    <div className="min-w-24 space-y-1.5 tabular-nums">
      <div className="flex justify-between gap-3">
        <span className="font-medium">{formatNumber(count)}</span>
        <span className="text-muted-foreground">{formatPct(pct)}</span>
      </div>
      <div className="bg-muted h-1 rounded-full" aria-hidden>
        <div className="bg-chart-1 h-full rounded-full" style={{ width: `${pct ?? 0}%` }} />
      </div>
    </div>
  )
}

function ratio(part: number, total: number) {
  return `${formatNumber(part)} of ${formatNumber(total)}`
}

function Rate({ pct, count, total }: { pct: number | null; count: number; total: number }) {
  return (
    <div className="tabular-nums">
      <div className="font-medium">{formatPct(pct)}</div>
      <div className="text-muted-foreground text-[11px]">
        {total ? ratio(count, total) : 'None eligible'}
      </div>
    </div>
  )
}

function countryColumns(total: number, select?: (code: string) => void): ColumnDef<Country>[] {
  return [
    {
      header: 'Country',
      accessorFn: (row) => label(regions, row.country),
      cell: ({ row, getValue }) =>
        select && row.original.country ? (
          <button
            type="button"
            className="group inline-flex cursor-pointer items-center gap-1.5 text-left font-medium hover:underline"
            onClick={() => select(row.original.country)}
            aria-label={`Filter dashboard to ${getValue<string>()}`}
          >
            {getValue<string>()}
            <Filter className="text-muted-foreground size-3 shrink-0 group-hover:text-foreground" />
          </button>
        ) : (
          <span className="font-medium">{getValue<string>()}</span>
        ),
    },
    {
      header: 'Installs',
      accessorKey: 'players',
      cell: ({ row }) => <Reach count={row.original.players} total={total} />,
    },
    {
      header: 'New',
      accessorKey: 'new_installs',
      cell: ({ row }) => formatNumber(row.original.new_installs),
    },
    {
      header: 'First match',
      accessorFn: (row) => row.activation_pct ?? undefined,
      sortUndefined: 'last',
      cell: ({ row: { original: r } }) => (
        <Rate pct={r.activation_pct} count={r.activated} total={r.new_installs} />
      ),
    },
    {
      header: 'Return play',
      accessorFn: (row) => row.return_pct ?? undefined,
      sortUndefined: 'last',
      cell: ({ row: { original: r } }) => (
        <Rate pct={r.return_pct} count={r.returned} total={r.return_eligible} />
      ),
    },
    {
      header: 'Starters',
      accessorKey: 'starters',
      cell: ({ row }) => formatNumber(row.original.starters),
    },
    {
      header: 'Sessions',
      accessorKey: 'sessions',
      cell: ({ row }) => formatNumber(row.original.sessions),
    },
    {
      header: 'Starts',
      accessorKey: 'matches',
      cell: ({ row }) => formatNumber(row.original.matches),
    },
  ]
}

export function Audience({ data, loading }: { data?: PerformanceResponse; loading: boolean }) {
  const { filters, setFilters } = useFilters()
  const summary = data?.audience
  if (!summary || !summary.players) {
    return (
      <ChartCard
        title="Reporting installs"
        loading={loading}
        empty
        emptyMessage="No usage reports match these filters."
      >
        {null}
      </ChartCard>
    )
  }

  const { players, new_installs, activated, return_eligible, returned } = summary
  const unknown = data.countries.find((row) => !row.country)?.players ?? 0
  const languageColumns: ColumnDef<Language>[] = [
    {
      header: 'Language',
      accessorFn: (row) =>
        row.lang === '(other)' ? 'Other languages' : label(languages, row.lang),
    },
    {
      header: 'Installs',
      accessorKey: 'players',
      cell: ({ row }) => <Reach count={row.original.players} total={players} />,
    },
  ]

  return (
    <>
      <div className="grid gap-3 min-[370px]:grid-cols-2 xl:grid-cols-4">
        <KpiCard
          label="Reporting installs"
          value={formatNumber(players)}
          subtitle={<span className="whitespace-normal">{formatNumber(new_installs)} new installs</span>}
        />
        <KpiCard
          label="Country coverage"
          value={formatPct(share(players - unknown, players))}
          subtitle={
            <span className="whitespace-normal">
              {formatNumber(players - unknown)} known · {formatNumber(unknown)} unknown
            </span>
          }
        />
        <KpiCard
          label="First match"
          value={formatPct(summary.activation_pct)}
          subtitle={
            <span className="whitespace-normal">
              {new_installs ? `${ratio(activated, new_installs)} new installs` : 'No new installs'}
            </span>
          }
        />
        <KpiCard
          label="Return play"
          value={formatPct(summary.return_pct)}
          subtitle={
            <span className="whitespace-normal">
              {return_eligible ? `${ratio(returned, return_eligible)} eligible starters` : 'No eligible starters'}
            </span>
          }
        />
      </div>

      <ChartCard
        title="Reach and play by country"
        description="Each install counts once under its first known country from Cloudflare in the filtered reports. Shares include unknowns. Usage reports are optional and install IDs can reset, so these counts can differ from people or downloads."
      >
        <div className="space-y-3">
          <div className="text-muted-foreground grid gap-3 text-xs leading-relaxed md:grid-cols-2">
            <p>
              <strong className="text-foreground">First match</strong> measures how many installs
              first seen in this period started a match in it. Recent installs have less time to play.
            </p>
            <p>
              <strong className="text-foreground">Return play</strong> counts another start at least
              24 hours after the first in range. All starters with 24 hours of follow-up qualify.
              Longer ranges allow more time to return.
            </p>
          </div>
          {filters.mode && (
            <p className="text-muted-foreground text-xs">
              Mode limits reach to sessions with that mode. Only starts in the chosen mode count,
              so first-match rates reflect a preselected audience.
            </p>
          )}
          <DataTable
            columns={countryColumns(
              players,
              filters.country ? undefined : (country) => setFilters({ country }),
            )}
            data={data.countries}
            initialSorting={[{ id: 'players', desc: true }]}
            searchable={data.countries.length > 10}
            searchPlaceholder="Find a country or code..."
            pageSize={10}
            className="tabular-nums [&_tr>:first-child]:sticky [&_tr>:first-child]:left-0 [&_tr>:first-child]:max-w-44 [&_tr>:first-child]:bg-card [&_tr>:first-child]:whitespace-normal"
            toolbarExtra={filters.country && (
              <Button variant="outline" size="xs" onClick={() => setFilters({ country: '' })}>
                Show all countries
              </Button>
            )}
          />
          <p className="text-muted-foreground text-xs">
            Starters count installs with a match start. Starts count matches per install.
            Filtering by country keeps only reports from that country and recalculates the totals.
          </p>
        </div>
      </ChartCard>

      <ChartCard
        title="Language preferences"
        description="Each install counts once under its first known language preference (Accept-Language). Shares include unknowns. “Other languages” includes tags outside the top 50 and, when filtering by country, platform, version or mode, tags with fewer than 5 installs."
      >
        <DataTable
          columns={languageColumns}
          data={data.languages}
          initialSorting={[{ id: 'players', desc: true }]}
          searchable={data.languages.length > 8}
          searchPlaceholder="Find a language or tag..."
          pageSize={8}
        />
      </ChartCard>
    </>
  )
}
