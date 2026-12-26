import { Eye, EyeOff, LoaderCircle } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import type { ProviderStatus } from '../api/types'

interface Props {
  provider: ProviderStatus
  onSubmit: (key: string) => Promise<void>
  onCancel?: () => void
  /** The text on the button. */
  submitLabel?: string
  autoFocus?: boolean
}

/** One place to paste a key. The label, hint and link follow the provider. */
export default function ProviderKeyForm({ provider, onSubmit, onCancel, submitLabel = 'Connect', autoFocus }: Props) {
  const [key, setKey] = useState('')
  const [show, setShow] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const id = `key-${provider.id}`

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      await onSubmit(key)
      setKey('')
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Something went wrong.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <form onSubmit={submit}>
      <label htmlFor={id} className="text-xs text-mute">{provider.name} API key</label>
      <div className="relative mt-2">
        <input
          id={id}
          type={show ? 'text' : 'password'}
          value={key}
          onChange={(e) => setKey(e.target.value)}
          autoComplete="off"
          spellCheck={false}
          autoFocus={autoFocus}
          placeholder={`Paste your key, like ${provider.keyHint}`}
          className="w-full rounded-md border border-neutral-700 bg-transparent py-3 pl-4 pr-12 font-mono text-sm placeholder:font-sans placeholder:text-neutral-600 focus:border-paper focus:outline-none"
        />
        <button type="button" onClick={() => setShow(!show)} className="absolute inset-y-0 right-0 grid w-12 place-items-center text-mute hover:text-paper" aria-label={show ? 'Hide key' : 'Show key'}>
          {show ? <EyeOff size={16} /> : <Eye size={16} />}
        </button>
      </div>
      <p className="mt-2 text-xs text-mute">
        Create one at <a href={provider.keyUrl} target="_blank" rel="noreferrer" className="underline underline-offset-2 hover:text-paper">{provider.keyUrl.replace('https://', '')}</a>
      </p>
      {error && <p role="alert" className="mt-3 text-sm text-paper [overflow-wrap:anywhere]">{error}</p>}
      <div className="mt-5 flex gap-2">
        <button type="submit" disabled={busy || !key.trim()} className="btn btn-solid flex-1">
          {busy ? <><LoaderCircle size={16} className="animate-spin" /> Checking with {provider.company}</> : submitLabel}
        </button>
        {onCancel && <button type="button" onClick={onCancel} className="btn btn-ghost">Cancel</button>}
      </div>
    </form>
  )
}
