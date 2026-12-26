import { BookmarkPlus, X } from 'lucide-react'
import { useEffect, useRef, useState, type DragEvent } from 'react'
import type { Bot, ChatView, Effort, ModelInfo, ProviderId, ProviderStatus, Step } from '../api/types'
import Avatar from '../components/Avatar'
import Composer from '../components/Composer'
import Markdown from '../components/Markdown'
import Steps from '../components/Steps'

export interface Notice { kind: 'error' | 'info'; text: string }

interface Props {
  chat: ChatView | null
  /** The bot this conversation is with. */
  bot?: Bot
  pending: string | null
  streaming: string | null
  providers: ProviderStatus[]
  provider: ProviderId
  models: ModelInfo[]
  model: string
  effort: Effort
  notice: Notice | null
  onDismissNotice: () => void
  onSend: (text: string) => void
  onStop: () => void
  onAttach: (files: File[]) => void
  onRemoveFile: (id: string) => void
  onProvider: (p: ProviderId) => void
  onModel: (m: string) => void
  onEffort: (e: Effort) => void
  onRemember: (text: string) => void
  /** Brik Studio: the agent can read and change the connected Roblox Studio project. */
  studio?: boolean
  liveSteps?: Step[]
  /** Shown above the composer in Brik Studio. */
  banner?: React.ReactNode
}

export default function ChatPanel(p: Props) {
  const end = useRef<HTMLDivElement>(null)
  const [dragging, setDragging] = useState(false)
  const sending = p.streaming !== null
  const messages = p.chat?.messages ?? []

  useEffect(() => { end.current?.scrollIntoView({ block: 'end' }) }, [messages.length, p.streaming, p.pending, p.liveSteps?.length])

  const onDrop = (e: DragEvent) => {
    e.preventDefault()
    setDragging(false)
    if (e.dataTransfer.files.length) p.onAttach([...e.dataTransfer.files])
  }
  // A chat opened while it is still answering already has the question saved, so don't show it twice.
  const last = messages[messages.length - 1]
  const showPending = !!p.pending && !(last?.role === 'user' && last.text.trim() === p.pending.trim())
  const empty = messages.length === 0 && !p.pending

  return (
    <section
      aria-label={p.studio ? 'Brik Studio' : 'Chat'}
      className="relative flex min-w-0 flex-1 flex-col"
      onDragOver={(e) => { e.preventDefault(); setDragging(true) }}
      onDragLeave={(e) => { if (e.currentTarget === e.target) setDragging(false) }}
      onDrop={onDrop}
    >
      <header className="flex h-12 shrink-0 items-center justify-between gap-4 border-b border-line px-5">
        <div className="flex min-w-0 items-center gap-3">
          {p.bot && <Avatar bot={p.bot} size={24} />}
          <h1 className="truncate text-sm font-semibold">{p.chat?.title ?? (p.studio ? 'Brik Studio' : 'New chat')}</h1>
          {p.bot && <span className="hidden shrink-0 text-xs text-mute sm:inline">with {p.bot.name}</span>}
        </div>
        <div role="group" aria-label="Mode" className="flex shrink-0 rounded-md border border-line p-0.5 text-xs">
          <button type="button" aria-pressed="true" className="rounded bg-paper px-3 py-1 font-semibold text-ink">Chat</button>
          <button type="button" disabled title="Work mode is coming later" className="rounded px-3 py-1 text-neutral-600">Work</button>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex min-h-full w-full max-w-3xl flex-col px-5 py-6">
          {empty ? (
            <div className="m-auto py-16 text-left">
              <h2 className="display text-5xl">{p.studio ? 'What should Brik change?' : p.bot && !p.bot.builtin ? `What should ${p.bot.name} work on?` : 'What are we building?'}</h2>
              <p className="mt-4 max-w-md leading-relaxed text-mute">
                {p.bot && !p.bot.builtin && !p.studio && p.bot.speciality
                  ? p.bot.speciality
                  : p.studio
                  ? 'Describe a bug or a feature. Brik reads your scripts in Roblox Studio, shows you each change as a diff, and writes it only when you allow it. Ctrl+Z undoes it.'
                  : 'Describe a feature or paste a bug. Add scripts with the paperclip so Brik can read them, and pick a model below.'}
              </p>
            </div>
          ) : (
            <ol className="space-y-6">
              {messages.map((m) => (
                <li key={m.id} className="group">
                  {m.role === 'user' ? (
                    <div className="flex items-start justify-end gap-2">
                      <button type="button" onClick={() => p.onRemember(m.text)} aria-label="Remember this" title="Remember this" className="mt-2 hidden rounded p-1 text-mute hover:text-paper focus:block group-hover:block">
                        <BookmarkPlus size={13} />
                      </button>
                      <p className="max-w-[85%] whitespace-pre-wrap rounded-md bg-surface px-3 py-2 text-[14px] leading-relaxed [overflow-wrap:anywhere]">{m.text}</p>
                    </div>
                  ) : m.error ? (
                    <p role="alert" className="border-l-2 border-neutral-500 pl-3 text-sm leading-relaxed text-neutral-300 [overflow-wrap:anywhere]">{m.text}</p>
                  ) : (
                    <>
                      <Steps steps={m.steps ?? []} />
                      <Markdown text={m.text} />
                    </>
                  )}
                </li>
              ))}
              {showPending && (
                <li className="flex justify-end"><p className="max-w-[85%] whitespace-pre-wrap rounded-md bg-surface px-3 py-2 text-[14px] leading-relaxed [overflow-wrap:anywhere]">{p.pending}</p></li>
              )}
              {sending && (
                <li aria-live="polite" aria-label="Brik is replying">
                  <Steps steps={p.liveSteps ?? []} />
                  {p.streaming ? <Markdown text={p.streaming} /> : null}
                  <span aria-hidden className="slot text-paper" />
                </li>
              )}
            </ol>
          )}
          <div ref={end} />
        </div>
      </div>

      <div className="mx-auto w-full max-w-3xl px-5 pb-4">
        {p.banner}
        {p.notice && (
          <div role={p.notice.kind === 'error' ? 'alert' : 'status'} className="mb-2 flex items-start justify-between gap-3 rounded-md border border-neutral-700 px-3 py-2 text-xs text-neutral-300">
            <span className="[overflow-wrap:anywhere]">{p.notice.text}</span>
            <button type="button" onClick={p.onDismissNotice} aria-label="Dismiss" className="shrink-0 text-mute hover:text-paper"><X size={13} /></button>
          </div>
        )}
        <Composer
          files={p.chat?.files ?? []}
          providers={p.providers}
          provider={p.provider}
          models={p.models}
          model={p.model}
          effort={p.effort}
          sending={sending}
          onSend={p.onSend}
          onStop={p.onStop}
          onAttach={p.onAttach}
          onRemoveFile={p.onRemoveFile}
          onProvider={p.onProvider}
          onModel={p.onModel}
          onEffort={p.onEffort}
        />
      </div>

      {dragging && <div aria-hidden className="pointer-events-none absolute inset-2 grid place-items-center rounded-md border border-dashed border-neutral-500 bg-black/80 text-sm">Drop files to add them to this chat</div>}
    </section>
  )
}
