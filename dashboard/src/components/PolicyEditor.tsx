/**
 * PolicyEditor: CRUD interface for filter rules.
 *
 * Table of existing rules with toggle (enable/disable) and delete.
 * Form to create a new rule.
 * Every mutation triggers a background cache sync in the Python API
 * which pushes updated rules to the Rust agent automatically.
 */

import { useEffect, useReducer, useState } from 'react'
import { createPolicy, deletePolicy, getPolicies, updatePolicy } from '../api/client'
import type { FilterRule, FilterRuleCreate, RuleAction, ContentCategory } from '../types'

// ── State ─────────────────────────────────────────────────────────────────────

type State = { rules: FilterRule[]; loading: boolean }
type Action =
  | { type: 'SET';    payload: FilterRule[] }
  | { type: 'ADD';    payload: FilterRule }
  | { type: 'UPDATE'; payload: FilterRule }
  | { type: 'REMOVE'; payload: number }

function reducer(s: State, a: Action): State {
  switch (a.type) {
    case 'SET':    return { rules: a.payload, loading: false }
    case 'ADD':    return { ...s, rules: [...s.rules, a.payload] }
    case 'UPDATE': return { ...s, rules: s.rules.map((r) => r.id === a.payload.id ? a.payload : r) }
    case 'REMOVE': return { ...s, rules: s.rules.filter((r) => r.id !== a.payload) }
    default:       return s
  }
}

// ── Action colour ─────────────────────────────────────────────────────────────

const ACTION_COLOUR: Record<RuleAction, string> = {
  allow:   'text-success',
  block:   'text-danger',
  inspect: 'text-brand',
  flag:    'text-warning',
}

// ── Create form ───────────────────────────────────────────────────────────────

function CreateForm({ onCreated, onError }: {
  onCreated: (r: FilterRule) => void
  onError:   (m: string) => void
}) {
  const [form, setForm]       = useState<FilterRuleCreate>({
    name: '', category: 'social', domains: [], action: 'block', enabled: true,
  })
  const [domainsRaw, setDR]   = useState('')
  const [saving, setSaving]   = useState(false)

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    const domains = domainsRaw.split(/[\n,]+/).map((d) => d.trim().toLowerCase()).filter(Boolean)
    if (!form.name.trim() || !domains.length) {
      onError('Name and at least one domain are required.')
      return
    }
    setSaving(true)
    try {
      const created = await createPolicy({ ...form, domains })
      onCreated(created)
      setForm({ name: '', category: 'social', domains: [], action: 'block', enabled: true })
      setDR('')
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed to create rule.')
    } finally { setSaving(false) }
  }

  const input = 'bg-surface border border-surface-border rounded px-3 py-2 text-sm text-white placeholder-muted focus:outline-none focus:border-brand w-full'
  const label = 'text-xs text-muted block mb-1'

  return (
    <form onSubmit={submit} className="bg-surface-raised border border-surface-border rounded-lg p-5 space-y-4">
      <h3 className="text-sm font-semibold text-white">New Rule</h3>
      <div className="grid sm:grid-cols-2 gap-4">
        <div>
          <label className={label}>Name</label>
          <input className={input} placeholder="Block social media" value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })} />
        </div>
        <div>
          <label className={label}>Category</label>
          <select className={input} value={form.category}
            onChange={(e) => setForm({ ...form, category: e.target.value as ContentCategory })}>
            {['adult','self_harm','cyberbullying','violence','gambling','social','gaming','streaming','education','news','shopping','unknown'].map((c) => (
              <option key={c} value={c}>{c}</option>
            ))}
          </select>
        </div>
        <div>
          <label className={label}>Action</label>
          <select className={input} value={form.action}
            onChange={(e) => setForm({ ...form, action: e.target.value as RuleAction })}>
            <option value="block">Block</option>
            <option value="inspect">Inspect (TLS MITM + AI)</option>
            <option value="flag">Flag</option>
            <option value="allow">Allow</option>
          </select>
        </div>
        <div className="flex items-end">
          <label className="flex items-center gap-2 text-sm text-white cursor-pointer">
            <input type="checkbox" className="w-4 h-4 accent-brand" checked={form.enabled}
              onChange={(e) => setForm({ ...form, enabled: e.target.checked })} />
            Enabled
          </label>
        </div>
      </div>
      <div>
        <label className={label}>Domains (comma or newline separated)</label>
        <textarea rows={3} className={`${input} font-mono resize-none`}
          placeholder="tiktok.com&#10;instagram.com" value={domainsRaw}
          onChange={(e) => setDR(e.target.value)} />
      </div>
      <button type="submit" disabled={saving}
        className="bg-brand hover:bg-brand-dim disabled:opacity-50 text-white text-sm font-medium px-5 py-2 rounded transition-colors">
        {saving ? 'Saving…' : 'Create Rule'}
      </button>
    </form>
  )
}

