import { Trash2 } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import type { Bot, MemoryItem } from '../api/types'
import Avatar from '../components/Avatar'

interface Props { bot: Bot; items: MemoryItem[]; onAdd: (text: string) => Promise<void>; onDelete: (id: string) => void }

export default function MemoryView({ bot, items, onAdd, onDelete }: Props) {
  const [text, setText] = useState('')
  const [error, setError] = useState<string | null>(null)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError(null)
    try {
      await onAdd(text)
      setText('')
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Something went wrong.')
    }
  }

  return (
    <section aria-label="Memory" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-2xl px-6 py-14">
        <h1 className="display text-6xl">Memory</h1>
        <p className="mt-5 flex items-center gap-2 text-sm text-neutral-300"><Avatar bot={bot} size={20} /> {bot.name}'s memory</p>
        <p className="mt-3 max-w-lg leading-relaxed text-mute">
          Notes {bot.name} keeps across all of its chats. Other bots can't see them. They are saved on this computer and sent to the AI model with each message so it can use them. You can also save a message from any chat with the bookmark button.
        </p>
        <form onSubmit={submit} className="mt-8 flex gap-2">
          <label htmlFor="memory-text" className="sr-only">New memory</label>
          <input id="memory-text" value={text} onChange={(e) => setText(e.target.value)} maxLength={500} placeholder="For example: I write strict-typed Luau" className="min-w-0 flex-1 rounded-md border border-neutral-700 bg-transparent px-4 py-2.5 text-sm placeholder:text-neutral-600 focus:border-paper focus:outline-none" />
          <button type="submit" disabled={!text.trim()} className="btn btn-solid !h-auto px-5 text-sm">Save</button>
        </form>
        {error && <p role="alert" className="mt-2 text-sm">{error}</p>}
        {items.length === 0 ? (
          <p className="mt-10 text-sm text-neutral-600">Nothing saved yet.</p>
        ) : (
          <ul className="mt-8 border-t border-line">
            {items.map((m) => (
              <li key={m.id} className="flex items-start justify-between gap-4 border-b border-line py-3.5 text-sm">
                <span className="leading-relaxed text-neutral-200 [overflow-wrap:anywhere]">{m.text}</span>
                <button type="button" onClick={() => onDelete(m.id)} aria-label={`Delete memory: ${m.text}`} className="mt-0.5 shrink-0 text-mute hover:text-paper"><Trash2 size={14} /></button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  )
}
