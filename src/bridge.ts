import { useEffect, useState } from 'react'
import type { Api, BridgeSnapshot } from './api/types'

/** Follows the Studio connection. Returns null until the first snapshot arrives. */
export function useBridge(api: Api, enabled: boolean): BridgeSnapshot | null {
  const [snap, setSnap] = useState<BridgeSnapshot | null>(null)
  useEffect(() => {
    if (!enabled) return
    let live = true
    let stop: (() => void) | undefined
    api.onBridge((s) => live && setSnap((old) => (old && old.rev > s.rev ? old : s))).then((u) => (live ? (stop = u) : u()))
    api.bridgeSnapshot().then((s) => live && setSnap((old) => (old && old.rev >= s.rev ? old : s))).catch(() => {})
    return () => { live = false; stop?.() }
  }, [api, enabled])
  return snap
}

/** Milliseconds since `sinceMs` on the app's clock, ticking every second between snapshots. */
export function useClock(snap: BridgeSnapshot | null): number {
  const [, tick] = useState(0)
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000)
    return () => clearInterval(t)
  }, [])
  const [anchor, setAnchor] = useState({ rev: -1, at: Date.now() })
  if (snap && anchor.rev !== snap.rev) setAnchor({ rev: snap.rev, at: Date.now() })
  return snap ? snap.nowMs + (Date.now() - anchor.at) : 0
}

export function duration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60
  if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`
  if (m > 0) return `${m}m ${String(r).padStart(2, '0')}s`
  return `${r}s`
}
