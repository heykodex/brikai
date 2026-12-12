import { Eye, EyeOff, LoaderCircle } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import KeyNotice from '../components/KeyNotice'
import Logo from '../components/Logo'

export default function KeySetup({ onSubmit, preview }: { onSubmit: (key: string) => Promise<void>; preview: boolean }) {
  const [key, setKey] = useState('')
  const [show, setShow] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      await onSubmit(key)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Something went wrong.')
      setBusy(false)
    }
  }

  return (
    <main className="flex h-full overflow-y-auto">
      <div className="m-auto w-full max-w-md px-6 py-12">
        <div className="flex items-center gap-3 font-semibold tracking-tight">
          <Logo className="size-9" /> Brik AI
        </div>
        <h1 className="display mt-10 text-5xl">Add your Gemini API key.</h1>
        <p className="mt-5 leading-relaxed text-mute">
          Brik AI is free. It runs on your own Google Gemini key, so you pay Google directly for what you use. You can create a key in Google AI Studio at aistudio.google.com/apikey.
        </p>

        <form onSubmit={submit} className="mt-8">
          <label htmlFor="key" className="text-xs text-mute">Gemini API key</label>
          <div className="relative mt-2">
            <input
              id="key"
              type={show ? 'text' : 'password'}
              value={key}
              onChange={(e) => setKey(e.target.value)}
              autoComplete="off"
              spellCheck={false}
              placeholder="Paste your key"
              className="w-full rounded-md border border-neutral-700 bg-transparent py-3 pl-4 pr-12 font-mono text-sm placeholder:font-sans placeholder:text-neutral-600 focus:border-paper focus:outline-none"
            />
            <button type="button" onClick={() => setShow(!show)} className="absolute inset-y-0 right-0 grid w-12 place-items-center text-mute hover:text-paper" aria-label={show ? 'Hide key' : 'Show key'}>
              {show ? <EyeOff size={16} /> : <Eye size={16} />}
            </button>
          </div>
          {error && <p role="alert" className="mt-3 text-sm text-paper [overflow-wrap:anywhere]">{error}</p>}
          <button type="submit" disabled={busy || !key.trim()} className="btn btn-solid mt-5 w-full">
            {busy ? <><LoaderCircle size={16} className="animate-spin" /> Checking with Google</> : 'Connect'}
          </button>
        </form>

        <div className="mt-10"><KeyNotice /></div>
        {preview && <p className="mt-8 text-xs text-neutral-600">Preview build: no backend, nothing is saved or sent anywhere.</p>}
      </div>
    </main>
  )
}
