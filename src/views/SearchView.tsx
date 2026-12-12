import { useEffect, useState } from 'react'
import type { Api, SearchHit } from '../api/types'

export default function SearchView({ api, onOpen }: { api: Api; onOpen: (id: string) => void }) {
  const [q, setQ] = useState('')
  const [hits, setHits] = useState<SearchHit[]>([])

  useEffect(() => {
    let live = true
    const t = window.setTimeout(() => { api.searchChats(q).then((h) => live && setHits(h)).catch(() => live && setHits([])) }, 120)
    return () => { live = false; window.clearTimeout(t) }
  }, [q, api])

  return (
    <section aria-label="Search" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-2xl px-6 py-14">
        <h1 className="display text-6xl">Search</h1>
        <label htmlFor="search" className="sr-only">Search your chats</label>
        <input id="search" autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search your chats" className="mt-8 w-full rounded-md border border-neutral-700 bg-transparent px-4 py-2.5 text-sm placeholder:text-neutral-600 focus:border-paper focus:outline-none" />
        <ul className="mt-6 border-t border-line">
          {hits.map((h) => (
            <li key={h.chatId} className="border-b border-line">
              <button type="button" onClick={() => onOpen(h.chatId)} className="block w-full py-3.5 text-left hover:bg-surface/60">
                <span className="block text-sm font-semibold">{h.title}</span>
                {h.snippet && <span className="mt-1 block text-xs leading-relaxed text-mute [overflow-wrap:anywhere]">{h.snippet}</span>}
              </button>
            </li>
          ))}
        </ul>
        {q.trim() && hits.length === 0 && <p className="mt-6 text-sm text-neutral-600">No chats match that.</p>}
      </div>
    </section>
  )
}
