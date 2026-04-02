/**
 * SafeNet Dashboard: application shell.
 *
 * Three tabs:
 *   Monitor  - live alert feed + activity stats
 *   Policies - filter rule management
 *   Reports  - historical activity log (stub)
 */

import { useState } from 'react'
import { AlertFeed }    from './components/AlertFeed'
import { PolicyEditor } from './components/PolicyEditor'
import { StatsPanel }   from './components/StatsPanel'

type Tab = 'monitor' | 'policies' | 'reports'

export default function App() {
  const [tab, setTab] = useState<Tab>('monitor')

  return (
    <div className="min-h-screen bg-surface text-white font-sans">

      {/* Nav */}
      <header className="border-b border-surface-border px-6 py-4 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <svg className="w-6 h-6 text-brand" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} aria-hidden>
            <path strokeLinecap="round" strokeLinejoin="round" d="M12 2L3 7v5c0 5.25 3.75 10.15 9 11.35C17.25 22.15 21 17.25 21 12V7l-9-5z" />
          </svg>
          <span className="font-semibold text-base tracking-tight">SafeNet</span>
          <span className="hidden sm:inline text-xs text-muted">Student Safety Platform</span>
        </div>

        <nav className="flex gap-1" role="tablist">
          {(['monitor', 'policies', 'reports'] as Tab[]).map((t) => (
            <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)}
              className={`px-3 py-1.5 rounded text-sm font-medium capitalize transition-colors
                ${tab === t ? 'bg-brand text-white' : 'text-muted hover:text-white'}`}>
              {t}
            </button>
          ))}
        </nav>
      </header>

      {/* Content */}
      <main className="max-w-5xl mx-auto px-6 py-8 space-y-8">
        {tab === 'monitor' && (
          <>
            <StatsPanel />
            <AlertFeed />
          </>
        )}
        {tab === 'policies' && <PolicyEditor />}
        {tab === 'reports'  && (
          <div className="bg-surface-raised border border-surface-border rounded-lg p-8 text-center text-muted text-sm">
            Historical reporting: connect to <code className="font-mono text-xs bg-surface px-1.5 py-0.5 rounded">/api/v1/events</code> to build custom reports.
          </div>
        )}
      </main>

      <footer className="border-t border-surface-border px-6 py-4 text-center text-xs text-muted">
        SafeNet v0.1.0 · Rust agent · Python classifier · React dashboard
      </footer>
    </div>
  )
}
