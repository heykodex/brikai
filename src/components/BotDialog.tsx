import { ImagePlus, X } from 'lucide-react'
import { useEffect, useRef, useState, type FormEvent } from 'react'
import type { Bot, BotInput } from '../api/types'
import { errorText, imageToAvatar } from '../util'
import Avatar from './Avatar'

interface Props {
  /** The bot being edited, or null to make a new one. */
  bot: Bot | null
  onSave: (input: BotInput) => Promise<void>
  onDelete?: () => Promise<void>
  onClose: () => void
}

export default function BotDialog({ bot, onSave, onDelete, onClose }: Props) {
  const [name, setName] = useState(bot?.name ?? '')
  const [speciality, setSpeciality] = useState(bot?.speciality ?? '')
  const [image, setImage] = useState<string | null>(bot?.image ?? null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [confirm, setConfirm] = useState(false)
  const file = useRef<HTMLInputElement>(null)
  const builtin = bot?.builtin ?? false

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  const pick = async (f: File | undefined) => {
    if (!f) return
    setError(null)
    try { setImage(await imageToAvatar(f)) } catch (e) { setError(errorText(e)) }
  }

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try { await onSave({ name, speciality, image }) } catch (err) { setError(errorText(err)); setBusy(false) }
  }

  const input = 'mt-2 w-full rounded-md border border-neutral-700 bg-transparent px-3 py-2.5 text-sm placeholder:text-neutral-600 focus:border-paper focus:outline-none disabled:text-neutral-500'

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/80 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <form role="dialog" aria-modal="true" aria-labelledby="bot-title" onSubmit={submit} className="fade-in max-h-full w-full max-w-lg overflow-y-auto rounded-lg border border-neutral-700 bg-ink p-6 shadow-[0_40px_80px_-20px_#000]">
        <div className="flex items-center justify-between">
          <h2 id="bot-title" className="text-lg font-semibold tracking-tight">{bot ? `Edit ${bot.name}` : 'Make a bot'}</h2>
          <button type="button" onClick={onClose} aria-label="Close" className="text-mute hover:text-paper"><X size={18} /></button>
        </div>

        <div className="mt-6 flex items-center gap-4">
          <Avatar bot={{ name: name || '?', image: image ?? undefined }} size={64} />
          <div className="flex gap-2 text-sm">
            <button type="button" onClick={() => file.current?.click()} className="btn btn-ghost !h-9 text-sm"><ImagePlus size={14} /> {image ? 'Change picture' : 'Add a picture'}</button>
            {image && <button type="button" onClick={() => setImage(null)} className="btn btn-ghost !h-9 text-sm">Remove</button>}
          </div>
          <input ref={file} type="file" accept="image/png,image/jpeg,image/webp" aria-label="Bot picture" className="hidden" onChange={(e) => { pick(e.target.files?.[0]); e.target.value = '' }} />
        </div>

        <label htmlFor="bot-name" className="mt-6 block text-sm font-semibold">Name</label>
        <input id="bot-name" value={name} onChange={(e) => setName(e.target.value)} maxLength={30} disabled={builtin} placeholder="For example: Pixel" className={input} />

        <label htmlFor="bot-speciality" className="mt-5 block text-sm font-semibold">Speciality</label>
        <textarea id="bot-speciality" value={speciality} onChange={(e) => setSpeciality(e.target.value)} maxLength={1500} rows={4} disabled={builtin} placeholder="What is this bot for? Leave it empty and it does everything." className={`${input} resize-none leading-relaxed`} />
        {builtin ? (
          <p className="mt-2 text-xs leading-relaxed text-mute">Kodex does everything and keeps its name. You can change its picture.</p>
        ) : (
          <p className="mt-2 text-xs leading-relaxed text-mute">A bot with a speciality focuses on it and says so when you ask for something else.</p>
        )}

        {error && <p role="alert" className="mt-4 text-sm">{error}</p>}

        {confirm && onDelete ? (
          <div className="mt-6 rounded-md border border-neutral-700 p-4">
            <p className="text-sm leading-relaxed">Delete {bot?.name}? Its memory is deleted. Its chats are kept and move to Kodex.</p>
            <div className="mt-4 flex gap-2">
              <button type="button" disabled={busy} onClick={async () => { setBusy(true); try { await onDelete() } catch (e) { setError(errorText(e)); setBusy(false); setConfirm(false) } }} className="btn btn-solid !h-9 text-sm">Delete bot</button>
              <button type="button" onClick={() => setConfirm(false)} className="btn btn-ghost !h-9 text-sm">Cancel</button>
            </div>
          </div>
        ) : (
          <div className="mt-6 flex items-center justify-between gap-2">
            <div>{bot && !builtin && onDelete && <button type="button" onClick={() => setConfirm(true)} className="btn btn-ghost !h-9 text-sm">Delete</button>}</div>
            <div className="flex gap-2">
              <button type="button" onClick={onClose} className="btn btn-ghost !h-9 text-sm">Cancel</button>
              <button type="submit" disabled={busy || (!builtin && !name.trim())} className="btn btn-solid !h-9 text-sm">{bot ? 'Save' : 'Make bot'}</button>
            </div>
          </div>
        )}
      </form>
    </div>
  )
}
