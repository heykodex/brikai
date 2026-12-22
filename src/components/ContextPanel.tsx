import { FileCode2, Image as ImageIcon, X } from 'lucide-react'
import type { FileInfo, MemoryItem } from '../api/types'
import { formatSize } from '../util'

interface Props { botName: string; files: FileInfo[]; memory: MemoryItem[]; onRemoveFile: (id: string) => void; onOpenMemory: () => void }

/** The right-hand panel from the landing page's desktop app: what the agent can see. */
export default function ContextPanel({ botName, files, memory, onRemoveFile, onOpenMemory }: Props) {
  return (
    <aside aria-label="Context" className="hidden w-[270px] shrink-0 flex-col border-l border-line text-xs min-[1100px]:flex">
      <div className="flex h-12 items-center border-b border-line px-4 font-semibold">Context</div>
      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        <p className="text-mute">Files in this chat</p>
        {files.length === 0 ? (
          <p className="mt-3 leading-relaxed text-neutral-600">No files yet. Add scripts with the paperclip so Brik can read them.</p>
        ) : (
          <ul className="mt-2 space-y-0.5">
            {files.map((f) => (
              <li key={f.id} className="group flex items-center gap-2 rounded py-1.5 pl-1 pr-1 text-neutral-300 hover:bg-surface">
                {f.mime.startsWith('image/') ? <ImageIcon size={13} className="shrink-0" /> : <FileCode2 size={13} className="shrink-0" />}
                <span className="min-w-0 flex-1 truncate" title={f.name}>{f.name}</span>
                <span className="text-neutral-600 group-hover:hidden">{formatSize(f.size)}</span>
                <button type="button" onClick={() => onRemoveFile(f.id)} aria-label={`Remove ${f.name} from context`} className="hidden rounded p-0.5 text-mute hover:text-paper focus:block group-hover:block"><X size={12} /></button>
              </li>
            ))}
          </ul>
        )}

        <p className="mt-6 text-mute">{botName}'s memory</p>
        <p className="mt-2 leading-relaxed text-neutral-300">
          {memory.length === 0 ? 'Nothing saved yet.' : `${memory.length} saved ${memory.length === 1 ? 'note is' : 'notes are'} sent with every message.`}
        </p>
        <button type="button" onClick={onOpenMemory} className="mt-2 rounded border border-neutral-800 px-2.5 py-1.5 hover:border-neutral-500">Manage memory</button>
      </div>
    </aside>
  )
}
