/**
 * AlertFeed: real-time alert stream from the SSE endpoint.
 *
 * Colour-coded by severity:
 *   critical - red    high - orange    medium - amber    low - slate
 */

import { useAlertStream } from '../hooks/useAlertStream'
import type { Alert, AlertSeverity } from '../types'

const SEVERITY_STYLES: Record<AlertSeverity, string> = {
  critical: 'border-red-500/40    bg-red-500/10    text-red-400',
  high:     'border-orange-500/40 bg-orange-500/10 text-orange-400',
  medium:   'border-amber-500/40  bg-amber-500/10  text-amber-400',
  low:      'border-slate-500/40  bg-slate-500/10  text-slate-400',
}

const SEVERITY_BADGE: Record<AlertSeverity, string> = {
  critical: 'bg-red-500/20    text-red-300',
  high:     'bg-orange-500/20 text-orange-300',
  medium:   'bg-amber-500/20  text-amber-300',
  low:      'bg-slate-500/20  text-slate-300',
}

function SeverityBadge({ severity }: { severity: AlertSeverity }) {
  return (
    <span className={`px-2 py-0.5 rounded text-xs font-semibold uppercase tracking-wide font-mono ${SEVERITY_BADGE[severity]}`}>
      {severity}
    </span>
  )
}

function AlertRow({ alert }: { alert: Alert }) {
  return (
    <li className={`animate-slide-in border rounded-lg px-4 py-3 grid grid-cols-[auto_1fr_auto] gap-x-3 items-start ${SEVERITY_STYLES[alert.severity]}`}>
      <span className="text-xs font-mono text-muted mt-0.5 shrink-0 w-20">
        {new Date(alert.timestamp).toLocaleTimeString('en-AU', { hour:'2-digit', minute:'2-digit', second:'2-digit', timeZone: 'Australia/Sydney' })}
      </span>
      <div className="min-w-0">
        <p className="text-sm font-medium truncate">{alert.reason || alert.category}</p>
        <p className="text-xs text-muted mt-0.5 font-mono">
          {alert.student_id} · {alert.hostname}
        </p>
      </div>
      <SeverityBadge severity={alert.severity} />
    </li>
  )
}

export function AlertFeed() {
  const { alerts, connected } = useAlertStream()

  return (
    <section aria-label="Live alerts">
      <div className="flex items-center justify-between mb-3">
        <h2 className="text-xs font-semibold text-muted uppercase tracking-widest">Live Alerts</h2>
        <span className="flex items-center gap-1.5 text-xs text-muted">
          <span className={`w-2 h-2 rounded-full ${connected ? 'bg-success animate-pulse-dot' : 'bg-muted'}`} />
          {connected ? 'Live' : 'Disconnected'}
        </span>
      </div>

      {alerts.length === 0 ? (
        <div className="bg-surface-raised border border-surface-border rounded-lg p-8 text-center text-muted text-sm">
          No alerts yet. The agent will push alerts here in real time.
        </div>
      ) : (
        <ul className="space-y-2" aria-live="polite">
          {alerts.map((a) => <AlertRow key={a.id} alert={a} />)}
        </ul>
      )}
    </section>
  )
}
