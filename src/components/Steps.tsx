import { Check, Minus, X } from 'lucide-react'
import type { Step } from '../api/types'

const done: Record<string, string> = {
  list_tree: 'Looked at',
  read_script: 'Read',
  search_scripts: 'Searched for',
  get_selection: 'Checked',
  update_script: 'Edited',
  create_script: 'Created',
}
const active: Record<string, string> = {
  list_tree: 'Looking at',
  read_script: 'Reading',
  search_scripts: 'Searching for',
  get_selection: 'Checking',
  update_script: 'Editing',
  create_script: 'Creating',
}
const failed: Record<string, string> = {
  list_tree: "Couldn't look at",
  read_script: "Couldn't read",
  search_scripts: "Couldn't search for",
  get_selection: "Couldn't check",
  update_script: "Couldn't edit",
  create_script: "Couldn't create",
}
const changes = new Set(['update_script', 'create_script'])

function label(s: Step): string {
  if (s.status === 'denied') return `Declined ${(active[s.tool] ?? s.tool).toLowerCase()}`
  if (s.status === 'failed') return failed[s.tool] ?? `Couldn't run ${s.tool}`
  return (s.status === 'running' ? active : done)[s.tool] ?? s.tool
}

/** What Brik did in Roblox Studio for one answer. A change that is waiting says so, because the person has to act. */
export default function Steps({ steps }: { steps: Step[] }) {
  if (steps.length === 0) return null
  return (
    <ul aria-label="Actions in Roblox Studio" className="mb-3 space-y-1.5 border-l border-line pl-3 text-[13px]">
      {steps.map((s, i) => (
        <li key={i} className="flex items-start gap-2 leading-snug">
          <span aria-hidden className="mt-[3px] grid size-3.5 shrink-0 place-items-center text-neutral-400">
            {s.status === 'done' ? <Check size={13} /> : s.status === 'running' ? <span className="size-1.5 rounded-full bg-paper" /> : s.status === 'denied' ? <Minus size={13} /> : <X size={13} />}
          </span>
          <span className="min-w-0 [overflow-wrap:anywhere]">
            <span className={s.status === 'running' ? 'text-paper' : 'text-neutral-400'}>{label(s)}</span>{' '}
            <span className="font-mono text-xs text-neutral-300">{s.target}</span>
            {s.status === 'running' && changes.has(s.tool) && <span className="text-mute"> · waiting for your answer</span>}
            {s.detail && s.status !== 'running' && <span className="block text-xs text-mute">{s.detail}</span>}
          </span>
        </li>
      ))}
    </ul>
  )
}
