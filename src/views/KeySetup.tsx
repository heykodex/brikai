import { Check } from 'lucide-react'
import { useState } from 'react'
import type { ProviderId, ProviderStatus } from '../api/types'
import KeyNotice from '../components/KeyNotice'
import Logo from '../components/Logo'
import ProviderKeyForm from '../components/ProviderKeyForm'

interface Props {
  providers: ProviderStatus[]
  onSubmit: (provider: ProviderId, key: string) => Promise<void>
  preview: boolean
}

export default function KeySetup({ providers, onSubmit, preview }: Props) {
  const [picked, setPicked] = useState<ProviderId>(providers[0]?.id ?? 'gemini')
  const provider = providers.find((p) => p.id === picked) ?? providers[0]

  return (
    <main className="flex h-full overflow-y-auto">
      <div className="m-auto w-full max-w-xl px-6 py-12">
        <div className="flex items-center gap-3 font-semibold tracking-tight">
          <Logo className="size-9" /> Brik AI
        </div>
        <h1 className="display mt-10 text-5xl">Add your API key.</h1>
        <p className="mt-5 max-w-lg leading-relaxed text-mute">
          Brik AI is free. It runs on your own key, so you pay the AI company directly for what you use. Pick who to start with. You can add more later and switch in any chat.
        </p>

        <div role="radiogroup" aria-label="Provider" className="mt-8 grid grid-cols-2 gap-2 sm:grid-cols-3">
          {providers.map((p) => {
            const on = p.id === picked
            return (
              <button
                key={p.id}
                type="button"
                role="radio"
                aria-checked={on}
                onClick={() => setPicked(p.id)}
                className={`flex items-center justify-between gap-2 rounded-md border px-3.5 py-3 text-left text-sm transition-colors ${on ? 'border-paper bg-surface' : 'border-neutral-800 text-neutral-300 hover:border-neutral-600'}`}
              >
                <span className="min-w-0">
                  <span className="block truncate font-medium">{p.name}</span>
                  <span className="mt-0.5 block truncate text-xs text-mute">{p.company}</span>
                </span>
                {on && <Check size={15} aria-hidden className="shrink-0" />}
              </button>
            )
          })}
        </div>

        {provider && (
          <div className="mt-8" key={provider.id}>
            <ProviderKeyForm provider={provider} onSubmit={(key) => onSubmit(provider.id, key)} />
          </div>
        )}

        <div className="mt-10"><KeyNotice company={provider?.company} /></div>
        {preview && <p className="mt-8 text-xs text-neutral-600">Preview build: no backend, nothing is saved or sent anywhere.</p>}
      </div>
    </main>
  )
}
