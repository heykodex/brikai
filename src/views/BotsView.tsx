import { Plus } from 'lucide-react'
import { useState } from 'react'
import type { Bot, BotInput, ChatSummary } from '../api/types'
import Avatar from '../components/Avatar'
import BotDialog from '../components/BotDialog'

interface Props {
  bots: Bot[]
  chats: ChatSummary[]
  /** Chats that are answering right now. */
  running: Set<string>
  activeId: string
  onChat: (bot: Bot) => void
  onMemory: (bot: Bot) => void
  onCreate: (input: BotInput) => Promise<void>
  onUpdate: (id: string, input: BotInput) => Promise<void>
  onDelete: (id: string) => Promise<void>
}

export default function BotsView({ bots, chats, running, activeId, onChat, onMemory, onCreate, onUpdate, onDelete }: Props) {
  const [editing, setEditing] = useState<Bot | 'new' | null>(null)
  const busyCount = (id: string) => chats.filter((c) => c.botId === id && running.has(c.id)).length
  const chatCount = (id: string) => chats.filter((c) => c.botId === id).length
  const working = bots.filter((b) => busyCount(b.id) > 0).length

  return (
    <section aria-label="Bots" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-2xl px-6 py-14">
        <div className="flex items-start justify-between gap-4">
          <h1 className="display text-6xl">Bots</h1>
          <button type="button" onClick={() => setEditing('new')} className="btn btn-solid mt-2 !h-9 shrink-0 text-sm"><Plus size={14} /> Make a bot</button>
        </div>
        <p className="mt-5 max-w-lg leading-relaxed text-mute">
          A bot is a helper with its own name, picture, memory and speciality. Give each one a different job, and they can all work at the same time. Bots are separate from the agent that edits your game in Brik Studio.
        </p>
        {working > 0 && <p role="status" className="mt-4 text-sm text-neutral-300">{working === 1 ? '1 bot is working now.' : `${working} bots are working now.`}</p>}

        <ul className="mt-8 border-t border-line">
          {bots.map((b) => {
            const busy = busyCount(b.id)
            return (
              <li key={b.id} aria-label={b.name} className="flex items-start gap-4 border-b border-line py-5">
                <Avatar bot={b} size={44} />
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <h2 className="text-base font-semibold">{b.name}</h2>
                    {b.id === activeId && <span className="rounded border border-neutral-700 px-1.5 py-0.5 text-[11px] text-neutral-300">Selected</span>}
                    {busy > 0 && <span className="flex items-center gap-1.5 text-xs text-neutral-300"><span aria-hidden className="size-1.5 rounded-full bg-paper" />Working</span>}
                  </div>
                  <p className="mt-1.5 text-sm leading-relaxed text-neutral-300 [overflow-wrap:anywhere]">{b.speciality || 'Does everything.'}</p>
                  <p className="mt-1.5 text-xs text-mute">{chatCount(b.id) === 1 ? '1 chat' : `${chatCount(b.id)} chats`}</p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <button type="button" onClick={() => onChat(b)} aria-label={`New chat with ${b.name}`} className="btn btn-solid !h-8 !px-3 text-xs">New chat</button>
                    <button type="button" onClick={() => onMemory(b)} aria-label={`${b.name}'s memory`} className="btn btn-ghost !h-8 !px-3 text-xs">Memory</button>
                    <button type="button" onClick={() => setEditing(b)} aria-label={`Edit ${b.name}`} className="btn btn-ghost !h-8 !px-3 text-xs">Edit</button>
                  </div>
                </div>
              </li>
            )
          })}
        </ul>
      </div>

      {editing && (
        <BotDialog
          bot={editing === 'new' ? null : editing}
          onClose={() => setEditing(null)}
          onSave={async (input) => { if (editing === 'new') await onCreate(input); else await onUpdate(editing.id, input); setEditing(null) }}
          onDelete={editing === 'new' ? undefined : async () => { await onDelete(editing.id); setEditing(null) }}
        />
      )}
    </section>
  )
}
