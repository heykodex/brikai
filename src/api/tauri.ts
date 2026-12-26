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
  providers: () => call('providers'),
  saveKey: (provider, key) => call('save_key', { provider, key }),
  resetKey: (provider) => call('reset_key', { provider }),
  listModels: (provider) => call('list_models', { provider }),
  getSettings: () => call('get_settings'),
  dataDir: () => call('data_dir'),
  listChats: () => call('list_chats'),
  createChat: (provider, model, effort, studio, botId) => call('create_chat', { provider, model, effort, studio: studio ?? false, botId: botId ?? null }),
  getChat: (chatId) => call('get_chat', { chatId }),
  deleteChat: (chatId) => call('delete_chat', { chatId }),
  setChatOptions: (chatId, provider, model, effort) => call('set_chat_options', { chatId, provider, model, effort }),
  addFile: (chatId, f) => call('add_file', { chatId, name: f.name, mime: f.mime, dataB64: f.dataB64 }),
  removeFile: (chatId, fileId) => call('remove_file', { chatId, fileId }),
  searchChats: (query) => call('search_chats', { query }),
  listMemory: (botId) => call('list_memory', { botId: botId ?? null }),
  addMemory: (text, botId) => call('add_memory', { text, botId: botId ?? null }),
  deleteMemory: (id, botId) => call('delete_memory', { id, botId: botId ?? null }),
  listBots: () => call('list_bots'),
  createBot: (b) => call('create_bot', { name: b.name, speciality: b.speciality, image: b.image ?? null }),
  updateBot: (id, b) => call('update_bot', { id, name: b.name, speciality: b.speciality, image: b.image ?? null }),
  deleteBot: (id) => call('delete_bot', { id }),
  usageReport: (days) => call('usage_report', { days, tzOffsetMin: -new Date().getTimezoneOffset() }),
  clearUsage: () => call('clear_usage'),
  contextReport: (chatId) => call('context_report', { chatId }),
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
