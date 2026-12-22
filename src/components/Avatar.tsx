import type { Bot } from '../api/types'

/** A bot's picture, or its first letter when it has none. */
export default function Avatar({ bot, size = 32 }: { bot: Pick<Bot, 'name' | 'image'>; size?: number }) {
  const style = { width: size, height: size, fontSize: Math.max(10, size * 0.42) }
  return bot.image ? (
    <img src={bot.image} alt="" aria-hidden style={style} className="shrink-0 rounded-full border border-line object-cover" />
  ) : (
    <span aria-hidden style={style} className="grid shrink-0 place-items-center rounded-full border border-neutral-700 bg-surface font-semibold leading-none">
      {[...bot.name][0]?.toUpperCase() ?? '?'}
    </span>
  )
}
