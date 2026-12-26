import { X } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { Api, ProviderId, ProviderStatus } from '../api/types'
import KeyNotice from './KeyNotice'
import ProviderKeyForm from './ProviderKeyForm'

interface Props {
  api: Api
  onClose: () => void
  /** Called after a key was added, replaced or removed, so the app can refresh what it shows. */
  onKeysChanged: (provider: ProviderId, change: 'saved' | 'removed') => Promise<void>
}

export default function SettingsDialog({ api, onClose, onKeysChanged }: Props) {
  const [dir, setDir] = useState('')
  const [list, setList] = useState<ProviderStatus[]>([])
  const [editing, setEditing] = useState<ProviderId | null>(null)
  const [removing, setRemoving] = useState<ProviderId | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const load = () => api.providers().then(setList).catch(() => setList([]))
  useEffect(() => { load() }, [api]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { api.dataDir().then(setDir).catch(() => setDir('')) }, [api])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  const save = async (p: ProviderStatus, key: string) => {
    await api.saveKey(p.id, key)
    setEditing(null)
    await load()
    await onKeysChanged(p.id, 'saved')
  }

  const remove = async (p: ProviderStatus) => {
    setBusy(true)
    setError(null)
    try {
      await api.resetKey(p.id)
      setRemoving(null)
      await load()
      await onKeysChanged(p.id, 'removed')
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Something went wrong.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/80 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-modal="true" aria-labelledby="settings-title" className="fade-in max-h-full w-full max-w-lg overflow-y-auto rounded-lg border border-neutral-700 bg-ink p-6 shadow-[0_40px_80px_-20px_#000]">
        <div className="flex items-center justify-between">
          <h2 id="settings-title" className="text-lg font-semibold tracking-tight">Settings</h2>
          <button type="button" onClick={onClose} aria-label="Close settings" className="text-mute hover:text-paper"><X size={18} /></button>
        </div>

        <h3 className="mt-6 text-sm font-semibold">API keys</h3>
        <div className="mt-3"><KeyNotice /></div>
        {error && <p role="alert" className="mt-4 text-sm [overflow-wrap:anywhere]">{error}</p>}

        <ul className="mt-5 divide-y divide-line rounded-md border border-line" aria-label="Providers">
          {list.map((p) => (
            <li key={p.id} className="px-4 py-3.5" data-testid={`provider-${p.id}`}>
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0">
                  <p className="truncate text-sm font-medium">{p.name}</p>
                  <p className="mt-0.5 text-xs text-mute">{p.hasKey ? 'Connected' : 'Not connected'}</p>
                </div>
                {editing !== p.id && removing !== p.id && (
                  <div className="flex shrink-0 gap-2">
                    <button type="button" onClick={() => { setEditing(p.id); setRemoving(null) }} aria-label={p.hasKey ? `Replace ${p.name} key` : `Add ${p.name} key`} className="btn btn-ghost !h-8 !px-3 text-xs">
                      {p.hasKey ? 'Replace' : 'Add key'}
                    </button>
                    {p.hasKey && (
                      <button type="button" onClick={() => { setRemoving(p.id); setEditing(null) }} aria-label={`Reset ${p.name} key`} className="btn btn-ghost !h-8 !px-3 text-xs">Reset</button>
                    )}
                  </div>
                )}
              </div>

              {p.hasKey && p.storage.kind !== 'none' && (
                <div className="mt-3 text-xs leading-relaxed text-neutral-400" data-testid={`key-storage-${p.id}`}>
                  <p><span className="font-semibold text-neutral-300">Stored in:</span> {p.storage.place}</p>
                  {p.storage.kind === 'file' && (
                    <p className="mt-1">This is a private file, which is less secure than your system's secure store. Anything running as you on this computer could read it.</p>
                  )}
                  {p.storage.note && <p className="mt-1 text-mute">{p.storage.note}</p>}
                </div>
              )}

              {editing === p.id && (
                <div className="mt-4">
                  <ProviderKeyForm provider={p} autoFocus submitLabel={p.hasKey ? 'Replace key' : 'Connect'} onSubmit={(key) => save(p, key)} onCancel={() => setEditing(null)} />
                </div>
              )}

              {removing === p.id && (
                <div className="mt-4 rounded-md border border-neutral-700 p-4">
                  <p className="text-sm leading-relaxed">Remove the {p.name} key from this computer? You'll need to paste a key again to use {p.company}'s models. Your chats and memory stay.</p>
                  <div className="mt-4 flex gap-2">
                    <button type="button" disabled={busy} onClick={() => remove(p)} className="btn btn-solid !h-9 text-sm">Remove key</button>
                    <button type="button" onClick={() => setRemoving(null)} className="btn btn-ghost !h-9 text-sm">Cancel</button>
                  </div>
                </div>
              )}
            </li>
          ))}
        </ul>

        <h3 className="mt-8 text-sm font-semibold">Where your data lives</h3>
        <p className="mt-2 text-sm leading-relaxed text-mute">Chats, files, memory and your keys are stored only on your computer.</p>
        {dir && <p className="mt-2 rounded border border-line bg-[#080808] px-3 py-2 font-mono text-xs text-neutral-300 [overflow-wrap:anywhere]">{dir}</p>}
      </div>
    </div>
  )
}
