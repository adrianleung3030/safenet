/**
 * Typed API client for the SafeNet classifier service.
 *
 * All requests are proxied through Vite's dev server (/api → :8001),
 * so no CORS configuration is needed during development.
 */

import type {
  ActivitySummary,
  Alert,
  FilterRule,
  FilterRuleCreate,
  FilterRuleUpdate,
} from '../types'

const BASE = '/api'

/** Generic JSON fetch with error propagation. */
async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const resp = await fetch(`${BASE}${path}`, {
    headers: { 'Content-Type': 'application/json', ...init?.headers },
    ...init,
  })
  if (!resp.ok) {
    const msg = await resp.text().catch(() => resp.statusText)
    throw new Error(`API ${resp.status}: ${msg}`)
  }
  if (resp.status === 204) return undefined as unknown as T
  return resp.json() as Promise<T>
}

// ── Policies ──────────────────────────────────────────────────────────────────

/** List all filter rules, optionally filtered by category. */
export function getPolicies(category?: string): Promise<FilterRule[]> {
  const qs = category ? `?category=${encodeURIComponent(category)}` : ''
  return request<FilterRule[]>(`/v1/policies${qs}`)
}

/** Create a new filter rule. */
export function createPolicy(body: FilterRuleCreate): Promise<FilterRule> {
  return request<FilterRule>('/v1/policies', { method: 'POST', body: JSON.stringify(body) })
}

/** Update a filter rule. */
export function updatePolicy(id: number, body: FilterRuleUpdate): Promise<FilterRule> {
  return request<FilterRule>(`/v1/policies/${id}`, { method: 'PATCH', body: JSON.stringify(body) })
}

/** Delete a filter rule. */
export function deletePolicy(id: number): Promise<void> {
  return request<void>(`/v1/policies/${id}`, { method: 'DELETE' })
}

// ── Alerts ────────────────────────────────────────────────────────────────────

/** List alerts (newest first). */
export function getAlerts(params?: {
  student_id?: string
  severity?:   string
  reviewed?:   boolean
  limit?:      number
}): Promise<Alert[]> {
  const qs = new URLSearchParams()
  if (params?.student_id) qs.set('student_id', params.student_id)
  if (params?.severity)   qs.set('severity',   params.severity)
  if (params?.reviewed != null) qs.set('reviewed', String(params.reviewed))
  if (params?.limit)      qs.set('limit',      String(params.limit))
  const q = qs.toString()
  return request<Alert[]>(`/v1/alerts${q ? `?${q}` : ''}`)
}

/** Mark an alert reviewed. */
export function reviewAlert(id: string, reviewedBy?: string): Promise<Alert> {
  return request<Alert>(`/v1/alerts/${id}`, {
    method: 'PATCH',
    body:   JSON.stringify({ reviewed: true, reviewed_by: reviewedBy }),
  })
}

/** Dismiss an alert. */
export function dismissAlert(id: string): Promise<void> {
  return request<void>(`/v1/alerts/${id}`, { method: 'DELETE' })
}

// ── Stats ─────────────────────────────────────────────────────────────────────

/** Fetch aggregate activity stats. */
export function getActivitySummary(studentId?: string): Promise<ActivitySummary> {
  const qs = studentId ? `?student_id=${encodeURIComponent(studentId)}` : ''
  return request<ActivitySummary>(`/v1/events/summary${qs}`)
}

// ── SSE stream ────────────────────────────────────────────────────────────────

/**
 * Subscribe to the live alert SSE stream.
 *
 * @param onAlert  Called with each new alert payload.
 * @param onError  Called on connection error.
 * @returns        Cleanup function; call to close the connection.
 */
export function subscribeAlerts(
  onAlert:  (alert: Alert) => void,
  onError?: (e: Event) => void,
): () => void {
  const es = new EventSource(`${BASE}/v1/events/stream`)
  es.onmessage = (e) => {
    try { onAlert(JSON.parse(e.data) as Alert) } catch { /* malformed */ }
  }
  if (onError) es.onerror = onError
  return () => es.close()
}
