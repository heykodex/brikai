import { Check, Copy } from 'lucide-react'
import { Fragment, useState, type ReactNode } from 'react'

export type Block =
  | { type: 'code'; lang: string; code: string }
  | { type: 'p'; text: string }
  | { type: 'ul' | 'ol'; items: string[] }

const bullet = /^\s*[-*]\s+/
const numbered = /^\s*\d+\.\s+/

/** A small Markdown reader for chat replies: paragraphs, lists and fenced code. An unclosed fence (mid-stream) renders as code. */
export function parseBlocks(src: string): Block[] {
  const out: Block[] = []
  const lines = src.split('\n')
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    const fence = line.match(/^\s*```([\w+-]*)/)
    if (fence) {
      const code: string[] = []
      i++
      while (i < lines.length && !/^\s*```\s*$/.test(lines[i])) code.push(lines[i++])
      i++
      out.push({ type: 'code', lang: fence[1], code: code.join('\n') })
    } else if (!line.trim()) {
      i++
    } else if (bullet.test(line) || numbered.test(line)) {
      const re = bullet.test(line) ? bullet : numbered
      const items: string[] = []
      while (i < lines.length && re.test(lines[i])) items.push(lines[i++].replace(re, ''))
      out.push({ type: re === bullet ? 'ul' : 'ol', items })
    } else {
      const p = [line]
      i++
      while (i < lines.length && lines[i].trim() && !/^\s*```/.test(lines[i]) && !bullet.test(lines[i]) && !numbered.test(lines[i])) p.push(lines[i++])
      out.push({ type: 'p', text: p.join('\n') })
    }
  }
  return out
}

function inline(text: string): ReactNode[] {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((part, i) => {
    if (part.startsWith('`') && part.endsWith('`') && part.length > 2)
      return <code key={i} className="rounded bg-surface px-1 py-0.5 font-mono text-[0.85em] text-paper">{part.slice(1, -1)}</code>
    if (part.startsWith('**') && part.endsWith('**') && part.length > 4) return <strong key={i} className="font-semibold text-paper">{part.slice(2, -2)}</strong>
    return <Fragment key={i}>{part}</Fragment>
  })
}

const token = /(--.*$|"[^"]*"|\b(?:local|function|if|not|or|and|then|else|elseif|return|end|false|true|nil|for|in|do|while|break|continue|type|export)\b|\b\d+\b)/gm

function Highlight({ code, lang }: { code: string; lang: string }) {
  if (!['luau', 'lua', ''].includes(lang.toLowerCase())) return <>{code}</>
  return (
    <>
      {code.split(token).map((part, i) => {
        if (i % 2 === 0) return <Fragment key={i}>{part}</Fragment>
        const cls = part.startsWith('--') ? 'text-neutral-500' : part.startsWith('"') ? 'text-neutral-400' : 'font-semibold text-paper'
        return <span key={i} className={cls}>{part}</span>
      })}
    </>
  )
}

function CodeBlock({ lang, code }: { lang: string; code: string }) {
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1600)
    } catch {
      /* clipboard can be blocked; the text stays selectable */
    }
  }
  return (
    <div className="my-3 overflow-hidden rounded-md border border-line bg-[#080808]">
      <div className="flex h-8 items-center justify-between border-b border-line bg-[#0d0d0d] px-3 text-xs text-mute">
        <span>{lang || 'code'}</span>
        <button type="button" onClick={copy} className="flex items-center gap-1.5 rounded px-1.5 py-1 hover:text-paper">
          {copied ? <Check size={12} /> : <Copy size={12} />}
          {copied ? 'Copied' : 'Copy'}
        </button>
      </div>
      <pre className="overflow-x-auto p-3 font-mono text-[12px] leading-[1.7] text-neutral-300"><code><Highlight code={code} lang={lang} /></code></pre>
    </div>
  )
}

export default function Markdown({ text }: { text: string }) {
  return (
    <div className="space-y-3 text-[14px] leading-relaxed text-neutral-300 [overflow-wrap:anywhere]">
      {parseBlocks(text).map((b, i) => {
        if (b.type === 'code') return <CodeBlock key={i} lang={b.lang} code={b.code} />
        if (b.type === 'p') return <p key={i} className="whitespace-pre-wrap">{inline(b.text)}</p>
        const List = b.type === 'ul' ? 'ul' : 'ol'
        return (
          <List key={i} className={`space-y-1 pl-5 ${b.type === 'ul' ? 'list-disc' : 'list-decimal'} marker:text-neutral-600`}>
            {b.items.map((it, j) => <li key={j}>{inline(it)}</li>)}
          </List>
        )
      })}
    </div>
  )
}
