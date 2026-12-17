import * as z from 'zod'
import { lazyZodSchema } from './schema/lazy-zod-schema'

export const BOT_TOOL_NAME_PATTERN = /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/
const BotToolName = lazyZodSchema(() => z.string().regex(BOT_TOOL_NAME_PATTERN))

/** One of the bot's own servers, as its agent's config holds it. */
export const BOT_TOOL_HEADER_NAME_PATTERN = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/
export const BOT_TOOL_ENV_NAME_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/
const Text = lazyZodSchema(() =>
  z
    .string()
    .max(4096)
    .refine((value) => !value.includes('\0'))
)
// React Native's URL reads username, password and origin with regexes over the whole text, so an `@`
// in a path (https://server.smithery.ai/@owner/mcp) reads as a user there; read the authority instead.
function botToolUrlAuthority(value: string): { userinfo: string; hostPort: string } | null {
  const authority = /^https?:\/\/[/\\]*([^/?#\\]*)/i.exec(value)?.[1]
  if (authority === undefined) {
    return null
  }
  const at = authority.lastIndexOf('@')
  return { userinfo: at === -1 ? '' : authority.slice(0, at), hostPort: authority.slice(at + 1) }
}
/** A valid tool URL's origin, as `new URL().origin` gives it in Node and browsers. */
export function botToolUrlOrigin(value: string): string {
  const scheme = /^https?:/i.exec(value)?.[0].toLowerCase() ?? ''
  const hostPort = (botToolUrlAuthority(value)?.hostPort ?? '').toLowerCase()
  return `${scheme}//${hostPort.replace(scheme === 'https:' ? /:443$/ : /:80$/, '')}`
}
export const BotToolUrl = lazyZodSchema(() =>
  z
    .string()
    .max(2048)
    .refine((value) => {
      try {
        new URL(value)
        // The authority read only matches http(s)://, so it settles the scheme too. An empty user and
        // password (`https://@host`, `https://:@host`) is no credential.
        const authority = botToolUrlAuthority(value)
        return authority !== null && (authority.userinfo === '' || authority.userinfo === ':')
      } catch {
        return false
      }
    }, 'Use an HTTP or HTTPS URL without embedded credentials')
)
const Executable = lazyZodSchema(() =>
  Text.pipe(z.string().min(1).max(1024)).refine(
    (value) => value.trim() === value && !/[\r\n]/.test(value),
    'Enter one executable path'
  )
)
export const BotToolServerSchema = lazyZodSchema(() =>
  z.union([
    z.object({
      name: BotToolName,
      url: BotToolUrl,
      transport: z.literal('http').optional(),
      headers: z
        .record(
          z.string().regex(BOT_TOOL_HEADER_NAME_PATTERN),
          Text.refine((value) => !/[\r\n]/.test(value))
        )
        .optional(),
      /** Its headers, kept by the host outside the bot's folder; the agent reaches it through Orca's relay. */
      credential: z
        .string()
        .regex(/^[A-Za-z0-9_-]{8,64}$/)
        .optional()
    }),
    z.object({
      name: BotToolName,
      command: Executable,
      args: z.array(Text).max(64),
      env: z.record(z.string().regex(BOT_TOOL_ENV_NAME_PATTERN), Text).optional()
    })
  ])
)
export type BotToolServer = z.infer<typeof BotToolServerSchema>
export const botToolDetail = (server: BotToolServer): string =>
  'url' in server ? server.url : [server.command, ...server.args].join(' ')
