import { createMockBridge, type MockBridge } from './mockBridge'
import type { Api, Bot, ChatView, ContextPart, DayUsage, Effort, MemoryItem, ModelInfo, ProviderId, ProviderStatus, Step, Usage, UsageGroup, UsageTotals } from './types'

const models: ModelInfo[] = [
  { id: 'gemini-2.5-pro', name: 'Gemini 2.5 Pro', inputLimit: 1_048_576 },
  { id: 'gemini-2.5-flash', name: 'Gemini 2.5 Flash', inputLimit: 1_048_576 },
  { id: 'gemini-2.5-flash-lite', name: 'Gemini 2.5 Flash-Lite', inputLimit: 1_048_576 },
]

const modelsFor: Record<ProviderId, ModelInfo[]> = {
  gemini: models,
  anthropic: [
    { id: 'claude-sonnet-4-5', name: 'Claude Sonnet 4.5', inputLimit: 200_000 },
    { id: 'claude-haiku-4-5', name: 'Claude Haiku 4.5', inputLimit: 200_000 },
  ],
  openai: [{ id: 'gpt-4o', name: 'gpt-4o' }, { id: 'gpt-4o-mini', name: 'gpt-4o-mini' }, { id: 'o3-mini', name: 'o3-mini' }],
  deepseek: [{ id: 'deepseek-chat', name: 'deepseek-chat' }, { id: 'deepseek-reasoner', name: 'deepseek-reasoner' }],
  grok: [{ id: 'grok-4', name: 'grok-4' }, { id: 'grok-3-mini', name: 'grok-3-mini' }],
  groq: [{ id: 'llama-3.3-70b-versatile', name: 'llama-3.3-70b-versatile', inputLimit: 131_072 }, { id: 'openai/gpt-oss-120b', name: 'openai/gpt-oss-120b', inputLimit: 131_072 }],
}

const providerList: Omit<ProviderStatus, 'hasKey' | 'storage'>[] = [
  { id: 'gemini', name: 'Google Gemini', company: 'Google', keyUrl: 'https://aistudio.google.com/apikey', keyHint: 'AIza…', images: true, pdf: true, effort: true },
  { id: 'anthropic', name: 'Anthropic Claude', company: 'Anthropic', keyUrl: 'https://console.anthropic.com/settings/keys', keyHint: 'sk-ant-…', images: true, pdf: true, effort: false },
  { id: 'openai', name: 'OpenAI', company: 'OpenAI', keyUrl: 'https://platform.openai.com/api-keys', keyHint: 'sk-…', images: true, pdf: true, effort: true },
  { id: 'deepseek', name: 'DeepSeek', company: 'DeepSeek', keyUrl: 'https://platform.deepseek.com/api_keys', keyHint: 'sk-…', images: false, pdf: false, effort: false },
  { id: 'grok', name: 'xAI Grok', company: 'xAI', keyUrl: 'https://console.x.ai', keyHint: 'xai-…', images: true, pdf: false, effort: true },
  { id: 'groq', name: 'Groq', company: 'Groq', keyUrl: 'https://console.groq.com/keys', keyHint: 'gsk_…', images: true, pdf: false, effort: true },
]

const KODEX = 'kodex'
const tokensOf = (text: string) => Math.ceil([...text].length / 4)
const emptyTotals = (): UsageTotals => ({ requests: 0, prompt: 0, output: 0, thoughts: 0, total: 0 })
const dateKey = (t: number) => { const d = new Date(t); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }

let n = 0
const uid = () => `id-${++n}-${Math.random().toString(36).slice(2, 8)}`
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

export interface MockOptions {
  /** Start with a key already saved: true for Gemini, or a list of providers. */
  signedIn?: boolean | ProviderId[]
  /** Start with the sample "Coin Rush" conversation. */
  demo?: boolean
  /** Start with Roblox Studio already connected. */
  studio?: boolean
  /** Delay between streamed pieces. Tests use 0. */
  tick?: number
}

/**
 * Stand-in backend for the browser preview and for tests. It behaves like the desktop app
 * (validates a key, stores chats, memory and files) but keeps everything in memory and never talks to an AI company.
 */
export type MockApi = Api & { bridge: MockBridge }

