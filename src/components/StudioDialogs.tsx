import { X } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'
import type { Api, BridgeSnapshot } from '../api/types'
import { duration, useClock } from '../bridge'
import { errorText } from '../util'

function Shell({ title, id, onClose, children, top, wide }: { title: string; id: string; onClose?: () => void; children: ReactNode; top?: boolean; wide?: boolean }) {
  useEffect(() => {
    if (!onClose) return
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])
  return (
    <div className={`fixed inset-0 grid place-items-center bg-black/80 p-4 ${top ? 'z-[60]' : 'z-50'}`} onMouseDown={(e) => onClose && e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-modal="true" aria-labelledby={id} className={`fade-in max-h-full w-full ${wide ? 'max-w-2xl' : 'max-w-md'} overflow-y-auto rounded-lg border border-neutral-700 bg-ink p-6 shadow-[0_40px_80px_-20px_#000]`}>
        <div className="flex items-start justify-between gap-4">
          <h2 id={id} className="text-lg font-semibold tracking-tight">{title}</h2>
          {onClose && <button type="button" onClick={onClose} aria-label="Close" className="text-mute hover:text-paper"><X size={18} /></button>}
        </div>
        {children}
      </div>
    </div>
  )
}

/** Shown when Roblox Studio asks to connect. The code must match the one in Studio. */
export function PairingDialog({ api, snap }: { api: Api; snap: BridgeSnapshot }) {
  const p = snap.pairing!
  const now = useClock(snap)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const left = Math.max(0, Math.ceil((p.expiresMs - now) / 1000))

  const answer = async (approve: boolean) => {
    setBusy(true)
    setError(null)
    try { await api.bridgeResolvePairing(p.id, approve) } catch (e) { setError(errorText(e)) } finally { setBusy(false) }
  }

  return (
    <Shell title="Connect Roblox Studio?" id="pairing-title">
      <p className="mt-3 text-sm leading-relaxed text-neutral-300">
        {p.studio.placeName ? <>Studio is asking to connect from <span className="font-semibold text-paper">{p.studio.placeName}</span>.</> : 'Roblox Studio is asking to connect.'}
      </p>
      <p aria-label={`Pairing code ${p.code.split('').join(' ')}`} className="my-6 text-center font-mono text-5xl font-semibold tracking-[0.35em] pl-[0.35em]">{p.code}</p>
      <p className="text-sm leading-relaxed text-mute">
        Approve only if Brik Connector in Studio shows this same code and you just clicked Connect there. The connection stays on this computer.
      </p>
      {error && <p role="alert" className="mt-4 text-sm text-neutral-300">{error}</p>}
      <p className="mt-4 text-xs text-mute">{left > 0 ? `The code expires in ${left}s.` : 'This code has expired. Click Connect in Studio for a new one.'}</p>
      <div className="mt-5 flex gap-2">
        <button type="button" disabled={busy || left === 0} onClick={() => answer(true)} className="btn btn-solid !h-9 text-sm">Approve</button>
        <button type="button" disabled={busy} onClick={() => answer(false)} className="btn btn-ghost !h-9 text-sm">Deny</button>
      </div>
    </Shell>
  )
}

/** Shown when the agent wants to change something in Studio. Studio shows the same request; either side can answer. */
export function PermissionDialog({ api, snap }: { api: Api; snap: BridgeSnapshot }) {
  const r = snap.permission!
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const answer = async (allow: boolean) => {
    setBusy(true)
    setError(null)
    try {
      if (!(await api.bridgeResolvePermission(r.id, allow))) setError('This request was already answered.')
    } catch (e) { setError(errorText(e)) } finally { setBusy(false) }
  }

  return (
    <Shell title="Allow this change in Roblox Studio?" id="permission-title" top wide={!!r.detail}>
      <p className="mt-3 text-sm leading-relaxed text-neutral-300">{snap.agent.name} wants to {r.kind === 'create' ? 'create' : 'edit'} {r.file ? <span className="font-mono text-paper">{r.file}</span> : 'a script'}.</p>
      {r.summary && <p className="mt-3 text-sm leading-relaxed text-neutral-300">{r.summary}</p>}
      {r.detail && <Diff text={r.detail} />}
      <p className="mt-4 text-xs text-mute">The same request is open in Studio. Answer it in either place.</p>
      {error && <p role="alert" className="mt-3 text-sm text-neutral-300">{error}</p>}
      <div className="mt-5 flex gap-2">
        <button type="button" disabled={busy} onClick={() => answer(true)} className="btn btn-solid !h-9 text-sm">Allow</button>
        <button type="button" disabled={busy} onClick={() => answer(false)} className="btn btn-ghost !h-9 text-sm">Deny</button>
      </div>
    </Shell>
  )
}

/** The change as lines: added lines are bright, removed lines are dimmed and struck through, context is plain. */
function Diff({ text }: { text: string }) {
  return (
    <pre aria-label="Proposed change" className="mt-3 max-h-72 overflow-auto rounded border border-line bg-[#080808] py-2 font-mono text-xs leading-relaxed">
      {text.split('\n').map((line, i) => {
        const mark = line[0]
        const cls = mark === '+' ? 'bg-white/10 text-paper' : mark === '-' ? 'text-mute line-through decoration-neutral-600' : 'text-neutral-400'
        return <div key={i} className={`whitespace-pre px-3 ${cls}`}>{line || ' '}</div>
      })}
    </pre>
  )
}

/** Above the composer in Brik Studio: says whether Studio is reachable, because nothing works without it. */
export function StudioBanner({ snap, onDetails }: { snap: BridgeSnapshot | null; onDetails: () => void }) {
  const s = snap?.session
  return (
    <div className="mb-2 flex items-center justify-between gap-3 rounded-md border border-line px-3 py-2 text-xs">
      <span className="flex min-w-0 items-center gap-2 text-neutral-300">
        <span aria-hidden className={`size-2 shrink-0 rounded-full ${s?.online ? 'bg-paper' : 'border border-neutral-500'}`} />
        <span className="truncate">
          {s ? (s.online ? `Connected to ${s.studio.placeName || 'Roblox Studio'}` : 'Roblox Studio is not responding') : "Roblox Studio isn't connected. Brik can't read or change your game yet."}
        </span>
      </span>
      <button type="button" onClick={onDetails} className="shrink-0 text-mute underline-offset-2 hover:text-paper hover:underline">{s ? 'Details' : 'How to connect'}</button>
    </div>
  )
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-6 border-b border-line py-2 last:border-0">
      <dt className="text-mute">{label}</dt>
      <dd className="min-w-0 text-right [overflow-wrap:anywhere]">{children}</dd>
    </div>
  )
}

