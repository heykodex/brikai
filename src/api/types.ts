export type Effort = 'low' | 'medium' | 'high'

export type ProviderId = 'gemini' | 'anthropic' | 'openai' | 'deepseek' | 'grok' | 'groq'
/** An AI company Brik AI can use, and whether a key for it is saved on this computer. */
export interface ProviderStatus {
  id: ProviderId; name: string; company: string
  /** Where the person creates a key. */
  keyUrl: string; keyHint: string
  /** Can its models read images and PDFs? */
  images: boolean; pdf: boolean
  /** Does the Effort setting do anything for its models? */
  effort: boolean
  hasKey: boolean
  storage: KeyStorage
}

export type StepStatus = 'running' | 'done' | 'denied' | 'failed'
/** One thing Brik did in Roblox Studio while answering, such as reading or editing a script. */
export interface Step { tool: string; target: string; status: StepStatus; detail?: string }
export interface Message { id: string; role: 'user' | 'model'; text: string; ts: number; error: boolean; steps?: Step[] }
export interface FileInfo { id: string; name: string; mime: string; size: number }
export interface ChatView {
  id: string; title: string; created: number; updated: number
  provider: ProviderId; model: string; effort: Effort; messages: Message[]; files: FileInfo[]; studio: boolean
  /** The bot this chat belongs to. */
  botId: string
  /** What the provider counted for the latest request. `prompt` is how big the context was at that point. */
  lastUsage: Usage | null
}
export interface ChatSummary { id: string; title: string; updated: number; studio: boolean; botId: string }

/** A named helper with its own memory and speciality. Separate from the Studio agent. */
export interface Bot {
  id: string; name: string
  /** A small picture as a data URL, kept on this computer. */
  image?: string
  /** What the bot is for. Empty means it does everything. */
  speciality: string
  created: number
  /** Kodex, the bot everyone has. It can't be deleted or renamed. */
  builtin: boolean
}
export interface BotInput { name: string; speciality: string; image?: string | null }

/** Tokens as reported by the provider. */
export interface Usage { prompt: number; output: number; thoughts: number }
export interface UsageTotals { requests: number; prompt: number; output: number; thoughts: number; total: number }
export interface DayUsage extends UsageTotals { date: string }
export interface UsageGroup extends UsageTotals { key: string; label: string }
export interface UsageReport { days: DayUsage[]; total: UsageTotals; byModel: UsageGroup[]; byBot: UsageGroup[]; firstTs: number | null }

export type ContextKind = 'instructions' | 'memory' | 'tools' | 'files' | 'conversation'
export interface ContextPart { kind: ContextKind; label: string; tokens: number }
export interface ContextFileUse { name: string; tokens: number; rough: boolean }
export interface ContextReport {
  chatId: string; title: string; botId: string; botName: string; provider: ProviderId; model: string; studio: boolean
  parts: ContextPart[]; files: ContextFileUse[]
  /** Our estimate of the next request. */
  estimated: number
  lastUsage: Usage | null
  messages: number
}
export interface MemoryItem { id: string; text: string; created: number }
export interface SearchHit { chatId: string; title: string; snippet: string; updated: number }
export interface ModelInfo { id: string; name: string; inputLimit?: number | null }
export interface Settings { provider: ProviderId; model: string | null; effort: Effort }
export interface NewFile { name: string; mime: string; dataB64: string }

export interface StudioInfo { placeName: string; placeId: number; studioVersion: string }
export interface BridgeAgent {
  name: string; model: string | null; state: 'idle' | 'working' | 'waiting'
  currentFile: string | null; filesEdited: number; recentFiles: string[]
}
export interface BridgePairing { id: string; code: string; studio: StudioInfo; pluginVersion: string; createdMs: number; expiresMs: number }
export interface BridgeSession { id: string; connectedMs: number; lastSeenMs: number; online: boolean; studio: StudioInfo; pluginVersion: string }
export interface BridgePermission { id: string; kind: string; file: string | null; summary: string; detail?: string; requestedMs: number }
/** What the app knows about the Roblox Studio connection. Times are the app's own clock, in milliseconds. */
export interface BridgeSnapshot {
  rev: number; nowMs: number; port: number | null; appKind: string; appVersion: string
  pairing: BridgePairing | null; session: BridgeSession | null; agent: BridgeAgent; permission: BridgePermission | null
}

/** Where a provider's key is kept on this computer. */
export interface KeyStorage { kind: 'keychain' | 'file' | 'none'; place: string; note: string | null }

/** Everything the interface can ask the app to do. The desktop build answers from Rust, the preview build from memory. */
export interface Api {
  mode: 'desktop' | 'preview'
  /** True when at least one provider has a key saved. */
  keyStatus(): Promise<boolean>
  /** Every provider, with whether its key is saved and where. */
  providers(): Promise<ProviderStatus[]>
  /** Checks the key with the provider first, and saves it on this computer only if the provider accepts it. */
  saveKey(provider: ProviderId, key: string): Promise<ModelInfo[]>
  resetKey(provider: ProviderId): Promise<void>
  listModels(provider: ProviderId): Promise<ModelInfo[]>
  getSettings(): Promise<Settings>
  dataDir(): Promise<string>
  listChats(): Promise<ChatSummary[]>
  createChat(provider: ProviderId, model: string, effort: Effort, studio?: boolean, botId?: string): Promise<ChatView>
  getChat(id: string): Promise<ChatView>
  deleteChat(id: string): Promise<void>
  setChatOptions(id: string, provider: ProviderId, model: string, effort: Effort): Promise<ChatView>
  addFile(chatId: string, file: NewFile): Promise<ChatView>
  removeFile(chatId: string, fileId: string): Promise<ChatView>
  searchChats(query: string): Promise<SearchHit[]>
  /** Memory belongs to a bot. Without a bot id it is Kodex's. */
  listMemory(botId?: string): Promise<MemoryItem[]>
  addMemory(text: string, botId?: string): Promise<MemoryItem[]>
  deleteMemory(id: string, botId?: string): Promise<MemoryItem[]>
  listBots(): Promise<Bot[]>
  createBot(input: BotInput): Promise<Bot>
  updateBot(id: string, input: BotInput): Promise<Bot>
  /** Deletes the bot and its memory. Its chats move to Kodex. */
  deleteBot(id: string): Promise<void>
  /** Token usage for the last `days` days, as the providers reported it. */
  usageReport(days: number): Promise<UsageReport>
  clearUsage(): Promise<void>
  contextReport(chatId: string): Promise<ContextReport>
  /** `onStep` reports each Studio action when it starts and again when it ends, under the same index. */
  sendMessage(chatId: string, text: string, onDelta: (d: string) => void, onStep?: (index: number, step: Step) => void): Promise<ChatView>
  stopGeneration(chatId: string): Promise<void>
  bridgeSnapshot(): Promise<BridgeSnapshot>
  /** Calls back on every change to the Studio connection. Returns a function that stops listening. */
  onBridge(cb: (s: BridgeSnapshot) => void): Promise<() => void>
  bridgeResolvePairing(id: string, approve: boolean): Promise<void>
  bridgeDisconnect(): Promise<void>
  bridgeResolvePermission(id: string, allow: boolean): Promise<boolean>
}
