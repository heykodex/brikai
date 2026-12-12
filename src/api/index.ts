import { createMockApi } from './mock'
import { tauriApi } from './tauri'
import type { Api } from './types'

/** Inside the desktop app Tauri injects a global; in a plain browser we fall back to the in-memory preview. */
export function defaultApi(): Api {
  const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
  if (inTauri) return tauriApi
  const demo = window.location.hash.includes('demo')
  return createMockApi({ signedIn: demo, demo })
}

export type { Api } from './types'
