import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Api, BridgeSnapshot, Step } from './types'

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    throw new Error(typeof e === 'string' ? e : e instanceof Error ? e.message : 'Something went wrong.')
  }
}

export const tauriApi: Api = {
  mode: 'desktop',
  keyStatus: () => call('key_status'),
  keyStorage: () => call('key_storage'),
  saveKey: (key) => call('save_key', { key }),
  resetKey: () => call('reset_key'),
  listModels: () => call('list_models'),
  getSettings: () => call('get_settings'),
  dataDir: () => call('data_dir'),
  listChats: () => call('list_chats'),
  createChat: (model, effort, studio) => call('create_chat', { model, effort, studio: studio ?? false }),
  getChat: (chatId) => call('get_chat', { chatId }),
  deleteChat: (chatId) => call('delete_chat', { chatId }),
  setChatOptions: (chatId, model, effort) => call('set_chat_options', { chatId, model, effort }),
  addFile: (chatId, f) => call('add_file', { chatId, name: f.name, mime: f.mime, dataB64: f.dataB64 }),
  removeFile: (chatId, fileId) => call('remove_file', { chatId, fileId }),
  searchChats: (query) => call('search_chats', { query }),
  listMemory: () => call('list_memory'),
  addMemory: (text) => call('add_memory', { text }),
  deleteMemory: (id) => call('delete_memory', { id }),
  stopGeneration: (chatId) => call('stop_generation', { chatId }),
  bridgeSnapshot: () => call('bridge_snapshot'),
  onBridge: (cb) => listen<BridgeSnapshot>('bridge-changed', (e) => cb(e.payload)),
  bridgeResolvePairing: (id, approve) => call('bridge_resolve_pairing', { id, approve }),
  bridgeDisconnect: () => call('bridge_disconnect'),
  bridgeResolvePermission: (id, allow) => call('bridge_resolve_permission', { id, allow }),
  async sendMessage(chatId, text, onDelta, onStep) {
    const stops = [
      await listen<{ chatId: string; delta: string }>('chat-delta', (e) => {
        if (e.payload.chatId === chatId) onDelta(e.payload.delta)
      }),
      await listen<{ chatId: string; index: number; step: Step }>('chat-step', (e) => {
        if (e.payload.chatId === chatId) onStep?.(e.payload.index, e.payload.step)
      }),
    ]
    try {
      return await call('send_message', { chatId, text })
    } finally {
      stops.forEach((stop) => stop())
    }
  },
}