// ── Rule row ──────────────────────────────────────────────────────────────────

function RuleRow({ rule, onToggle, onDelete }: {
  rule:     FilterRule
  onToggle: (r: FilterRule) => void
  onDelete: (id: number) => void
}) {
  return (
    <tr className="border-t border-surface-border hover:bg-white/[0.02] transition-colors">
      <td className="px-4 py-3 text-sm text-white font-medium">{rule.name}</td>
      <td className="px-4 py-3 text-xs text-muted font-mono">{rule.category}</td>
      <td className={`px-4 py-3 text-xs font-semibold uppercase font-mono ${ACTION_COLOUR[rule.action]}`}>{rule.action}</td>
      <td className="px-4 py-3 text-xs text-muted font-mono max-w-[160px] truncate">
        {rule.domains.slice(0, 2).join(', ')}{rule.domains.length > 2 && ` +${rule.domains.length - 2}`}
      </td>
      <td className="px-4 py-3">
        <button onClick={() => onToggle(rule)} aria-label={rule.enabled ? 'Disable' : 'Enable'}
          className={`relative w-9 h-5 rounded-full transition-colors ${rule.enabled ? 'bg-brand' : 'bg-surface-border'}`}>
          <span className={`absolute top-0.5 w-4 h-4 bg-white rounded-full shadow transition-transform ${rule.enabled ? 'translate-x-4' : 'translate-x-0.5'}`} />
        </button>
      </td>
      <td className="px-4 py-3">
        <button onClick={() => onDelete(rule.id)}
          className="text-xs text-muted hover:text-danger transition-colors">Delete</button>
      </td>
    </tr>
  )
}

// ── Main component ────────────────────────────────────────────────────────────

export function PolicyEditor() {
  const [state, dispatch] = useReducer(reducer, { rules: [], loading: true })
  const [alert, setAlert] = useState<string | null>(null)
  const [alertOk, setAlertOk] = useState(false)

  useEffect(() => {
    getPolicies()
      .then((r) => dispatch({ type: 'SET', payload: r }))
      .catch(() => setAlert('Failed to load rules.'))
  }, [])

  function showAlert(msg: string, ok = false) { setAlert(msg); setAlertOk(ok); setTimeout(() => setAlert(null), 4000) }

  async function handleToggle(rule: FilterRule) {
    try {
      const updated = await updatePolicy(rule.id, { enabled: !rule.enabled })
      dispatch({ type: 'UPDATE', payload: updated })
      showAlert(`Rule "${rule.name}" ${updated.enabled ? 'enabled' : 'disabled'}.`, true)
    } catch { showAlert('Failed to update rule.') }
  }

  async function handleDelete(id: number) {
    try {
      await deletePolicy(id)
      dispatch({ type: 'REMOVE', payload: id })
      showAlert('Rule deleted.', true)
    } catch { showAlert('Failed to delete rule.') }
  }

  return (
    <section>
      <h2 className="text-xs font-semibold text-muted uppercase tracking-widest mb-3">Filter Rules</h2>

      {alert && (
        <div role="alert" className={`mb-4 px-4 py-3 rounded-lg border text-sm font-medium animate-slide-in
          ${alertOk ? 'bg-success/10 border-success/30 text-success' : 'bg-danger/10 border-danger/30 text-danger'}`}>
          {alert}
        </div>
      )}

      <div className="bg-surface-raised border border-surface-border rounded-lg overflow-x-auto mb-6">
        {state.loading ? (
          <p className="p-8 text-center text-muted text-sm">Loading…</p>
        ) : state.rules.length === 0 ? (
          <p className="p-8 text-center text-muted text-sm">No rules configured.</p>
        ) : (
          <table className="w-full text-left">
            <thead>
              <tr className="text-xs text-muted uppercase tracking-widest">
                {['Name','Category','Action','Domains','Enabled',''].map((h) => (
                  <th key={h} className="px-4 py-3 font-medium">{h}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {state.rules.map((r) => (
                <RuleRow key={r.id} rule={r} onToggle={handleToggle} onDelete={handleDelete} />
              ))}
            </tbody>
          </table>
        )}
      </div>

      <CreateForm
        onCreated={(r) => { dispatch({ type: 'ADD', payload: r }); showAlert(`Rule "${r.name}" created.`, true) }}
        onError={(m) => showAlert(m)}
      />
    </section>
  )
}
