export type Effort = 'low' | 'medium' | 'high'

export type StepStatus = 'running' | 'done' | 'denied' | 'failed'
/** One thing Brik did in Roblox Studio while answering, such as reading or editing a script. */
export interface Step { tool: string; target: string; status: StepStatus; detail?: string }
export interface Message { id: string; role: 'user' | 'model'; text: string; ts: number; error: boolean; steps?: Step[] }
export interface FileInfo { id: string; name: string; mime: string; size: number }
export interface ChatView {
  id: string; title: string; created: number; updated: number
  model: string; effort: Effort; messages: Message[]; files: FileInfo[]; studio: boolean
}
export interface ChatSummary { id: string; title: string; updated: number; studio: boolean }
export interface MemoryItem { id: string; text: string; created: number }
export interface SearchHit { chatId: string; title: string; snippet: string; updated: number }
export interface ModelInfo { id: string; name: string }
export interface Settings { model: string | null; effort: Effort }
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

/** Where the Gemini key is kept on this computer. */
export interface KeyStorage { kind: 'keychain' | 'file' | 'none'; place: string; note: string | null }

/** Everything the interface can ask the app to do. The desktop build answers from Rust, the preview build from memory. */
export interface Api {
  mode: 'desktop' | 'preview'
  keyStatus(): Promise<boolean>
  keyStorage(): Promise<KeyStorage>
  saveKey(key: string): Promise<ModelInfo[]>
  resetKey(): Promise<void>
  listModels(): Promise<ModelInfo[]>
  getSettings(): Promise<Settings>
  dataDir(): Promise<string>
  listChats(): Promise<ChatSummary[]>
  createChat(model: string, effort: Effort, studio?: boolean): Promise<ChatView>
  getChat(id: string): Promise<ChatView>
  deleteChat(id: string): Promise<void>
  setChatOptions(id: string, model: string, effort: Effort): Promise<ChatView>
  addFile(chatId: string, file: NewFile): Promise<ChatView>
  removeFile(chatId: string, fileId: string): Promise<ChatView>
  searchChats(query: string): Promise<SearchHit[]>
  listMemory(): Promise<MemoryItem[]>
  addMemory(text: string): Promise<MemoryItem[]>
  deleteMemory(id: string): Promise<MemoryItem[]>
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
