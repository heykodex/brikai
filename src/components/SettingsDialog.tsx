import { X } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { Api, KeyStorage } from '../api/types'
import KeyNotice from './KeyNotice'

export default function SettingsDialog({ api, onClose, onReset }: { api: Api; onClose: () => void; onReset: () => Promise<void> }) {
  const [dir, setDir] = useState('')
  const [storage, setStorage] = useState<KeyStorage | null>(null)
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState(false)

  useEffect(() => { api.keyStorage().then(setStorage).catch(() => setStorage(null)) }, [api])
  useEffect(() => { api.dataDir().then(setDir).catch(() => setDir('')) }, [api])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/80 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-modal="true" aria-labelledby="settings-title" className="fade-in max-h-full w-full max-w-lg overflow-y-auto rounded-lg border border-neutral-700 bg-ink p-6 shadow-[0_40px_80px_-20px_#000]">
        <div className="flex items-center justify-between">
          <h2 id="settings-title" className="text-lg font-semibold tracking-tight">Settings</h2>
          <button type="button" onClick={onClose} aria-label="Close settings" className="text-mute hover:text-paper"><X size={18} /></button>
        </div>

        <h3 className="mt-6 text-sm font-semibold">Gemini API key</h3>
        <div className="mt-3"><KeyNotice /></div>
        {storage && storage.kind !== 'none' && (
          <div className="mt-4 rounded-md border border-line px-4 py-3 text-sm leading-relaxed" data-testid="key-storage">
            <p><span className="font-semibold">Stored in:</span> {storage.place}</p>
            {storage.kind === 'file' && (
              <p className="mt-1 text-neutral-300">
                This is a private file, which is less secure than your system's secure store. Anything running as you on this computer could read it.
              </p>
            )}
            {storage.note && <p className="mt-1 text-mute">{storage.note}</p>}
          </div>
        )}
        <div className="mt-5">
          {confirm ? (
            <div className="rounded-md border border-neutral-700 p-4">
              <p className="text-sm leading-relaxed">Remove the key from this computer? You'll need to paste a key again to keep chatting. Your chats and memory stay.</p>
              <div className="mt-4 flex gap-2">
                <button type="button" disabled={busy} onClick={async () => { setBusy(true); await onReset() }} className="btn btn-solid !h-9 text-sm">Reset key</button>
                <button type="button" onClick={() => setConfirm(false)} className="btn btn-ghost !h-9 text-sm">Cancel</button>
              </div>
            </div>
          ) : (
            <button type="button" onClick={() => setConfirm(true)} className="btn btn-ghost !h-9 text-sm">Reset API key</button>
          )}
        </div>

        <h3 className="mt-8 text-sm font-semibold">Where your data lives</h3>
        <p className="mt-2 text-sm leading-relaxed text-mute">Chats, files, memory and your key are stored only in this folder on your computer.</p>
        {dir && <p className="mt-2 rounded border border-line bg-[#080808] px-3 py-2 font-mono text-xs text-neutral-300 [overflow-wrap:anywhere]">{dir}</p>}
      </div>
    </div>
  )
}
