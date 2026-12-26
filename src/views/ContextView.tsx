import { useEffect, useState } from 'react'
import type { Api, ChatSummary, ContextKind, ContextReport, ModelInfo, ProviderStatus } from '../api/types'
import { errorText, formatTokens } from '../util'

const n = (v: number) => v.toLocaleString('en-US')

/** Neutral shades only, so the bar still reads in the app's black and white. The legend names every part too. */
const SHADE: Record<ContextKind, string> = {
  instructions: 'bg-neutral-100',
  memory: 'bg-neutral-300',
  tools: 'bg-neutral-400',
  files: 'bg-neutral-500',
  conversation: 'bg-neutral-700',
}

interface Props { api: Api; chats: ChatSummary[]; models: ModelInfo[]; providers: ProviderStatus[]; initialChatId: string | null }

/** Context Usage: how full the model's window is for one chat, and what is filling it. */
export default function ContextView({ api, chats, models, providers, initialChatId }: Props) {
  const [chatId, setChatId] = useState<string | null>(initialChatId && chats.some((c) => c.id === initialChatId) ? initialChatId : chats[0]?.id ?? null)
  const [report, setReport] = useState<ContextReport | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!chatId) return
    let live = true
    api.contextReport(chatId).then((r) => { if (live) { setReport(r); setError(null) } }).catch((e) => live && setError(errorText(e)))
    return () => { live = false }
  }, [api, chatId])

  const company = providers.find((p) => p.id === report?.provider)?.company ?? 'The provider'
  const limit = report ? models.find((m) => m.id === report.model)?.inputLimit ?? null : null
  const pct = report && limit ? Math.min(100, (report.estimated / limit) * 100) : null
  const last = report?.lastUsage
  const lastPct = last && limit ? Math.min(100, (last.prompt / limit) * 100) : null
  const full = (lastPct ?? pct ?? 0) >= 80
  const parts = report?.parts.filter((p) => p.tokens > 0) ?? []
  const sum = Math.max(1, report?.estimated ?? 1)

  return (
    <section aria-label="Context Usage" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-3xl px-6 py-14">
        <h1 className="display text-6xl">Context Usage</h1>
        <p className="mt-5 max-w-lg leading-relaxed text-mute">
          Each time you send a message, Brik sends the model its instructions, the bot's memory, your files and the whole chat so far. The model can only take so much at once. This shows how full that is for a chat.
        </p>

        {chats.length === 0 ? (
          <p className="mt-10 border-t border-line pt-8 text-sm text-neutral-600">Start a chat and its context shows up here.</p>
        ) : (
          <>
            <label htmlFor="context-chat" className="mt-8 block text-sm font-semibold">Chat</label>
            <select id="context-chat" value={chatId ?? ''} onChange={(e) => setChatId(e.target.value)} className="mt-2 w-full max-w-md rounded-md border border-neutral-700 bg-ink px-3 py-2.5 text-sm focus:border-paper focus:outline-none">
              {chats.map((c) => <option key={c.id} value={c.id}>{c.title}</option>)}
            </select>

            {error && <p role="alert" className="mt-6 text-sm">{error}</p>}
            {report && (
              <>
                <div className="mt-10 border-t border-line pt-8">
                  <p className="text-sm text-neutral-300">{report.botName} · {report.model}{report.studio ? ' · Brik Studio' : ''} · {report.messages === 1 ? '1 message' : `${report.messages} messages`}</p>
                  <p className="mt-4 text-4xl font-semibold tracking-tight">
                    {pct === null ? `~${formatTokens(report.estimated)} tokens` : pct < 0.1 ? 'Under 0.1% full' : `${pct.toFixed(pct < 10 ? 1 : 0)}% full`}
                  </p>
                  <p className="mt-2 text-sm text-mute">
                    About {n(report.estimated)} tokens in the next request{limit ? <> of the {n(limit)} this model accepts.</> : <>. {company} didn't say how many this model accepts.</>}
                  </p>

                  <div role="img" aria-label={`Next request: ${parts.map((p) => `${p.label} ${n(p.tokens)}`).join(', ')}`} className="mt-6 flex h-3 overflow-hidden rounded-full bg-surface">
                    {parts.map((p) => <div key={p.kind} title={`${p.label}: ${n(p.tokens)} tokens`} className={SHADE[p.kind]} style={{ width: `${(p.tokens / (limit ?? sum)) * 100}%`, minWidth: 2 }} />)}
                  </div>

                  {full && <p role="status" className="mt-4 border-l-2 border-paper pl-3 text-sm leading-relaxed">This chat is nearly full. Start a new chat, or remove files you no longer need, so the model keeps seeing everything.</p>}
                </div>

                <table className="mt-8 w-full text-sm">
                  <caption className="sr-only">What the next request is made of</caption>
                  <thead>
                    <tr className="border-b border-line text-left text-xs text-mute"><th className="py-2 font-normal">Part</th><th className="py-2 text-right font-normal">Tokens</th><th className="py-2 text-right font-normal">Share</th></tr>
                  </thead>
                  <tbody>
                    {report.parts.map((p) => (
                      <tr key={p.kind} className="border-b border-line">
                        <td className="py-3"><span aria-hidden className={`mr-2.5 inline-block size-2.5 rounded-sm align-middle ${SHADE[p.kind]}`} />{p.label}</td>
                        <td className="py-3 text-right tabular-nums">{n(p.tokens)}</td>
                        <td className="py-3 text-right tabular-nums text-neutral-400">{Math.round((p.tokens / sum) * 100)}%</td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                {report.files.length > 0 && (
                  <div className="mt-8">
                    <h2 className="text-sm font-semibold">Files</h2>
                    <ul className="mt-2">
                      {report.files.map((f, i) => (
                        <li key={`${f.name}-${i}`} className="flex items-baseline justify-between gap-4 border-b border-line py-2.5 text-sm">
                          <span className="min-w-0 truncate" title={f.name}>{f.name}</span>
                          <span className="shrink-0 tabular-nums text-neutral-300">{f.rough ? '~' : ''}{n(f.tokens)}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}

                <div className="mt-8">
                  <h2 className="text-sm font-semibold">Last request</h2>
                  {last ? (
                    <p className="mt-2 text-sm leading-relaxed text-neutral-300">
                      {company} counted {n(last.prompt)} tokens going in{lastPct !== null ? ` (${lastPct < 0.1 ? 'under 0.1' : lastPct.toFixed(lastPct < 10 ? 1 : 0)}% of the window)` : ''}, {n(last.output)} coming out and {n(last.thoughts)} of thinking. This count is exact.
                    </p>
                  ) : (
                    <p className="mt-2 text-sm text-neutral-600">No reply in this chat yet, so there is no count from {company}.</p>
                  )}
                </div>

                <p className="mt-8 max-w-lg text-xs leading-relaxed text-mute">
                  The parts above are estimates at about four characters to a token. Images and PDFs, marked with ~, are rough because the provider counts them by size. The provider's own count of the last request, above, is exact.
                </p>
              </>
            )}
          </>
        )}
      </div>
    </section>
  )
}
