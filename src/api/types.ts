export type Effort = 'low' | 'medium' | 'high'

export interface Message { id: string; role: 'user' | 'model'; text: string; ts: number; error: boolean }
export interface FileInfo { id: string; name: string; mime: string; size: number }
export interface ChatView {
  id: string; title: string; created: number; updated: number
  model: string; effort: Effort; messages: Message[]; files: FileInfo[]
}
export interface ChatSummary { id: string; title: string; updated: number }
export interface MemoryItem { id: string; text: string; created: number }
export interface SearchHit { chatId: string; title: string; snippet: string; updated: number }
export interface ModelInfo { id: string; name: string }
export interface Settings { model: string | null; effort: Effort }
export interface NewFile { name: string; mime: string; dataB64: string }

/** Everything the interface can ask the app to do. The desktop build answers from Rust, the preview build from memory. */
export interface Api {
  mode: 'desktop' | 'preview'
  keyStatus(): Promise<boolean>
  saveKey(key: string): Promise<ModelInfo[]>
  resetKey(): Promise<void>
  listModels(): Promise<ModelInfo[]>
  getSettings(): Promise<Settings>
  dataDir(): Promise<string>
  listChats(): Promise<ChatSummary[]>
  createChat(model: string, effort: Effort): Promise<ChatView>
  getChat(id: string): Promise<ChatView>
  deleteChat(id: string): Promise<void>
  setChatOptions(id: string, model: string, effort: Effort): Promise<ChatView>
  addFile(chatId: string, file: NewFile): Promise<ChatView>
  removeFile(chatId: string, fileId: string): Promise<ChatView>
  searchChats(query: string): Promise<SearchHit[]>
  listMemory(): Promise<MemoryItem[]>
  addMemory(text: string): Promise<MemoryItem[]>
  deleteMemory(id: string): Promise<MemoryItem[]>
  sendMessage(chatId: string, text: string, onDelta: (d: string) => void): Promise<ChatView>
  stopGeneration(chatId: string): Promise<void>
}
