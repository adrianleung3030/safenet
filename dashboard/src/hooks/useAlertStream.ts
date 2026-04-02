/**
 * React hook: subscribes to the live alert SSE stream.
 *
 * Maintains a rolling buffer of the most recent N alerts so the feed
 * never grows unboundedly. The connected state drives the live indicator.
 */

import { useEffect, useRef, useState } from 'react'
import { subscribeAlerts } from '../api/client'
import type { Alert } from '../types'

const DEFAULT_MAX = 200

export function useAlertStream(maxAlerts: number = DEFAULT_MAX) {
  const [alerts,    setAlerts]    = useState<Alert[]>([])
  const [connected, setConnected] = useState(false)
  const cleanupRef = useRef<(() => void) | null>(null)

  useEffect(() => {
    setConnected(true)
    cleanupRef.current = subscribeAlerts(
      (alert) => setAlerts((prev) => [alert, ...prev].slice(0, maxAlerts)),
      ()      => setConnected(false),
    )
    return () => {
      cleanupRef.current?.()
      setConnected(false)
    }
  }, [maxAlerts])

  return { alerts, connected }
}