export function createMockApi({ signedIn = false, demo = false, studio = false, tick = 25 }: MockOptions = {}): MockApi {
  const bridge = createMockBridge()
  if (studio) bridge.connect()
  const keys = new Map<ProviderId, string>((signedIn === true ? ['gemini' as ProviderId] : signedIn || []).map((p) => [p, 'PreviewKey123']))
  let settings: { provider: ProviderId; model: string | null; effort: Effort } = { provider: 'gemini', model: null, effort: 'medium' }
  const chats = new Map<string, ChatView>()
  const aborted = new Set<string>()
  const memories = new Map<string, MemoryItem[]>([[KODEX, []]])
  const bots: Bot[] = [{ id: KODEX, name: 'Kodex', speciality: '', created: 0, builtin: true }]
  const ledger: { ts: number; botId: string; model: string; usage: Usage }[] = []
  const memoryOf = (botId = KODEX) => { const m = memories.get(botId); if (!m) throw new Error("That bot doesn't exist any more."); return m }
  const record = (botId: string, model: string, usage: Usage) => { ledger.push({ ts: Date.now(), botId, model, usage }) }

  const touch = (c: ChatView) => { c.updated = Date.now() + chats.size; return structuredClone(c) }
  const need = (id: string) => { const c = chats.get(id); if (!c) throw new Error('Not found.'); return c }

  if (demo) {
    const t = Date.now()
    const c: ChatView = {
      id: 'demo', title: 'Fix coin counting', created: t, updated: t, provider: 'gemini', model: 'gemini-2.5-flash', effort: 'medium', studio: false, botId: KODEX, lastUsage: { prompt: 3180, output: 212, thoughts: 640 },
      files: [{ id: 'f1', name: 'CoinService.server.luau', mime: 'text/plain', size: 612 }, { id: 'f2', name: 'Leaderstats.server.luau', mime: 'text/plain', size: 418 }],
      messages: [
        { id: 'm1', role: 'user', ts: t, error: false, text: 'Coins are counting two or three times per pickup. Fix it.' },
        { id: 'm2', role: 'model', ts: t, error: false, text: "A character is made of several parts, so `Touched` fires more than once before the coin is destroyed. Mark each coin as collected on the first touch:\n\n```luau\nlocal function bindCoin(coin: BasePart)\n  local collected = false\n\n  coin.Touched:Connect(function(hit)\n    local player = Players:GetPlayerFromCharacter(hit.Parent)\n    if not player or collected then return end\n    collected = true\n\n    player.leaderstats.Coins.Value += 1\n    coin:Destroy()\n  end)\nend\n```\n\nPaste this over `bindCoin` in **CoinService**." },
      ],
    }
    chats.set(c.id, c)
    const older = ['Sprint and stamina system', 'DataStore for player inventory', 'Tween a door open']
    older.forEach((title, i) => chats.set(`old${i}`, { ...c, id: `old${i}`, title, updated: t - (i + 1) * 3600_000, messages: [], files: [], lastUsage: null }))
    memories.set(KODEX, [
      { id: 'k1', text: 'I write strict-typed Luau.', created: t },
      { id: 'k2', text: 'My game, Coin Rush, is an obby with a coin leaderboard.', created: t },
    ])
    // A second bot and two weeks of usage, so the Bots and Token Usage screens have something real to show.
    bots.push({ id: 'pixel', name: 'Pixel', speciality: 'Roblox GUI: ScreenGuis, UIListLayout, tweens and responsive scaling.', created: t - 5 * 86_400_000, builtin: false })
    memories.set('pixel', [{ id: 'p1', text: 'Coin Rush uses a dark HUD with white text.', created: t }])
    const seed = [[820, 40, 90], [0, 0, 0], [1900, 120, 300], [2600, 210, 420], [0, 0, 0], [1200, 80, 150], [3400, 260, 700], [2100, 150, 260], [0, 0, 0], [4800, 330, 910], [2900, 190, 380], [1500, 110, 200], [3900, 280, 640], [3180, 212, 640]]
    seed.forEach(([prompt, output, thoughts], i) => {
      if (!prompt) return
      const ts = t - (13 - i) * 86_400_000 - 3_600_000
      ledger.push({ ts, botId: i % 3 === 2 ? 'pixel' : KODEX, model: i % 4 === 1 ? 'gemini-2.5-pro' : 'gemini-2.5-flash', usage: { prompt: prompt as number, output: output as number, thoughts: thoughts as number } })
    })
    c.botId = KODEX
    older.forEach((_, i) => { const o = chats.get(`old${i}`); if (o) o.botId = i === 2 ? 'pixel' : KODEX })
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
    async keyStatus() { return keys.size > 0 },
    async providers() {
      return providerList.map((p) => ({
        ...p,
        hasKey: keys.has(p.id),
        storage: keys.has(p.id) ? { kind: 'keychain' as const, place: 'your system keychain (preview)', note: null } : { kind: 'none' as const, place: 'Not saved', note: null },
      }))
    },
    async saveKey(provider, k) {
      await wait(tick)
      const who = providerList.find((p) => p.id === provider)!.company
      if (k.trim().length < 8) throw new Error(`${who} rejected this API key. API key not valid. Please pass a valid API key.`)
      keys.set(provider, k.trim())
      return modelsFor[provider]
    },
    async resetKey(provider) { keys.delete(provider) },
    async listModels(provider) { if (!keys.has(provider)) throw new Error('No API key is saved on this computer.'); return modelsFor[provider] },
    async getSettings() { return settings },
    async dataDir() { return '~/.local/share/io.github.heykodex.brikai' },
    async listChats() { return [...chats.values()].sort((a, b) => b.updated - a.updated).map(({ id, title, updated, studio, botId }) => ({ id, title, updated, studio, botId })) },
    async createChat(provider, model, effort, studio = false, botId = KODEX) {
      if (!bots.some((b) => b.id === botId)) throw new Error("That bot doesn't exist any more.")
      const t = Date.now()
      const c: ChatView = { id: uid(), title: 'New chat', created: t, updated: t, provider, model, effort, messages: [], files: [], studio, botId, lastUsage: null }
      chats.set(c.id, c)
      settings = { provider, model, effort }
      return structuredClone(c)
    },
    async getChat(id) { return structuredClone(need(id)) },
    async deleteChat(id) { chats.delete(id) },
    async setChatOptions(id, provider, model, effort) { const c = need(id); c.provider = provider; c.model = model; c.effort = effort; settings = { provider, model, effort }; return structuredClone(c) },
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
    async listMemory(botId) { return [...memoryOf(botId)] },
    async addMemory(text, botId) {
      const t = text.trim()
      if (!t) throw new Error('Write something to remember.')
      const items = memoryOf(botId)
      if (!items.some((m) => m.text === t)) memories.set(botId ?? KODEX, [...items, { id: uid(), text: t, created: Date.now() }])
      return [...memoryOf(botId)]
    },
    async deleteMemory(id, botId) { memories.set(botId ?? KODEX, memoryOf(botId).filter((m) => m.id !== id)); return [...memoryOf(botId)] },
    async listBots() { return structuredClone(bots) },
    async createBot({ name, speciality, image }) {
      const n = name.trim().replace(/\s+/g, ' ')
      if (!n) throw new Error('Give the bot a name.')
      if (n.length > 30) throw new Error("A bot's name can be up to 30 characters.")
      if (bots.some((b) => b.name.toLowerCase() === n.toLowerCase())) throw new Error('You already have a bot with that name.')
      if (bots.length >= 20) throw new Error('You can have up to 20 bots. Delete one first.')
      const bot: Bot = { id: uid(), name: n, speciality: speciality.trim(), created: Date.now(), builtin: false, ...(image ? { image } : {}) }
      bots.push(bot)
      memories.set(bot.id, [])
      return structuredClone(bot)
    },
    async updateBot(id, { name, speciality, image }) {
      const bot = bots.find((b) => b.id === id)
      if (!bot) throw new Error('Not found.')
      if (bot.builtin) { if (image) bot.image = image; else delete bot.image; return structuredClone(bot) }
      const n = name.trim().replace(/\s+/g, ' ')
      if (!n) throw new Error('Give the bot a name.')
      if (bots.some((b) => b.id !== id && b.name.toLowerCase() === n.toLowerCase())) throw new Error('You already have a bot with that name.')
      bot.name = n
      bot.speciality = speciality.trim()
      if (image) bot.image = image; else delete bot.image
      return structuredClone(bot)
    },
    async deleteBot(id) {
      if (id === KODEX) throw new Error("Kodex is the bot everyone has, so it can't be deleted.")
      const at = bots.findIndex((b) => b.id === id)
      if (at < 0) throw new Error('Not found.')
      bots.splice(at, 1)
      memories.delete(id)
      chats.forEach((c) => { if (c.botId === id) c.botId = KODEX })
    },
    async usageReport(days) {
      const n = Math.min(Math.max(days, 1), 90)
      const today = new Date(); today.setHours(12, 0, 0, 0)
      const keys = Array.from({ length: n }, (_, i) => dateKey(today.getTime() - (n - 1 - i) * 86_400_000))
      const perDay = new Map<string, UsageTotals>(keys.map((k) => [k, emptyTotals()]))
      const total = emptyTotals()
      const models = new Map<string, UsageTotals>()
      const botTotals = new Map<string, UsageTotals>()
      let first: number | null = null
      const add = (t: UsageTotals, u: Usage) => { t.requests += 1; t.prompt += u.prompt; t.output += u.output; t.thoughts += u.thoughts; t.total += u.prompt + u.output + u.thoughts }
      for (const r of ledger) {
        const t = perDay.get(dateKey(r.ts))
        if (!t) continue
        add(t, r.usage); add(total, r.usage)
        add(models.get(r.model) ?? models.set(r.model, emptyTotals()).get(r.model)!, r.usage)
        add(botTotals.get(r.botId) ?? botTotals.set(r.botId, emptyTotals()).get(r.botId)!, r.usage)
        first = first === null ? r.ts : Math.min(first, r.ts)
      }
      const groups = (m: Map<string, UsageTotals>, label: (k: string) => string): UsageGroup[] =>
        [...m].map(([key, t]) => ({ key, label: label(key), ...t })).sort((a, b) => b.total - a.total)
      return {
        days: keys.map((date): DayUsage => ({ date, ...perDay.get(date)! })),
        total,
        byModel: groups(models, (k) => k),
        byBot: groups(botTotals, (k) => bots.find((b) => b.id === k)?.name ?? 'A deleted bot'),
        firstTs: first,
      }
    },
    async clearUsage() { ledger.length = 0 },
    async contextReport(chatId) {
      const c = need(chatId)
      const bot = bots.find((b) => b.id === c.botId) ?? bots[0]
      const memTokens = memoryOf(bot.id).reduce((n, m) => n + tokensOf(m.text) + 1, 0)
      const parts: ContextPart[] = [
        { kind: 'instructions', label: 'Instructions', tokens: 70 + tokensOf(bot.speciality) + (c.studio ? 190 : 40) },
        { kind: 'memory', label: `${bot.name}'s memory`, tokens: memTokens ? memTokens + 18 : 0 },
      ]
      if (c.studio) parts.push({ kind: 'tools', label: 'Studio tools', tokens: 940 })
      const files = c.files.map((f) => ({ name: f.name, tokens: f.mime.startsWith('image/') ? 1000 : Math.ceil(f.size / 4), rough: f.mime.startsWith('image/') || f.mime === 'application/pdf' }))
      parts.push({ kind: 'files', label: 'Files', tokens: files.reduce((n, f) => n + f.tokens, 0) })
      parts.push({ kind: 'conversation', label: 'Conversation', tokens: c.messages.filter((m) => !m.error).reduce((n, m) => n + tokensOf(m.text), 0) })
      return { chatId: c.id, title: c.title, botId: bot.id, botName: bot.name, provider: c.provider, model: c.model, studio: c.studio, parts, files, estimated: parts.reduce((n, p) => n + p.tokens, 0), lastUsage: c.lastUsage, messages: c.messages.filter((m) => !m.error).length }
    },
    async stopGeneration(id) { aborted.add(id) },
    async bridgeSnapshot() { return bridge.snapshot() },
    async onBridge(cb) { return bridge.subscribe(cb) },
    async bridgeResolvePairing(id, approve) { bridge.resolvePairing(id, approve) },
    async bridgeDisconnect() { bridge.disconnect() },
    async bridgeResolvePermission(id, allow) { return bridge.resolvePermission(id, allow) },
    async sendMessage(id, text, onDelta, onStep) {
      const c = need(id)
      if (!keys.has(c.provider)) throw new Error('No API key is saved on this computer.')
      if (c.title === 'New chat') c.title = text.split('\n')[0].slice(0, 48)
      c.messages.push({ id: uid(), role: 'user', text, ts: Date.now(), error: false })
      aborted.delete(id)
      const asked = tokensOf(JSON.stringify(c.messages.map((m) => m.text))) + 400
      if (c.studio) {
        const done = await studioReply(c, onDelta, onStep)
        const usage = { prompt: asked * 3, output: 90, thoughts: 200 }
        record(c.botId, c.model, usage)
        done.lastUsage = usage
        c.lastUsage = usage
        return done
      }
      const bot = bots.find((b) => b.id === c.botId)
      const who = bot && !bot.builtin ? ` as **${bot.name}**` : ''
      const reply = `This is the preview build, so there is no real model behind it. In the desktop app, **${c.model}**${who} would answer here.\n\nYou asked: ${text}`
      let out = ''
      for (const piece of reply.match(/.{1,12}/gs) ?? []) {
        if (aborted.has(id)) break
        await wait(tick)
        out += piece
        onDelta(piece)
      }
      if (out) {
        c.messages.push({ id: uid(), role: 'model', text: out, ts: Date.now(), error: false })
        const usage = { prompt: asked, output: tokensOf(out), thoughts: 0 }
        c.lastUsage = usage
        record(c.botId, c.model, usage)
      }
      return touch(c)
    },
  }
}