/** The connection details, opened from the sidebar. */
export function ConnectionDialog({ api, snap, onClose }: { api: Api; snap: BridgeSnapshot | null; onClose: () => void }) {
  const now = useClock(snap)
  const s = snap?.session ?? null
  return (
    <Shell title="Roblox Studio" id="connection-title" onClose={onClose}>
      {s ? (
        <>
          <dl className="mt-4 text-sm">
            <Row label="Status">{s.online ? 'Connected' : 'Not responding'}</Row>
            <Row label="Connection type">Local, on this computer</Row>
            <Row label="Connected app">Desktop</Row>
            <Row label="Connection ID"><span className="font-mono text-xs">{s.id}</span></Row>
            <Row label="Time elapsed">{duration(now - s.connectedMs)}</Row>
            <Row label="Place">{s.studio.placeName || 'Unsaved place'}</Row>
            <Row label="Studio version">{s.studio.studioVersion || 'Unknown'}</Row>
            <Row label="Plugin version">{s.pluginVersion}</Row>
          </dl>
          <button type="button" onClick={() => api.bridgeDisconnect().then(onClose).catch(() => {})} className="btn btn-ghost mt-5 !h-9 text-sm">Disconnect</button>
        </>
      ) : (
        <>
          <p className="mt-3 text-sm leading-relaxed text-neutral-300">Studio isn't connected.</p>
          <ol className="mt-3 list-decimal space-y-1.5 pl-5 text-sm leading-relaxed text-mute">
            <li>Install the Brik Connector plugin in Roblox Studio.</li>
            <li>Open Brik Connector from the Plugins tab and click Connect.</li>
            <li>Check that the code matches, then approve it here.</li>
          </ol>
          <p className="mt-4 text-xs text-mute">
            {snap?.port ? `Brik AI is listening on this computer only, on port ${snap.port}.` : snap ? "Brik AI couldn't open its local port, so Studio can't connect. Close other copies of Brik AI and restart." : 'Starting…'}
          </p>
        </>
      )}
    </Shell>
  )
}
