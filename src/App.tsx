import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { defaultApi } from './api'
import { useBridge } from './bridge'
import type { Api, Bot, BotInput, ChatSummary, ChatView, Effort, MemoryItem, ModelInfo, ProviderId, ProviderStatus, Step } from './api/types'
import { ConnectionDialog, PairingDialog, PermissionDialog, StudioBanner } from './components/StudioDialogs'
import ContextPanel from './components/ContextPanel'
import SettingsDialog from './components/SettingsDialog'
import Sidebar, { type View } from './components/Sidebar'
import { errorText, fileToBase64, pickModel } from './util'
import ChatPanel, { type Notice } from './views/ChatPanel'
import BotsView from './views/BotsView'
import ContextView from './views/ContextView'
import KeySetup from './views/KeySetup'
import MemoryView from './views/MemoryView'
import SearchView from './views/SearchView'
import UsageView from './views/UsageView'

const KODEX = 'kodex'

/** One chat that is answering right now. Several can answer at the same time. */
interface Run { pending: string; streaming: string; steps: Step[] }

export default function App({ api: given }: { api?: Api }) {
  const api = useMemo(() => given ?? defaultApi(), [given])
  const [phase, setPhase] = useState<'loading' | 'key' | 'main'>('loading')
  const [providers, setProviders] = useState<ProviderStatus[]>([])
  /** Models fetched so far, by provider. Each is loaded the first time it is needed. */
  const [modelsBy, setModelsBy] = useState<Partial<Record<ProviderId, ModelInfo[]>>>({})
  const [draft, setDraft] = useState<{ provider: ProviderId; model: string; effort: Effort }>({ provider: 'gemini', model: 'gemini-2.5-flash', effort: 'medium' })
  const [chats, setChats] = useState<ChatSummary[]>([])
  const [chat, setChat] = useState<ChatView | null>(null)
  const [memory, setMemory] = useState<MemoryItem[]>([])
  const [view, setView] = useState<View>('chat')
  const [bots, setBots] = useState<Bot[]>([])
  const [botId, setBotId] = useState(KODEX)
  const [runs, setRuns] = useState<Record<string, Run>>({})
  const chatRef = useRef<ChatView | null>(null)
  chatRef.current = chat
  const [notice, setNotice] = useState<Notice | null>(null)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [studioOpen, setStudioOpen] = useState(false)
  const studio = useBridge(api, phase === 'main')

  const refreshChats = useCallback(async () => setChats(await api.listChats()), [api])
  const fail = (e: unknown) => setNotice({ kind: 'error', text: errorText(e) })

  const connected = useMemo(() => providers.filter((p) => p.hasKey), [providers])

  const loadModels = useCallback(async (provider: ProviderId): Promise<ModelInfo[]> => {
    const list = await api.listModels(provider)
    setModelsBy((m) => ({ ...m, [provider]: list }))
    return list
  }, [api])

  /** Opens the main screen on `provider`, falling back to the first one with a key. */
  const enterMain = useCallback(async (provider?: ProviderId, known?: ProviderStatus[]) => {
    const list = known ?? (await api.providers())
    setProviders(list)
    const s = await api.getSettings()
    const have = list.filter((p) => p.hasKey)
    const use = [provider, s.provider].find((p) => p && have.some((h) => h.id === p)) ?? have[0]?.id
    if (!use) { setPhase('key'); return }
    let models: ModelInfo[] = []
    try { models = await loadModels(use) } catch (e) { fail(e) }
    setDraft({ provider: use, model: pickModel(use, models, s.provider === use ? s.model : null) ?? '', effort: s.effort })
    const all = await api.listChats()
    setChats(all)
    setBots(await api.listBots())
    setMemory(await api.listMemory(KODEX))
    if (api.mode === 'preview' && all.some((c) => c.id === 'demo')) { const d = await api.getChat('demo'); setChat(d); setBotId(d.botId) }
    setPhase('main')
  }, [api, loadModels]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    let live = true
    ;(async () => {
      if (!(await api.keyStatus())) {
        const list = await api.providers()
        if (live) { setProviders(list); setPhase('key') }
        return
      }
      if (live) await enterMain()
    })().catch(() => live && setPhase('key'))
    return () => { live = false }
  }, [api, enterMain])

  // Each bot has its own memory, so the notes shown follow the selected bot.
  useEffect(() => {
    if (phase !== 'main') return
    let live = true
    api.listMemory(botId).then((m) => live && setMemory(m)).catch(() => live && setMemory([]))
    return () => { live = false }
  }, [api, botId, phase])

  const connect = async (provider: ProviderId, key: string) => {
    const list = await api.saveKey(provider, key)
    setModelsBy((m) => ({ ...m, [provider]: list }))
    setNotice(null)
    await enterMain(provider)
  }

  /** Keys changed in Settings: refresh what can be chosen, and leave a provider that lost its key. */
  const keysChanged = async (provider: ProviderId, change: 'saved' | 'removed') => {
    const list = await api.providers()
    setProviders(list)
    const have = list.filter((p) => p.hasKey)
    if (have.length === 0) {
      setSettingsOpen(false)
      setChat(null)
      setBotId(KODEX)
      setModelsBy({})
      setNotice(null)
      setPhase('key')
      return
    }
    if (change === 'saved') {
      try { await loadModels(provider) } catch (e) { fail(e) }
      return
    }
    setModelsBy((m) => ({ ...m, [provider]: undefined }))
    if (draft.provider === provider) await switchProvider(have[0].id)
  }

  const current = chat ? { provider: chat.provider, model: chat.model, effort: chat.effort } : draft
  const models = modelsBy[current.provider] ?? []
  const allModels = useMemo(() => Object.values(modelsBy).flat().filter((m): m is ModelInfo => !!m), [modelsBy])

  const ensureChat = async (): Promise<ChatView> => {
    if (chat) return chat
    const made = await api.createChat(draft.provider, draft.model, draft.effort, view === 'studio', botId)
    setChat(made)
    await refreshChats()
    return made
  }

  const changeOptions = async (provider: ProviderId, model: string, effort: Effort) => {
    setDraft({ provider, model, effort })
    if (!chat) return
    try { setChat(await api.setChatOptions(chat.id, provider, model, effort)) } catch (e) { fail(e) }
  }

  /** Moving to another provider also means moving to one of its models, so those are fetched first. */
  const switchProvider = async (provider: ProviderId) => {
    try {
      const list = modelsBy[provider] ?? (await loadModels(provider))
      const model = pickModel(provider, list)
      if (!model) throw new Error(`${providers.find((p) => p.id === provider)?.name ?? 'This provider'} has no models you can use with this key.`)
      await changeOptions(provider, model, current.effort)
    } catch (e) { fail(e) }
  }

  const patchRun = (id: string, f: (r: Run) => Run) => setRuns((all) => (all[id] ? { ...all, [id]: f(all[id]) } : all))

  const send = async (text: string) => {
    setNotice(null)
    let id: string | null = null
    try {
      const c = await ensureChat()
      id = c.id
      const chatId = c.id
      setRuns((all) => ({ ...all, [chatId]: { pending: text, streaming: '', steps: [] } }))
      const done = await api.sendMessage(
        chatId,
        text,
        (d) => patchRun(chatId, (r) => ({ ...r, streaming: r.streaming + d })),
        (i, st) => patchRun(chatId, (r) => { const steps = r.steps.slice(); steps[i] = st; return { ...r, steps } }),
      )
      // Only show the answer if that chat is still the one on screen. Otherwise it is waiting in the chat list.
      if (chatRef.current?.id === chatId) setChat(done)
    } catch (e) {
      const m = errorText(e)
      if (m.startsWith('No API key')) {
        const list = await api.providers().catch(() => providers)
        setProviders(list)
        if (list.some((p) => p.hasKey)) setNotice({ kind: 'error', text: `There is no ${providers.find((p) => p.id === chatRef.current?.provider)?.name ?? ''} key saved. Add one in Settings, or pick another provider below.`.replace('no  key', 'no key') })
        else setPhase('key')
      }
      else if (!id || chatRef.current?.id === id) fail(e)
      if (id && chatRef.current?.id === id) api.getChat(id).then((c) => chatRef.current?.id === c.id && setChat(c)).catch(() => {})
    } finally {
      if (id) { const done = id; setRuns((all) => { const { [done]: _gone, ...rest } = all; return rest }) }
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
      setBotId(c.botId)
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
      const own = chat?.botId ?? botId
      const items = await api.addMemory(text, own)
      if (own === botId) setMemory(items)
      const name = bots.find((b) => b.id === own)?.name ?? 'Kodex'
      setNotice({ kind: 'info', text: `Saved to ${name}'s memory. ${name} will use it in every chat.` })
    } catch (e) { fail(e) }
  }

  const refreshBots = async () => setBots(await api.listBots())
  const createBot = async (input: BotInput) => { const b = await api.createBot(input); await refreshBots(); setBotId(b.id) }
  const updateBot = async (id: string, input: BotInput) => { await api.updateBot(id, input); await refreshBots() }
  const deleteBot = async (id: string) => {
    await api.deleteBot(id)
    if (botId === id) setBotId(KODEX)
    if (chat?.botId === id) setChat(null)
    await refreshBots()
    await refreshChats()
  }
  const chatWith = (b: Bot) => { setBotId(b.id); setChat(null); setNotice(null); setView('chat') }

  const run = chat ? runs[chat.id] : undefined
  const running = useMemo(() => new Set(Object.keys(runs)), [runs])
  const bot = bots.find((b) => b.id === (chat?.botId ?? botId)) ?? bots[0]

  if (phase === 'loading') return <div className="h-full bg-ink" />
  if (phase === 'key') return <KeySetup providers={providers} onSubmit={connect} preview={api.mode === 'preview'} />

  return (
    <div className="flex h-full">
      <Sidebar chats={chats} bots={bots} activeBotId={botId} running={running} activeId={chat?.id ?? null} view={view} onNew={newChat} onOpen={openChat} onDelete={deleteChat} onNav={navigate} onSettings={() => setSettingsOpen(true)} studio={studio} onStudioStatus={() => setStudioOpen(true)} />
      {(view === 'chat' || view === 'studio') && (
        <>
          <ChatPanel
            chat={chat}
            bot={bot}
            pending={run?.pending ?? null}
            streaming={run ? run.streaming : null}
            providers={connected}
            provider={current.provider}
            models={models}
            model={current.model}
            effort={current.effort}
            notice={notice}
            onDismissNotice={() => setNotice(null)}
            onSend={send}
            onStop={() => chat && api.stopGeneration(chat.id)}
            onAttach={attach}
            onRemoveFile={(id) => chat && api.removeFile(chat.id, id).then(setChat).catch(fail)}
            onProvider={switchProvider}
            onModel={(m) => changeOptions(current.provider, m, current.effort)}
            onEffort={(e) => changeOptions(current.provider, current.model, e)}
            onRemember={remember}
            studio={view === 'studio'}
            liveSteps={run?.steps ?? []}
            banner={view === 'studio' ? <StudioBanner snap={studio} onDetails={() => setStudioOpen(true)} /> : undefined}
          />
          <ContextPanel botName={bot?.name ?? 'Kodex'} files={chat?.files ?? []} memory={memory} onRemoveFile={(id) => chat && api.removeFile(chat.id, id).then(setChat).catch(fail)} onOpenMemory={() => setView('memory')} />
        </>
      )}
      {view === 'search' && <SearchView api={api} onOpen={openChat} />}
      {view === 'memory' && bot && (
        <MemoryView
          bot={bot}
          items={memory}
          onAdd={async (t) => setMemory(await api.addMemory(t, bot.id))}
          onDelete={(id) => api.deleteMemory(id, bot.id).then(setMemory).catch(fail)}
        />
      )}
      {view === 'bots' && (
        <BotsView bots={bots} chats={chats} running={running} activeId={botId} onChat={chatWith} onMemory={(b) => { setBotId(b.id); setView('memory') }} onCreate={createBot} onUpdate={updateBot} onDelete={deleteBot} />
      )}
      {view === 'tokens' && <UsageView api={api} />}
      {view === 'context' && <ContextView key={chat?.id ?? 'none'} api={api} chats={chats} models={allModels} providers={providers} initialChatId={chat?.id ?? null} />}
      {studioOpen && <ConnectionDialog api={api} snap={studio} onClose={() => setStudioOpen(false)} />}
      {studio?.pairing && <PairingDialog api={api} snap={studio} />}
      {studio?.permission && <PermissionDialog api={api} snap={studio} />}
      {settingsOpen && <SettingsDialog api={api} onClose={() => setSettingsOpen(false)} onKeysChanged={keysChanged} />}
    </div>
  )
}
