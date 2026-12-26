import { ArrowUp, ChevronDown, FileCode2, Image as ImageIcon, Paperclip, Square, X } from 'lucide-react'
import { useRef, useState, type KeyboardEvent } from 'react'
import type { Effort, FileInfo, ModelInfo, ProviderId, ProviderStatus } from '../api/types'

const accept = '.lua,.luau,.txt,.md,.json,.toml,.yaml,.yml,.csv,.xml,.html,.css,.js,.ts,.tsx,.jsx,.py,.rs,.cfg,.ini,.log,image/*,application/pdf'

interface Props {
  files: FileInfo[]
  /** Providers that have a key, to choose between. */
  providers: ProviderStatus[]
  provider: ProviderId
  models: ModelInfo[]
  model: string
  effort: Effort
  sending: boolean
  onSend: (text: string) => void
  onStop: () => void
  onAttach: (files: File[]) => void
  onRemoveFile: (id: string) => void
  onProvider: (p: ProviderId) => void
  onModel: (m: string) => void
  onEffort: (e: Effort) => void
}

const efforts: { value: Effort; label: string }[] = [
  { value: 'low', label: 'Low effort' },
  { value: 'medium', label: 'Medium effort' },
  { value: 'high', label: 'High effort' },
]

function Select({ label, value, onChange, children }: { label: string; value: string; onChange: (v: string) => void; children: React.ReactNode }) {
  return (
    <label className="relative flex min-w-0 items-center">
      <span className="sr-only">{label}</span>
      <select value={value} onChange={(e) => onChange(e.target.value)} className="max-w-48 cursor-pointer appearance-none truncate rounded bg-transparent py-1.5 pl-2 pr-6 text-xs text-neutral-300 hover:text-paper">
        {children}
      </select>
      <ChevronDown size={12} aria-hidden className="pointer-events-none absolute right-1.5 text-mute" />
    </label>
  )
}

export default function Composer({ files, providers, provider, models, model, effort, sending, onSend, onStop, onAttach, onRemoveFile, onProvider, onModel, onEffort }: Props) {
  const [text, setText] = useState('')
  const area = useRef<HTMLTextAreaElement>(null)
  const picker = useRef<HTMLInputElement>(null)

  const submit = () => {
    const t = text.trim()
    if (!t || sending) return
    onSend(t)
    setText('')
    if (area.current) area.current.style.height = ''
  }
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault()
      submit()
    }
  }
  const current = providers.find((p) => p.id === provider)
  const options = models.some((m) => m.id === model) ? models : [{ id: model, name: model }, ...models]

  return (
    <div className="rounded-md border border-neutral-800 p-2.5 focus-within:border-neutral-600">
      {files.length > 0 && (
        <ul className="mb-2 flex flex-wrap gap-1.5" aria-label="Files in this chat">
          {files.map((f) => (
            <li key={f.id} className="flex max-w-56 items-center gap-1.5 rounded border border-neutral-800 py-1 pl-2 pr-1 text-xs text-neutral-300">
              {f.mime.startsWith('image/') ? <ImageIcon size={12} className="shrink-0" /> : <FileCode2 size={12} className="shrink-0" />}
              <span className="truncate">{f.name}</span>
              <button type="button" onClick={() => onRemoveFile(f.id)} aria-label={`Remove ${f.name}`} className="rounded p-0.5 text-mute hover:text-paper"><X size={12} /></button>
            </li>
          ))}
        </ul>
      )}
      <textarea
        ref={area}
        value={text}
        rows={1}
        aria-label="Message"
        placeholder="Describe what to build or fix"
        onChange={(e) => {
          setText(e.target.value)
          e.target.style.height = 'auto'
          e.target.style.height = `${Math.min(e.target.scrollHeight, 220)}px`
        }}
        onKeyDown={onKey}
        className="block max-h-56 w-full resize-none bg-transparent px-1 py-1 text-sm leading-relaxed placeholder:text-mute focus:outline-none"
      />
      <div className="mt-2 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1">
          <input
            ref={picker}
            type="file"
            multiple
            accept={accept}
            hidden
            data-testid="file-input"
            onChange={(e) => {
              if (e.target.files?.length) onAttach([...e.target.files])
              e.target.value = ''
            }}
          />
          <button type="button" onClick={() => picker.current?.click()} aria-label="Add files" title="Add files" className="grid size-7 place-items-center rounded text-neutral-300 hover:text-paper">
            <Paperclip size={14} />
          </button>
          {providers.length > 1 && (
            <Select label="Provider" value={provider} onChange={(v) => onProvider(v as ProviderId)}>
              {providers.map((p) => <option key={p.id} value={p.id} className="bg-surface">{p.name}</option>)}
            </Select>
          )}
          <Select label="Model" value={model} onChange={onModel}>
            {options.map((m) => <option key={m.id} value={m.id} className="bg-surface">{m.name}</option>)}
          </Select>
          {(current?.effort ?? true) && (
            <Select label="Effort" value={effort} onChange={(v) => onEffort(v as Effort)}>
              {efforts.map((e) => <option key={e.value} value={e.value} className="bg-surface">{e.label}</option>)}
            </Select>
          )}
        </div>
        {sending ? (
          <button type="button" onClick={onStop} aria-label="Stop" className="grid size-7 shrink-0 place-items-center rounded bg-paper text-ink hover:bg-neutral-300">
            <Square size={11} fill="currentColor" />
          </button>
        ) : (
          <button type="button" onClick={submit} disabled={!text.trim()} aria-label="Send" className="grid size-7 shrink-0 place-items-center rounded bg-paper text-ink hover:bg-neutral-300 disabled:bg-neutral-800 disabled:text-neutral-500">
            <ArrowUp size={15} />
          </button>
        )}
      </div>
    </div>
  )
}
