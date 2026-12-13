import { BookMarked, Box, Plus, Search, Settings, Trash2 } from 'lucide-react'
import type { ReactNode } from 'react'
import type { BridgeSnapshot, ChatSummary } from '../api/types'
import Logo from './Logo'

export type View = 'chat' | 'search' | 'memory' | 'studio'

interface Props {
  chats: ChatSummary[]
  activeId: string | null
  view: View
  onNew: () => void
  onOpen: (id: string) => void
  onDelete: (id: string) => void
  onNav: (v: View) => void
  onSettings: () => void
  studio: BridgeSnapshot | null
  onStudioStatus: () => void
}

function Item({ icon, label, active, onClick }: { icon: ReactNode; label: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? 'page' : undefined}
      className={`flex w-full items-center gap-2 rounded px-2 py-1.5 text-left transition-colors ${active ? 'bg-surface text-paper' : 'text-neutral-400 hover:text-paper'}`}
    >
      {icon}
      {label}
    </button>
  )
}

export default function Sidebar({ chats, activeId, view, onNew, onOpen, onDelete, onNav, onSettings, studio, onStudioStatus }: Props) {
  return (
    <aside aria-label="Sidebar" className="flex w-[220px] shrink-0 flex-col border-r border-line p-3 text-xs">
      <div className="mb-4 flex items-center gap-2 text-sm font-semibold">
        <Logo className="size-5" /> Brik AI
      </div>
      <nav aria-label="Main" className="space-y-0.5">
        <Item icon={<Plus size={13} />} label="New chat" active={view === 'chat' && activeId === null} onClick={onNew} />
        <Item icon={<Search size={13} />} label="Search" active={view === 'search'} onClick={() => onNav('search')} />
        <Item icon={<BookMarked size={13} />} label="Memory" active={view === 'memory'} onClick={() => onNav('memory')} />
        <Item icon={<Box size={13} />} label="Brik Studio" active={view === 'studio'} onClick={() => onNav('studio')} />
      </nav>

      <p className="mb-2 mt-5 px-2 text-mute">Recents</p>
      <ul className="-mx-1 min-h-0 flex-1 space-y-0.5 overflow-y-auto px-1">
        {chats.length === 0 && <li className="px-2 py-1 text-neutral-600">Your chats appear here.</li>}
        {chats.map((c) => (
          <li key={c.id} className="group relative">
            <button
              type="button"
              onClick={() => onOpen(c.id)}
              aria-current={view === 'chat' && activeId === c.id ? 'page' : undefined}
              className={`block w-full truncate rounded py-1.5 pl-2 pr-7 text-left transition-colors ${view === 'chat' && activeId === c.id ? 'bg-surface text-paper' : 'text-neutral-400 hover:text-paper'}`}
            >
              {c.studio && <Box size={11} aria-label="Brik Studio chat" className="-mt-0.5 mr-1.5 inline text-mute" />}
              {c.title}
            </button>
            <button
              type="button"
              onClick={() => onDelete(c.id)}
              aria-label={`Delete chat ${c.title}`}
              className="absolute right-1 top-1/2 hidden -translate-y-1/2 rounded p-1 text-mute hover:text-paper focus:block group-hover:block"
            >
              <Trash2 size={12} />
            </button>
          </li>
        ))}
      </ul>

      <div className="mt-3 space-y-0.5 border-t border-line pt-3">
        <button type="button" onClick={onStudioStatus} className="flex w-full items-center gap-2 whitespace-nowrap rounded px-2 py-1.5 text-left text-neutral-400 transition-colors hover:text-paper">
          <span aria-hidden className={`size-2 shrink-0 rounded-full ${studio?.session?.online ? 'bg-paper' : 'border border-neutral-500'}`} />
          Roblox Studio
          <span className="ml-auto text-[11px] text-mute">{studio?.session ? (studio.session.online ? 'Connected' : 'Not responding') : 'Not connected'}</span>
        </button>
        <Item icon={<Settings size={13} />} label="Settings" onClick={onSettings} />
      </div>
    </aside>
  )
}
