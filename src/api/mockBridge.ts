import type { BridgeAgent, BridgeSnapshot, StudioInfo } from './types'

const studio: StudioInfo = { placeName: 'Coin Rush', placeId: 9100123456, studioVersion: '0.660.0' }

/** In-memory stand-in for the Studio connection, used by the browser preview and by tests. */
export function createMockBridge() {
  const subs = new Set<(s: BridgeSnapshot) => void>()
  let rev = 1
  let state: Omit<BridgeSnapshot, 'rev' | 'nowMs'> = {
    port: 38917,
    appKind: 'desktop',
    appVersion: '0.1.0',
    pairing: null,
    session: null,
    permission: null,
    agent: { name: 'Brik', model: null, state: 'idle', currentFile: null, filesEdited: 0, recentFiles: [] },
  }
  const waiting = new Map<string, (allow: boolean) => void>()
  const snap = (): BridgeSnapshot => ({ ...structuredClone(state), rev, nowMs: Date.now() })
  const emit = () => { rev += 1; const s = snap(); subs.forEach((f) => f(s)) }

  return {
    snapshot: snap,
    subscribe(cb: (s: BridgeSnapshot) => void) { subs.add(cb); return () => { subs.delete(cb) } },
    resolvePairing(id: string, approve: boolean) {
      if (state.pairing?.id !== id) throw new Error('This pairing request has expired. Click Connect in Studio to start again.')
      const now = Date.now()
      if (approve) state.session = { id: 'c0nn-3ct1-0n1d', connectedMs: now, lastSeenMs: now, online: true, studio, pluginVersion: '0.1.0' }
      state.pairing = null
      emit()
    },
    disconnect() { state.session = null; state.permission = null; state.agent = { ...state.agent, state: 'idle', currentFile: null }; emit() },
    resolvePermission(id: string, allow: boolean) {
      if (state.permission?.id !== id) return false
      state.permission = null
      waiting.get(id)?.(allow)
      waiting.delete(id)
      emit()
      return true
    },
    // Controls for tests and the preview. The real versions are driven by the Studio plugin.
    startPairing(code = '4821') {
      const now = Date.now()
      state.pairing = { id: 'pair-1', code, studio, pluginVersion: '0.1.0', createdMs: now, expiresMs: now + 120_000 }
      emit()
    },
    connect() { this.startPairing(); this.resolvePairing('pair-1', true) },
    askPermission(file = 'ServerScriptService/CoinService', summary = 'Replace bindCoin so each coin is counted once.', detail?: string) {
      state.permission = { id: 'perm-1', kind: 'edit', file, summary, ...(detail ? { detail } : {}), requestedMs: Date.now() }
      emit()
    },
    /** Opens a permission request and resolves with the answer, like the real app does for the agent. */
    requestPermission(file: string, summary: string, detail?: string): Promise<boolean> {
      return new Promise((resolve) => {
        waiting.set('perm-1', resolve)
        this.askPermission(file, summary, detail)
      })
    },
    setAgent(patch: Partial<BridgeAgent>) { state.agent = { ...state.agent, ...patch }; emit() },
  }
}

export type MockBridge = ReturnType<typeof createMockBridge>
