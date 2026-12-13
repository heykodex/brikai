import { useCallback, useEffect, useMemo, useState } from 'react'
import { defaultApi } from './api'
import { useBridge } from './bridge'
import type { Api, ChatSummary, ChatView, Effort, MemoryItem, ModelInfo, Step } from './api/types'
import { ConnectionDialog, PairingDialog, PermissionDialog, StudioBanner } from './components/StudioDialogs'
import ContextPanel from './components/ContextPanel'
import SettingsDialog from './components/SettingsDialog'
import Sidebar, { type View } from './components/Sidebar'
import { errorText, fileToBase64 } from './util'
import ChatPanel, { type Notice } from './views/ChatPanel'
import KeySetup from './views/KeySetup'
import MemoryView from './views/MemoryView'
import SearchView from './views/SearchView'

export default function App({ api: given }: { api?: Api }) {
  const api = useMemo(() => given ?? defaultApi(), [given])
  const [phase, setPhase] = useState<'loading' | 'key' | 'main'>('loading')
  const [models, setModels] = useState<ModelInfo[]>([])
  const [draft, setDraft] = useState<{ model: string; effort: Effort }>({ model: 'gemini-2.5-flash', effort: 'medium' })
  const [chats, setChats] = useState<ChatSummary[]>([])
  const [chat, setChat] = useState<ChatView | null>(null)
  const [memory, setMemory] = useState<MemoryItem[]>([])
  const [view, setView] = useState<View>('chat')
  const [pending, setPending] = useState<string | null>(null)
  const [streaming, setStreaming] = useState<string | null>(null)
  const [liveSteps, setLiveSteps] = useState<Step[]>([])
  const [notice, setNotice] = useState<Notice | null>(null)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [studioOpen, setStudioOpen] = useState(false)
  const studio = useBridge(api, phase === 'main')

  const refreshChats = useCallback(async () => setChats(await api.listChats()), [api])
  const fail = (e: unknown) => setNotice({ kind: 'error', text: errorText(e) })

  const enterMain = useCallback(async (list: ModelInfo[]) => {
    const s = await api.getSettings()
    const pick = [s.model, 'gemini-2.5-flash', list[0]?.id].find((m) => m && (list.length === 0 || list.some((x) => x.id === m)))
    setModels(list)
    setDraft({ model: pick ?? 'gemini-2.5-flash', effort: s.effort })
    const all = await api.listChats()
    setChats(all)
    setMemory(await api.listMemory())
    if (api.mode === 'preview' && all.some((c) => c.id === 'demo')) setChat(await api.getChat('demo'))
    setPhase('main')
  }, [api])

  useEffect(() => {
    let live = true
    ;(async () => {
      if (!(await api.keyStatus())) return live && setPhase('key')
      let list: ModelInfo[] = []
      try { list = await api.listModels() } catch (e) { if (live) fail(e) }
      if (live) await enterMain(list)
    })().catch(() => live && setPhase('key'))
    return () => { live = false }
  }, [api, enterMain])

  const connect = async (key: string) => {
    const list = await api.saveKey(key)
    setNotice(null)
    await enterMain(list)
  }

  const resetKey = async () => {
    await api.resetKey()
    setSettingsOpen(false)
    setChat(null)
    setModels([])
    setNotice(null)
    setPhase('key')
  }

  const current = chat ? { model: chat.model, effort: chat.effort } : draft

  const ensureChat = async (): Promise<ChatView> => {
    if (chat) return chat
    const made = await api.setChatOptions((await api.createChat(draft.model, draft.effort, view === 'studio')).id, draft.model, draft.effort)
    setChat(made)
    await refreshChats()
    return made
  }

  const changeOptions = async (model: string, effort: Effort) => {
    setDraft({ model, effort })
    if (!chat) return
    try { setChat(await api.setChatOptions(chat.id, model, effort)) } catch (e) { fail(e) }
  }

  const send = async (text: string) => {
    setNotice(null)
    try {
      const c = await ensureChat()
      setPending(text)
      setStreaming('')
      setLiveSteps([])
      const done = await api.sendMessage(c.id, text, (d) => setStreaming((s) => (s ?? '') + d), (i, st) => setLiveSteps((all) => { const next = all.slice(); next[i] = st; return next }))
      setChat(done)
    } catch (e) {
      const m = errorText(e)
      if (m.startsWith('No API key')) setPhase('key')
      else fail(e)
      if (chat) api.getChat(chat.id).then(setChat).catch(() => {})
    } finally {
      setPending(null)
      setStreaming(null)
      setLiveSteps([])
      refreshChats().catch(() => {})
    }
  }

  const attach = async (files: File[]) => {
    setNotice(null)
    try {
      let c = await ensureChat()
      for (const f of files) {
        try {
          c = await api.addFile(c.id, { name: f.name, mime: f.type, dataB64: await fileToBase64(f) })
          setChat(c)
        } catch (e) { fail(e) }
      }
    } catch (e) { fail(e) }
  }

  const openChat = async (id: string) => {
    try {
      const c = await api.getChat(id)
      setChat(c)
      setView(c.studio ? 'studio' : 'chat')
      setNotice(null)
    } catch (e) { fail(e); await refreshChats() }
  }

  const newChat = () => { setChat(null); setView('chat'); setNotice(null) }

  // Brik Studio and plain chat each keep their own kind of conversation: switching starts a fresh one of the right kind.
  const navigate = (v: View) => {
    if (v === 'studio' && (view === 'studio' || !chat?.studio)) setChat(null)
    if (v === 'chat' && chat?.studio) setChat(null)
    setNotice(null)
    setView(v)
  }

  const deleteChat = async (id: string) => {
    await api.deleteChat(id).catch(fail)
    if (chat?.id === id) setChat(null)
    await refreshChats()
  }

  const remember = async (text: string) => {
    try {
      setMemory(await api.addMemory(text))
      setNotice({ kind: 'info', text: 'Saved to memory. Brik will use it in every chat.' })
    } catch (e) { fail(e) }
  }

  if (phase === 'loading') return <div className="h-full bg-ink" />
  if (phase === 'key') return <KeySetup onSubmit={connect} preview={api.mode === 'preview'} />

  return (
    <div className="flex h-full">
      <Sidebar chats={chats} activeId={chat?.id ?? null} view={view} onNew={newChat} onOpen={openChat} onDelete={deleteChat} onNav={navigate} onSettings={() => setSettingsOpen(true)} studio={studio} onStudioStatus={() => setStudioOpen(true)} />
      {(view === 'chat' || view === 'studio') && (
        <>
          <ChatPanel
            chat={chat}
            pending={pending}
            streaming={streaming}
            models={models}
            model={current.model}
            effort={current.effort}
            notice={notice}
            onDismissNotice={() => setNotice(null)}
            onSend={send}
            onStop={() => chat && api.stopGeneration(chat.id)}
            onAttach={attach}
            onRemoveFile={(id) => chat && api.removeFile(chat.id, id).then(setChat).catch(fail)}
            onModel={(m) => changeOptions(m, current.effort)}
            onEffort={(e) => changeOptions(current.model, e)}
            onRemember={remember}
            studio={view === 'studio'}
            liveSteps={liveSteps}
            banner={view === 'studio' ? <StudioBanner snap={studio} onDetails={() => setStudioOpen(true)} /> : undefined}
          />
          <ContextPanel files={chat?.files ?? []} memory={memory} onRemoveFile={(id) => chat && api.removeFile(chat.id, id).then(setChat).catch(fail)} onOpenMemory={() => setView('memory')} />
        </>
      )}
      {view === 'search' && <SearchView api={api} onOpen={openChat} />}
      {view === 'memory' && (
        <MemoryView
          items={memory}
          onAdd={async (t) => setMemory(await api.addMemory(t))}
          onDelete={(id) => api.deleteMemory(id).then(setMemory).catch(fail)}
        />
      )}
      {studioOpen && <ConnectionDialog api={api} snap={studio} onClose={() => setStudioOpen(false)} />}
      {studio?.pairing && <PairingDialog api={api} snap={studio} />}
      {studio?.permission && <PermissionDialog api={api} snap={studio} />}
      {settingsOpen && <SettingsDialog api={api} onClose={() => setSettingsOpen(false)} onReset={resetKey} />}
    </div>
  )
}
