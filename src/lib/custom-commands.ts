import type { CustomCommand } from '../types'

export const CUSTOM_COMMAND_NAME = /^[a-z0-9-]{1,24}$/
export const RESERVED_COMMANDS = new Set([
  'search',
  'plan',
  'build',
  'new',
  'workspace',
  'deploy',
  'settings',
  'compact',
  'clear',
])
export const MAX_CUSTOM_COMMANDS = 50

/** Trim, dedupe and drop invalid custom slash snippets coming from storage or the daemon. */
export function sanitizeCustomCommands(value: unknown): CustomCommand[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const out: CustomCommand[] = []
  for (const raw of value) {
    if (!raw || typeof raw !== 'object') continue
    const item = raw as Partial<CustomCommand>
    const name = typeof item.name === 'string' ? item.name.trim().toLowerCase().replace(/^\/+/, '') : ''
    if (!CUSTOM_COMMAND_NAME.test(name) || RESERVED_COMMANDS.has(name) || seen.has(name)) continue
    const prompt = typeof item.prompt === 'string' ? item.prompt.slice(0, 8000) : ''
    if (!prompt.trim()) continue
    const description = typeof item.description === 'string' ? item.description.slice(0, 160) : ''
    seen.add(name)
    out.push({ name, description, prompt })
    if (out.length >= MAX_CUSTOM_COMMANDS) break
  }
  return out
}

/** Turn `/name args` into the stored prompt, filling `{{args}}` or appending the arguments. */
export function expandCustomCommand(prompt: string, args: string): string {
  const clean = prompt.trim()
  const trimmedArgs = args.trim()
  if (/\{\{args\}\}/i.test(clean)) return clean.replace(/\{\{args\}\}/gi, trimmedArgs).trim()
  return trimmedArgs ? `${clean}\n\n${trimmedArgs}` : clean
}
