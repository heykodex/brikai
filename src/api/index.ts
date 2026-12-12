import { createMockApi } from './mock'
import { tauriApi } from './tauri'
import type { Api } from './types'

/** Inside the desktop app Tauri injects a global; in a plain browser we fall back to the in-memory preview. */
export function defaultApi(): Api {
  const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
  if (inTauri) return tauriApi
  const demo = window.location.hash.includes('demo')
  const h = window.location.hash
  const api = createMockApi({ signedIn: demo, demo, studio: h.includes('connected') || h.includes('permission') })
  // Preview-only shortcuts for design work: #pairing and #permission open those prompts.
  if (h.includes('pairing')) setTimeout(() => api.bridge.startPairing(), 300)
  if (h.includes('permission')) setTimeout(() => api.bridge.askPermission(), 300)
  return api
}

export type { Api } from './types'
