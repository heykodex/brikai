export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} KB`
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

export async function fileToBase64(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer())
  let bin = ''
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(bin)
}

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : typeof e === 'string' ? e : 'Something went wrong.'
}

/** 1,234 becomes "1.2K" and 1,500,000 becomes "1.5M". */
export function formatTokens(n: number): string {
  if (n < 1000) return String(n)
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0).replace(/\.0$/, '')}K`
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 1 : 0).replace(/\.0$/, '')}M`
}

/** Shrinks a picked picture to a 128 pixel square for a bot, cropping the middle. The picture never leaves this computer. */
export async function imageToAvatar(file: File): Promise<string> {
  if (!/^image\/(png|jpeg|webp)$/.test(file.type)) throw new Error('Use a PNG, JPEG or WebP picture.')
  const bmp = await createImageBitmap(file).catch(() => null)
  if (!bmp) throw new Error("That picture couldn't be read.")
  const side = Math.min(bmp.width, bmp.height)
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 128
  const g = canvas.getContext('2d')
  if (!g) throw new Error("That picture couldn't be read.")
  g.drawImage(bmp, (bmp.width - side) / 2, (bmp.height - side) / 2, side, side, 0, 0, 128, 128)
  bmp.close?.()
  const png = canvas.toDataURL('image/png')
  return png.length <= 200_000 ? png : canvas.toDataURL('image/jpeg', 0.85)
}

/** The model to start with for a provider, when the person hasn't chosen one there yet. Older ids are tried in order. */
const PREFERRED: Record<string, (string | RegExp)[]> = {
  gemini: ['gemini-2.5-flash'],
  openai: ['gpt-5', 'gpt-4.1', 'gpt-4o'],
  deepseek: ['deepseek-chat'],
  grok: [/^grok-4$/, /^grok-4/, /^grok-3$/],
  groq: ['llama-3.3-70b-versatile', 'openai/gpt-oss-120b'],
}

export function pickModel(provider: string, list: { id: string }[], remembered?: string | null): string | null {
  if (remembered && list.some((m) => m.id === remembered)) return remembered
  for (const want of PREFERRED[provider] ?? []) {
    const hit = list.find((m) => (typeof want === 'string' ? m.id === want : want.test(m.id)))
    if (hit) return hit.id
  }
  return list[0]?.id ?? null
}
