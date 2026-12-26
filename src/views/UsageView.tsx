import { useEffect, useState } from 'react'
import type { Api, UsageGroup, UsageReport } from '../api/types'
import { errorText, formatTokens } from '../util'

const RANGES = [7, 30, 90] as const
const n = (v: number) => v.toLocaleString('en-US')

function Stat({ label, value, note }: { label: string; value: string; note?: string }) {
  return (
    <div className="min-w-0">
      <p className="text-xs text-mute">{label}</p>
      <p className="mt-1 text-3xl font-semibold tracking-tight">{value}</p>
      {note && <p className="mt-1 text-xs leading-relaxed text-neutral-500">{note}</p>}
    </div>
  )
}

function Breakdown({ title, rows, empty }: { title: string; rows: UsageGroup[]; empty: string }) {
  const max = Math.max(1, ...rows.map((r) => r.total))
  return (
    <div>
      <h2 className="text-sm font-semibold">{title}</h2>
      {rows.length === 0 ? (
        <p className="mt-3 text-sm text-neutral-600">{empty}</p>
      ) : (
        <ul className="mt-3 space-y-3">
          {rows.map((r) => (
            <li key={r.key}>
              <div className="flex items-baseline justify-between gap-3 text-sm">
                <span className="min-w-0 truncate" title={r.label}>{r.label}</span>
                <span className="shrink-0 tabular-nums text-neutral-300">{n(r.total)}</span>
              </div>
              <div aria-hidden className="mt-1.5 h-1 rounded-full bg-surface"><div className="h-full rounded-full bg-paper" style={{ width: `${Math.max(2, (r.total / max) * 100)}%` }} /></div>
              <p className="mt-1 text-xs text-mute">{r.requests === 1 ? '1 request' : `${n(r.requests)} requests`}</p>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** Token Usage: what the providers counted for the requests Brik sent with the person's own key. */
export default function UsageView({ api }: { api: Api }) {
  const [days, setDays] = useState<(typeof RANGES)[number]>(7)
  const [report, setReport] = useState<UsageReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [confirm, setConfirm] = useState(false)

  useEffect(() => {
    let live = true
    api.usageReport(days).then((r) => { if (live) { setReport(r); setError(null) } }).catch((e) => live && setError(errorText(e)))
    return () => { live = false }
  }, [api, days])

  const clear = async () => {
    try { await api.clearUsage(); setReport(await api.usageReport(days)); setConfirm(false) } catch (e) { setError(errorText(e)) }
  }

  const t = report?.total
  const peak = Math.max(1, ...(report?.days.map((d) => d.total) ?? [1]))
  const dayLabel = (iso: string) => new Date(`${iso}T12:00:00`).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })

  return (
    <section aria-label="Token Usage" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-3xl px-6 py-14">
        <h1 className="display text-6xl">Token Usage</h1>
        <p className="mt-5 max-w-lg leading-relaxed text-mute">
          Tokens are the units AI models count. These are the numbers your providers reported for your requests, kept on this computer. They are not a bill, because what you pay depends on your plan with each company and on the model.
        </p>

        <div role="group" aria-label="Time range" className="mt-8 inline-flex rounded-md border border-line p-0.5 text-xs">
          {RANGES.map((r) => (
            <button key={r} type="button" aria-pressed={days === r} onClick={() => setDays(r)} className={`rounded px-3 py-1.5 ${days === r ? 'bg-paper font-semibold text-ink' : 'text-neutral-400 hover:text-paper'}`}>
              {r} days
            </button>
          ))}
        </div>

        {error && <p role="alert" className="mt-6 text-sm">{error}</p>}
        {!report && !error && <p className="mt-8 text-sm text-neutral-600">Loading…</p>}

        {report && t && (t.requests === 0 ? (
          <div className="mt-10 border-t border-line pt-8">
            <p className="text-sm text-neutral-300">No usage in the last {days} days.</p>
            <p className="mt-2 max-w-md text-sm leading-relaxed text-mute">Send a message in any chat and the token counts for it will show up here.</p>
          </div>
        ) : (
          <>
            <div className="mt-10 grid grid-cols-2 gap-x-8 gap-y-6 border-t border-line pt-8 sm:grid-cols-4">
              <Stat label="All tokens" value={formatTokens(t.total)} note={`${n(t.total)} in ${t.requests === 1 ? '1 request' : `${n(t.requests)} requests`}`} />
              <Stat label="Input" value={formatTokens(t.prompt)} note="Everything sent: instructions, memory, files and the chat so far." />
              <Stat label="Output" value={formatTokens(t.output)} note="The answers you read." />
              <Stat label="Thinking" value={formatTokens(t.thoughts)} note="Reasoning before answering. It counts as output." />
            </div>

            <h2 className="mt-12 text-sm font-semibold">Per day</h2>
            <div role="img" aria-label={`Tokens per day over the last ${days} days. The busiest day used ${n(peak)} tokens.`} className="mt-4 flex h-36 items-end gap-[3px] border-b border-line">
              {report.days.map((d) => (
                <div key={d.date} title={`${dayLabel(d.date)}: ${n(d.total)} tokens in ${d.requests} ${d.requests === 1 ? 'request' : 'requests'}`} className="flex h-full min-w-0 flex-1 items-end">
                  <div className={`w-full rounded-t-[2px] ${d.total ? 'bg-paper' : 'bg-line'}`} style={{ height: d.total ? `${Math.max(3, (d.total / peak) * 100)}%` : '2px' }} />
                </div>
              ))}
            </div>
            <div aria-hidden className="mt-2 flex justify-between text-xs text-mute">
              <span>{dayLabel(report.days[0].date)}</span>
              <span>Busiest day: {formatTokens(peak)}</span>
              <span>{dayLabel(report.days[report.days.length - 1].date)}</span>
            </div>
            <table className="sr-only">
              <caption>Tokens per day</caption>
              <thead><tr><th>Day</th><th>Tokens</th><th>Requests</th></tr></thead>
              <tbody>{report.days.map((d) => <tr key={d.date}><td>{d.date}</td><td>{d.total}</td><td>{d.requests}</td></tr>)}</tbody>
            </table>

            <div className="mt-12 grid gap-10 sm:grid-cols-2">
              <Breakdown title="By bot" rows={report.byBot} empty="No bot has used tokens yet." />
              <Breakdown title="By model" rows={report.byModel} empty="No model has been used yet." />
            </div>
          </>
        ))}

        <div className="mt-14 border-t border-line pt-6">
          {confirm ? (
            <div className="rounded-md border border-neutral-700 p-4">
              <p className="text-sm leading-relaxed">Clear all recorded usage from this computer? Your chats and memory stay. This can't be undone.</p>
              <div className="mt-4 flex gap-2">
                <button type="button" onClick={clear} className="btn btn-solid !h-9 text-sm">Clear usage</button>
                <button type="button" onClick={() => setConfirm(false)} className="btn btn-ghost !h-9 text-sm">Cancel</button>
              </div>
            </div>
          ) : (
            <button type="button" onClick={() => setConfirm(true)} className="btn btn-ghost !h-9 text-sm">Clear usage history</button>
          )}
          <p className="mt-3 max-w-lg text-xs leading-relaxed text-mute">
            Brik Studio runs send the whole context again for each step, so one run can count as several requests' worth of input. Usage from before this screen existed isn't included.
          </p>
        </div>
      </div>
    </section>
  )
}
