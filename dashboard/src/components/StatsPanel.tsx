/**
 * StatsPanel: aggregate activity statistics.
 * Polls /api/v1/events/summary every 30 seconds.
 */

import { useEffect, useState } from 'react'
import { getActivitySummary } from '../api/client'
import type { ActivitySummary } from '../types'

function Stat({ label, value, colour }: { label: string; value: number; colour: string }) {
  return (
    <div className="bg-surface-raised border border-surface-border rounded-lg p-4">
      <p className="text-xs text-muted uppercase tracking-widest">{label}</p>
      <p className={`text-3xl font-semibold font-mono mt-1 ${colour}`}>
        {value.toLocaleString()}
      </p>
    </div>
  )
}

export function StatsPanel() {
  const [stats, setStats] = useState<ActivitySummary | null>(null)

  useEffect(() => {
    const load = () => getActivitySummary().then(setStats).catch(console.error)
    load()
    const id = setInterval(load, 30_000)
    return () => clearInterval(id)
  }, [])

  if (!stats) {
    return <div className="animate-pulse h-28 bg-surface-raised rounded-lg border border-surface-border" />
  }

  return (
    <section aria-label="Activity statistics">
      <h2 className="text-xs font-semibold text-muted uppercase tracking-widest mb-3">
        Activity Summary
      </h2>
      <div className="grid grid-cols-2 sm:grid-cols-5 gap-3 mb-5">
        <Stat label="Total"     value={stats.total}     colour="text-white"   />
        <Stat label="Allowed"   value={stats.allowed}   colour="text-success" />
        <Stat label="Blocked"   value={stats.blocked}   colour="text-danger"  />
        <Stat label="Flagged"   value={stats.flagged}   colour="text-warning" />
        <Stat label="Inspected" value={stats.inspected} colour="text-brand"   />
      </div>

      {stats.top_blocked.length > 0 && (
        <div className="bg-surface-raised border border-surface-border rounded-lg p-4">
          <h3 className="text-xs font-semibold text-muted uppercase tracking-widest mb-3">
            Top Blocked Domains
          </h3>
          <ol className="space-y-2">
            {stats.top_blocked.map(({ hostname, count }, i) => (
              <li key={hostname} className="flex items-center justify-between gap-3">
                <span className="flex items-center gap-2 min-w-0">
                  <span className="text-xs text-muted w-4 text-right shrink-0">{i + 1}</span>
                  <span className="text-sm font-mono text-white truncate">{hostname}</span>
                </span>
                <span className="text-sm font-mono text-danger shrink-0">{count}</span>
              </li>
            ))}
          </ol>
        </div>
      )}
    </section>
  )
}
