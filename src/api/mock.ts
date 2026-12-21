import { createMockBridge, type MockBridge } from './mockBridge'
import type { Api, ChatView, Effort, MemoryItem, ModelInfo, Step } from './types'

const models: ModelInfo[] = [
  { id: 'gemini-2.5-pro', name: 'Gemini 2.5 Pro' },
  { id: 'gemini-2.5-flash', name: 'Gemini 2.5 Flash' },
  { id: 'gemini-2.5-flash-lite', name: 'Gemini 2.5 Flash-Lite' },
]

let n = 0
const uid = () => `id-${++n}-${Math.random().toString(36).slice(2, 8)}`
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

export interface MockOptions {
  /** Start with a key already saved. */
  signedIn?: boolean
  /** Start with the sample "Coin Rush" conversation. */
  demo?: boolean
  /** Start with Roblox Studio already connected. */
  studio?: boolean
  /** Delay between streamed pieces. Tests use 0. */
  tick?: number
}

/**
 * Stand-in backend for the browser preview and for tests. It behaves like the desktop app
 * (validates a key, stores chats, memory and files) but keeps everything in memory and never talks to Google.
 */
export type MockApi = Api & { bridge: MockBridge }

export function createMockApi({ signedIn = false, demo = false, studio = false, tick = 25 }: MockOptions = {}): MockApi {
  const bridge = createMockBridge()
  if (studio) bridge.connect()
  let key: string | null = signedIn ? 'AIzaPreviewKey' : null
  let settings: { model: string | null; effort: Effort } = { model: null, effort: 'medium' }
  const chats = new Map<string, ChatView>()
  const aborted = new Set<string>()
  let memory: MemoryItem[] = []

  const touch = (c: ChatView) => { c.updated = Date.now() + chats.size; return structuredClone(c) }
  const need = (id: string) => { const c = chats.get(id); if (!c) throw new Error('Not found.'); return c }

  if (demo) {
    const t = Date.now()
    const c: ChatView = {
      id: 'demo', title: 'Fix coin counting', created: t, updated: t, model: 'gemini-2.5-flash', effort: 'medium', studio: false,
      files: [{ id: 'f1', name: 'CoinService.server.luau', mime: 'text/plain', size: 612 }, { id: 'f2', name: 'Leaderstats.server.luau', mime: 'text/plain', size: 418 }],
      messages: [
        { id: 'm1', role: 'user', ts: t, error: false, text: 'Coins are counting two or three times per pickup. Fix it.' },
        { id: 'm2', role: 'model', ts: t, error: false, text: "A character is made of several parts, so `Touched` fires more than once before the coin is destroyed. Mark each coin as collected on the first touch:\n\n```luau\nlocal function bindCoin(coin: BasePart)\n  local collected = false\n\n  coin.Touched:Connect(function(hit)\n    local player = Players:GetPlayerFromCharacter(hit.Parent)\n    if not player or collected then return end\n    collected = true\n\n    player.leaderstats.Coins.Value += 1\n    coin:Destroy()\n  end)\nend\n```\n\nPaste this over `bindCoin` in **CoinService**." },
      ],
    }
    chats.set(c.id, c)
    const older = ['Sprint and stamina system', 'DataStore for player inventory', 'Tween a door open']
    older.forEach((title, i) => chats.set(`old${i}`, { ...c, id: `old${i}`, title, updated: t - (i + 1) * 3600_000, messages: [], files: [] }))
    memory = [
      { id: 'k1', text: 'I write strict-typed Luau.', created: t },
      { id: 'k2', text: 'My game, Coin Rush, is an obby with a coin leaderboard.', created: t },
    ]
  }

  /** Plays out what the desktop app does in a Brik Studio chat: look around, read a script, ask before changing it. */
  async function studioReply(c: ChatView, onDelta: (d: string) => void, onStep?: (i: number, s: Step) => void): Promise<ChatView> {
    const steps: Step[] = []
    const begin = async (tool: string, target: string) => {
      steps.push({ tool, target, status: 'running' })
      onStep?.(steps.length - 1, { ...steps[steps.length - 1] })
      await wait(tick)
      return steps.length - 1
    }
    const end = (i: number, status: Step['status'], detail?: string) => {
      steps[i] = { ...steps[i], status, ...(detail ? { detail } : {}) }
      onStep?.(i, { ...steps[i] })
    }
    let reply: string
    if (!bridge.snapshot().session) {
      const i = await begin('list_tree', 'project')
      end(i, 'failed', 'No Roblox Studio window is connected.')
      reply = "I can't reach Roblox Studio right now. Connect it from the sidebar, then ask again."
    } else {
      const found = await begin('search_scripts', '"coins"')
      end(found, 'done')
      const file = 'ServerScriptService/CoinService'
      const read = await begin('read_script', file)
      end(read, 'done')
      const edit = await begin('update_script', file)
      const summary = 'Count each coin once (+3 -1 lines)'
      const diff = ['  local function bindCoin(coin: BasePart)', '-   coin.Touched:Connect(function(hit)', '+   local collected = false', '+   coin.Touched:Connect(function(hit)', '+     if collected then return end', '  end)'].join('\n')
      const allowed = await bridge.requestPermission(file, summary, diff)
      if (allowed) {
        end(edit, 'done', summary)
        reply = "Fixed. Each coin is now marked as collected on the first touch, so it can't count twice. Press Ctrl+Z in Studio to undo it."
      } else {
        end(edit, 'denied', 'You declined this change in Roblox Studio.')
        reply = "Okay, I haven't changed anything. Tell me what you'd like different."
      }
    }
    for (const piece of reply.match(/.{1,12}/gs) ?? []) { await wait(tick); onDelta(piece) }
    c.messages.push({ id: uid(), role: 'model', text: reply, ts: Date.now(), error: false, steps })
    return touch(c)
  }

  return {
    bridge,
    mode: 'preview',
    async keyStatus() { return key !== null },
    async keyStorage() {
      return key === null
        ? { kind: 'none', place: 'Not saved', note: null }
        : { kind: 'keychain', place: 'your system keychain (preview)', note: null }
    },
    async saveKey(k) {
      await wait(tick)
      if (k.trim().length < 8) throw new Error('Google rejected this API key. API key not valid. Please pass a valid API key.')
      key = k.trim()
      return models
    },
    async resetKey() { key = null },
    async listModels() { if (!key) throw new Error('No API key is saved on this computer.'); return models },
    async getSettings() { return settings },
    async dataDir() { return '~/.local/share/io.github.heykodex.brikai' },
    async listChats() { return [...chats.values()].sort((a, b) => b.updated - a.updated).map(({ id, title, updated, studio }) => ({ id, title, updated, studio })) },
    async createChat(model, effort, studio = false) {
      const t = Date.now()
      const c: ChatView = { id: uid(), title: 'New chat', created: t, updated: t, model, effort, messages: [], files: [], studio }
      chats.set(c.id, c)
      return structuredClone(c)
    },
    async getChat(id) { return structuredClone(need(id)) },
    async deleteChat(id) { chats.delete(id) },
    async setChatOptions(id, model, effort) { const c = need(id); c.model = model; c.effort = effort; settings = { model, effort }; return structuredClone(c) },
    async addFile(id, f) {
      const c = need(id)
      if (/\.(exe|dll|zip)$/i.test(f.name)) throw new Error(`${f.name} can't be added. Brik AI accepts text and code files, images and PDFs.`)
      c.files.push({ id: uid(), name: f.name, mime: f.mime || 'text/plain', size: Math.floor(f.dataB64.length * 0.75) })
      return touch(c)
    },
    async removeFile(id, fileId) { const c = need(id); c.files = c.files.filter((f) => f.id !== fileId); return touch(c) },
    async searchChats(q) {
      const s = q.trim().toLowerCase()
      if (!s) return []
      return [...chats.values()].flatMap((c) => {
        const m = c.messages.find((x) => !x.error && x.text.toLowerCase().includes(s))
        return m || c.title.toLowerCase().includes(s) ? [{ chatId: c.id, title: c.title, snippet: m?.text.slice(0, 100) ?? '', updated: c.updated }] : []
      })
    },
    async listMemory() { return memory },
    async addMemory(text) {
      const t = text.trim()
      if (!t) throw new Error('Write something to remember.')
      if (!memory.some((m) => m.text === t)) memory = [...memory, { id: uid(), text: t, created: Date.now() }]
      return memory
    },
    async deleteMemory(id) { memory = memory.filter((m) => m.id !== id); return memory },
    async stopGeneration(id) { aborted.add(id) },
    async bridgeSnapshot() { return bridge.snapshot() },
    async onBridge(cb) { return bridge.subscribe(cb) },
    async bridgeResolvePairing(id, approve) { bridge.resolvePairing(id, approve) },
    async bridgeDisconnect() { bridge.disconnect() },
    async bridgeResolvePermission(id, allow) { return bridge.resolvePermission(id, allow) },
    async sendMessage(id, text, onDelta, onStep) {
      const c = need(id)
      if (!key) throw new Error('No API key is saved on this computer.')
      if (c.title === 'New chat') c.title = text.split('\n')[0].slice(0, 48)
      c.messages.push({ id: uid(), role: 'user', text, ts: Date.now(), error: false })
      aborted.delete(id)
      if (c.studio) return studioReply(c, onDelta, onStep)
      const reply = `This is the preview build, so there is no real model behind it. In the desktop app, **${c.model}** would answer here.\n\nYou asked: ${text}`
      let out = ''
      for (const piece of reply.match(/.{1,12}/gs) ?? []) {
        if (aborted.has(id)) break
        await wait(tick)
        out += piece
        onDelta(piece)
      }
      if (out) c.messages.push({ id: uid(), role: 'model', text: out, ts: Date.now(), error: false })
      return touch(c)
    },
  }
}
