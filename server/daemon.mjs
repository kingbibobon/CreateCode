import { describeShell, repairProcessEnv } from './lib/shell.mjs'
import { randomBytes } from 'node:crypto'
import { mkdir, stat } from 'node:fs/promises'
import http from 'node:http'
import os from 'node:os'
import path from 'node:path'
import { spawn } from 'node:child_process'
import { Readable } from 'node:stream'
import { fileURLToPath, pathToFileURL } from 'node:url'
import {
  HttpError,
  clientIp,
  cookieValue,
  json,
  readJson,
  securityHeaders,
  sendError,
  serveStatic,
  setCookie,
  streamFile,
} from './lib/http.mjs'
import {
  saveSecrets,
  addWorkspace,
  DATA_DIR,
  dataPaths,
  forgetWorkspace,
  getMcpServers,
  loadSecrets,
  loadSecretsSafe,
  loadState,
  migrateLegacy,
  resetAll,
  removeWorkspace,
  resetSecrets,
  saveChats,
  saveMcpServers,
  saveSettings,
  saveState,
  secretSummary,
  setDeploySecret,
  setProviderSecret,
  setSearchSecret,
} from './lib/store.mjs'
import {
  isKnownProvider,
  listModelStatus,
  listModels,
  llmTarget,
  providerList,
  PROVIDERS,
  validateKeyFormat,
} from './lib/providers.mjs'
import {
  browseDirectories,
  checkpointSummary,
  createWorkspaceEntry,
  deleteWorkspaceEntry,
  discoverWorkspace,
  editWorkspaceFile,
  executeTool,
  gitSummary,
  listTree,
  readProjectInstructions,
  readWorkspaceFile,
  renameWorkspaceEntry,
  resolveWorkspacePath,
  restoreCheckpoint,
  runGit,
  runShell,
  workspaceRoot,
  writeWorkspaceFile,
} from './lib/tools.mjs'
import { deployToolStatus, detectProject, runDeploy } from './lib/deploy.mjs'
import { startTerminalCommand } from './lib/terminal.mjs'
import {
  buildArchive,
  createExtension,
  extensionIcon,
  extensionLogs,
  exportExtension,
  extensionsActive,
  getStorage,
  handleExtensionRoute,
  hooks as extensionHooks,
  installArchive,
  listExtensions,
  proxyRequest,
  reloadExtensions,
  serveExtensionFile,
  setExtensionEnabled,
  setExtensionTrust,
  reportAnomaly,
  clearAnomalies,
  serveSandboxFrame,
  setStorage,
  prepareExtensions,
  startExtensions,
  subscribeExtensionEvents,
  transformAppFile,
  uninstallExtension,
} from './lib/extensions.mjs'
import {
  installSkillFromNpm,
  installSkillUpload,
  listSkills,
  readSkill,
  removeSkill,
  setSkillEnabled,
} from './lib/skills.mjs'
import { mcp, sanitizeServerConfig } from './lib/mcp.mjs'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const DIST = path.resolve(HERE, '..', 'dist')
const VERSION = '4.2.0'
const SESSION_COOKIE = 'createcode_session'
const CSRF_HEADER = 'x-createcode-csrf'
const SESSION_TTL = 14 * 24 * 60 * 60 * 1000
const sessions = new Map()
/** Unguessable per-session tokens that let a sandboxed preview iframe fetch workspace files. */
const previewTokens = new Map()

let port = 4174
let host = '127.0.0.1'

function allowedHosts() {
  const ports = new Set([String(port), '80', '443'])
  const hosts = new Set()
  for (const value of ports) {
    hosts.add(`localhost:${value}`)
    hosts.add(`127.0.0.1:${value}`)
    hosts.add(`[::1]:${value}`)
  }
  hosts.add('localhost')
  hosts.add('127.0.0.1')
  hosts.add('[::1]')
  return hosts
}

function allowedOrigins() {
  return new Set([
    `http://127.0.0.1:${port}`,
    `http://localhost:${port}`,
    `http://[::1]:${port}`,
    'http://127.0.0.1:5173',
    'http://localhost:5173',
    'http://[::1]:5173',
    `http://127.0.0.1`,
    `http://localhost`,
  ])
}

function guardRequest(req) {
  const hostHeader = String(req.headers.host ?? '').toLowerCase()
  if (!hostHeader || !allowedHosts().has(hostHeader)) {
    throw new HttpError(403, 'CreateCode only answers requests addressed to localhost.', 'bad_host')
  }
  const origin = String(req.headers.origin ?? '')
  if (origin && !allowedOrigins().has(origin.toLowerCase())) {
    throw new HttpError(403, 'Cross-origin requests are blocked.', 'bad_origin')
  }
  const fetchSite = String(req.headers['sec-fetch-site'] ?? '')
  if (fetchSite && !['same-origin', 'none'].includes(fetchSite)) {
    throw new HttpError(403, 'Cross-site requests are blocked.', 'bad_origin')
  }
}

function purgeSessions() {
  const now = Date.now()
  for (const [token, session] of sessions) {
    if (now - session.lastSeen > SESSION_TTL) {
      if (session.previewToken) previewTokens.delete(session.previewToken)
      sessions.delete(token)
    }
  }
}

function sessionFrom(req) {
  const token = cookieValue(req, SESSION_COOKIE)
  if (!token) return null
  const session = sessions.get(token)
  if (!session) return null
  if (Date.now() - session.created > SESSION_TTL) {
    sessions.delete(token)
    return null
  }
  session.lastSeen = Date.now()
  return { token, ...session }
}

function requireSession(req) {
  const session = sessionFrom(req)
  if (!session) throw new HttpError(401, 'Open CreateCode from its local address to start a session.', 'no_session')
  return session
}

function requireCsrf(req, session) {
  const provided = String(req.headers[CSRF_HEADER] ?? '')
  if (!provided || provided !== session.csrf) {
    throw new HttpError(403, 'This request is missing a valid CSRF token.', 'bad_csrf')
  }
  const contentType = String(req.headers['content-type'] ?? '')
  if (req.method !== 'DELETE' && !contentType.toLowerCase().startsWith('application/json')) {
    throw new HttpError(415, 'Send JSON with Content-Type: application/json.', 'bad_content_type')
  }
}

function createSession(res) {
  const token = randomBytes(32).toString('base64url')
  const csrf = randomBytes(32).toString('base64url')
  sessions.set(token, { csrf, created: Date.now(), lastSeen: Date.now() })
  setCookie(res, SESSION_COOKIE, token, { httpOnly: true, sameSite: 'Strict', path: '/', maxAge: SESSION_TTL / 1000 })
  return { token, csrf }
}

function sanitizeString(value, max) {
  return typeof value === 'string' ? value.slice(0, max) : undefined
}

const TOOL_NAMES = new Set([
  'shell',
  'read_file',
  'list_files',
  'write_file',
  'edit_file',
  'rewrite_file',
  'grep',
  'web_search',
  'read_url',
  'git',
  'subagent',
  'skill',
  'ask_question',
  'todo_write',
])
const SEARCH_PROVIDERS = new Set(['duckduckgo', 'tavily', 'brave', 'serper'])

function sanitizeSettings(patch, current = {}) {
  const source = patch && typeof patch === 'object' ? patch : {}
  const next = { ...current }

  if (typeof source.provider === 'string' && isKnownProvider(source.provider)) next.provider = source.provider
  if (typeof source.model === 'string') next.model = source.model.slice(0, 300)
  if (typeof source.effort === 'string' && /^[a-z]{2,12}$/.test(source.effort)) next.effort = source.effort
  if (typeof source.webSearchEnabled === 'boolean') next.webSearchEnabled = source.webSearchEnabled
  if (typeof source.showTokenEstimate === 'boolean') next.showTokenEstimate = source.showTokenEstimate
  if (typeof source.temperature === 'number' && Number.isFinite(source.temperature)) {
    next.temperature = Math.max(0, Math.min(2, source.temperature))
  }
  if (typeof source.maxTokens === 'number' && Number.isFinite(source.maxTokens)) {
    next.maxTokens = Math.max(256, Math.min(200_000, Math.round(source.maxTokens)))
  }
  if (typeof source.systemPrompt === 'string') next.systemPrompt = source.systemPrompt.slice(0, 60_000)
  if (typeof source.searchProvider === 'string' && SEARCH_PROVIDERS.has(source.searchProvider)) {
    next.searchProvider = source.searchProvider
  }
  // Plugin themes are named by their plugin, so accept any bounded theme slug.
  if (typeof source.theme === 'string' && /^[a-z0-9-]{1,64}$/.test(source.theme)) next.theme = source.theme
  if (source.uiStyle === 'default' || source.uiStyle === 'glass') next.uiStyle = source.uiStyle
  if (source.mode === 'build' || source.mode === 'plan') next.mode = source.mode
  if (typeof source.aiSessionTitles === 'boolean') next.aiSessionTitles = source.aiSessionTitles
  if (typeof source.showMascot === 'boolean') next.showMascot = source.showMascot
  if (typeof source.notifyOnFinish === 'boolean') next.notifyOnFinish = source.notifyOnFinish
  if (Array.isArray(source.customCommands)) {
    const reserved = new Set(['search', 'plan', 'build', 'new', 'workspace', 'deploy', 'settings', 'compact', 'clear'])
    const commands = []
    const seen = new Set()
    for (const item of source.customCommands.slice(0, 50)) {
      if (!item || typeof item !== 'object') continue
      const name = typeof item.name === 'string' ? item.name.trim().toLowerCase().replace(/^\/+/, '') : ''
      if (!/^[a-z0-9-]{1,24}$/.test(name) || reserved.has(name) || seen.has(name)) continue
      const prompt = typeof item.prompt === 'string' ? item.prompt.slice(0, 8000) : ''
      if (!prompt.trim()) continue
      seen.add(name)
      commands.push({
        name,
        description: typeof item.description === 'string' ? item.description.slice(0, 160) : '',
        prompt,
      })
      if (commands.length >= 50) break
    }
    next.customCommands = commands
  }
  if (source.workspacePrompts && typeof source.workspacePrompts === 'object' && !Array.isArray(source.workspacePrompts)) {
    const prompts = {}
    for (const [root, prompt] of Object.entries(source.workspacePrompts).slice(0, 300)) {
      if (typeof prompt !== 'string' || !root || root.length > 600) continue
      prompts[root] = prompt.slice(0, 20_000)
    }
    next.workspacePrompts = prompts
  }
  if (typeof source.autoCollapseWork === 'boolean') next.autoCollapseWork = source.autoCollapseWork
  if (source.workDetail === 'concise' || source.workDetail === 'detailed') next.workDetail = source.workDetail
  if (typeof source.chatFontSize === 'number' && Number.isFinite(source.chatFontSize)) {
    next.chatFontSize = Math.max(12, Math.min(20, Math.round(source.chatFontSize)))
  }

  if (source.providers && typeof source.providers === 'object') {
    const providers = { ...(current.providers ?? {}) }
    for (const [id, value] of Object.entries(source.providers)) {
      if (!isKnownProvider(id) || !value || typeof value !== 'object') continue
      const baseUrl = sanitizeString(value.baseUrl, 600)
      if (baseUrl !== undefined) {
        providers[id] = { ...(providers[id] ?? {}), baseUrl: baseUrl.trim() }
      }
    }
    next.providers = providers
  }

  if (source.tools && typeof source.tools === 'object') {
    const tools = { ...(current.tools ?? {}) }
    for (const [name, value] of Object.entries(source.tools)) {
      if (!TOOL_NAMES.has(name) || !value || typeof value !== 'object') continue
      const entry = { ...(tools[name] ?? {}) }
      if (typeof value.enabled === 'boolean') entry.enabled = value.enabled
      if (value.approval === 'auto' || value.approval === 'ask') entry.approval = value.approval
      tools[name] = entry
    }
    next.tools = tools
  }

  // Skills are folders on disk (lib/skills.mjs), not settings.
  delete next.skills

  return next
}

function sanitizeChats(payload) {
  const sessionsInput = Array.isArray(payload?.sessions) ? payload.sessions.slice(0, 500) : []
  const sessionsOut = []
  for (const raw of sessionsInput) {
    if (!raw || typeof raw !== 'object') continue
    if (typeof raw.id !== 'string' || !Array.isArray(raw.messages)) continue
    sessionsOut.push({
      ...raw,
      id: raw.id.slice(0, 120),
      title: typeof raw.title === 'string' ? raw.title.slice(0, 300) : 'Untitled',
      // Keep the newest messages: slicing from the start dropped the latest replies.
      messages: raw.messages.slice(-2000),
      updatedAt: typeof raw.updatedAt === 'number' ? raw.updatedAt : Date.now(),
    })
  }
  const activeId =
    typeof payload?.activeId === 'string' && sessionsOut.some((session) => session.id === payload.activeId)
      ? payload.activeId
      : sessionsOut[0]?.id ?? null
  return { sessions: sessionsOut, activeId }
}

async function workspacePayload() {
  const state = await loadState()
  let root = state.activeWorkspace ?? ''
  let available = false
  let error = ''
  if (root) {
    const info = await stat(root).catch(() => null)
    available = Boolean(info?.isDirectory())
    if (!available) error = 'The saved workspace folder is missing. Choose another folder.'
  }
  return {
    root,
    name: root ? path.basename(root) : '',
    available,
    error,
    workspaces: state.workspaces ?? [],
  }
}

async function buildStatePayload() {
  const state = await loadState()
  const { secrets, error } = await loadSecretsSafe()
  const providers = await providerList(state.settings ?? {})
  const [workspace, deployTools] = await Promise.all([workspacePayload(), deployToolStatus()])
  return {
    version: VERSION,
    dataDir: DATA_DIR,
    home: os.homedir(),
    platform: `${os.platform()} ${os.release()}`,
    os: process.platform,
    arch: os.arch(),
    shell: describeShell(),
    node: process.version,
    settings: state.settings ?? {},
    chats: state.chats ?? { sessions: [], activeId: null },
    workspace,
    secrets: secretSummary(secrets),
    secretsError: error,
    providers,
    deployTools,
    deploySecrets: secretSummary(secrets).deploy,
    migration: { migratedAt: state.legacyMigratedAt ?? null },
    modelCatalog: {
      providers: Object.keys(PROVIDERS),
    },
  }
}

function streamHeaders(res, contentType = 'text/event-stream') {
  res.writeHead(200, {
    'Content-Type': `${contentType}; charset=utf-8`,
    'Cache-Control': 'no-store, no-transform',
    Connection: 'keep-alive',
    'X-Accel-Buffering': 'no',
  })
  res.flushHeaders?.()
}

async function handleLlm(req, res) {
  const payload = await extensionHooks.llmBefore(await readJson(req, 24 * 1024 * 1024))
  const provider = String(payload.provider ?? '')
  const kind = String(payload.kind ?? '')
  const model = String(payload.model ?? '')
  const body = payload.body && typeof payload.body === 'object' ? payload.body : null
  if (!isKnownProvider(provider)) throw new HttpError(400, 'Unknown provider.', 'unknown_provider')
  if (!body) throw new HttpError(400, 'The model request body is missing.', 'missing_body')
  const state = await loadState()
  const target = await llmTarget(provider, kind, model, state.settings ?? {})
  const controller = new AbortController()
  let closed = false
  res.on('close', () => {
    if (!res.writableEnded) {
      closed = true
      controller.abort()
    }
  })
  let upstream
  try {
    // Gemini uses ?alt=sse in the URL for streaming; adding stream:true to the
    // JSON body causes a 400 "Unknown name \"stream\"" error from the Google API.
    const streamBody = target.kind === 'gemini' ? body : { ...body, stream: true }
    upstream = await fetch(target.url, {
      method: 'POST',
      headers: target.headers,
      body: JSON.stringify(streamBody),
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10 * 60 * 1000)]),
    })
  } catch (error) {
    if (closed) return
    throw new HttpError(
      502,
      `${PROVIDERS[provider].name} could not be reached. ${error instanceof Error ? error.message : ''}`.trim(),
      'provider_unreachable',
    )
  }

  if (!upstream.ok) {
    const raw = await upstream.text().catch(() => '')
    let detail = raw.trim()
    try {
      const parsed = JSON.parse(raw)
      const error = parsed.error
      detail =
        (typeof error === 'string' ? error : '') ||
        error?.message ||
        parsed.message ||
        parsed.detail ||
        detail
    } catch {
      // Keep the raw text.
    }
    detail = String(detail ?? '')
      .replace(/<[^>]+>/g, ' ')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, 600)
    const status = upstream.status === 401 || upstream.status === 403 ? upstream.status : 502
    let friendly =
      upstream.status === 401
        ? `${PROVIDERS[provider].name} rejected the API key (401).`
        : upstream.status === 403
          ? `${PROVIDERS[provider].name} refused this request (403). The key may not have access to ${model}.`
          : upstream.status === 429
            ? `${PROVIDERS[provider].name} is rate limiting this key (429).`
            : `${PROVIDERS[provider].name} returned HTTP ${upstream.status}.`

    if (provider === 'openrouter' && upstream.status === 401 && detail.includes('Missing Authentication header')) {
      friendly = 'OpenRouter rejected the API key (401: Missing Authentication header). OpenRouter keys must start with "sk-or-v1-". The key you configured does not match OpenRouter (it looks like a DeepSeek or OpenAI key). If you meant to use DeepSeek, please choose DeepSeek in Settings → Models.'
    }
    throw new HttpError(status, `${friendly}${detail && !friendly.includes(detail) ? ` ${detail}` : ''}`, 'provider_error')
  }

  streamHeaders(res)
  res.write(': createcode\n\n')
  const bodyStream = upstream.body
  if (!bodyStream) {
    res.end()
    throw new HttpError(502, 'The provider returned an empty response.', 'empty_provider_response')
  }
  const nodeStream = Readable.fromWeb(bodyStream)
  nodeStream.on('error', () => {
    if (!res.writableEnded) res.end()
  })
  nodeStream.pipe(res)
  await new Promise((resolve) => {
    res.on('finish', resolve)
    res.on('close', resolve)
    nodeStream.on('end', resolve)
  })
}

async function handleDeploy(req, res) {
  const payload = await readJson(req, 2 * 1024 * 1024)
  const controller = new AbortController()
  res.on('close', () => {
    if (!res.writableEnded) controller.abort()
  })
  streamHeaders(res, 'application/x-ndjson')
  const write = (event) => {
    if (!res.writableEnded) res.write(`${JSON.stringify(event)}\n`)
  }
  write({ type: 'start', provider: payload.provider, path: payload.path })
  try {
    const result = await runDeploy(payload, {
      signal: controller.signal,
      onLog: (entry) => write({ type: 'log', ...entry }),
      onStep: (step) => write({ type: 'step', ...step }),
    })
    write({ type: 'done', result })
    res.end()
  } catch (error) {
    if (res.writableEnded) return
    write({
      type: 'error',
      message: error instanceof Error ? error.message : 'Deployment failed.',
      code: error instanceof HttpError ? error.code : 'deploy_failed',
    })
    res.end()
  }
}

async function handleTerminalRun(req, res) {
  const payload = await readJson(req, 256 * 1024)
  const controller = new AbortController()
  res.on('close', () => {
    if (!res.writableEnded) controller.abort()
  })
  streamHeaders(res, 'application/x-ndjson')
  const write = (event) => {
    if (!res.writableEnded) res.write(`${JSON.stringify(event)}\n`)
  }
  try {
    const root = await workspaceRoot().catch(() => '')
    const result = await startTerminalCommand(
      { command: payload.command, cwd: payload.cwd, root },
      { signal: controller.signal, onData: (data) => write({ type: 'out', data }) },
    )
    write({ type: 'exit', ...result })
  } catch (error) {
    write({ type: 'error', message: error instanceof Error ? error.message : 'Could not run that command.' })
  }
  if (!res.writableEnded) res.end()
}

async function handleProviderModels(res, url) {
  const provider = url.searchParams.get('provider') ?? ''
  if (!isKnownProvider(provider)) throw new HttpError(400, 'Unknown provider.', 'unknown_provider')
  const state = await loadState()
  const result = await listModels(provider, state.settings ?? {})
  json(res, 200, result)
}

function providerFromPath(pathname, prefix) {
  const rest = pathname.slice(prefix.length)
  const [provider] = rest.split('/').filter(Boolean)
  if (!provider || !isKnownProvider(provider)) throw new HttpError(400, 'Unknown provider.', 'unknown_provider')
  return provider
}

const PREVIEW_CSP = [
  // An opaque origin: the previewed page cannot read cookies or call the daemon API.
  'sandbox allow-scripts allow-forms allow-modals allow-popups allow-pointer-lock',
  "default-src 'self' data: blob: https:",
  "script-src 'self' 'unsafe-inline' 'unsafe-eval' blob: https:",
  "style-src 'self' 'unsafe-inline' https:",
  'img-src * data: blob:',
  'font-src * data:',
  'media-src * data: blob:',
  "connect-src 'self' https: data: blob:",
  "frame-ancestors 'self'",
].join('; ')

function previewTokenFor(sessionToken) {
  const record = sessions.get(sessionToken)
  if (!record) throw new HttpError(401, 'Open CreateCode from its local address to start a session.', 'no_session')
  if (!record.previewToken) {
    record.previewToken = randomBytes(24).toString('base64url')
    previewTokens.set(record.previewToken, sessionToken)
  }
  return record.previewToken
}

/** Serve one workspace file for the sandboxed preview. Auth is the token in the URL. */
async function handlePreview(req, res, rawPath) {
  const hostHeader = String(req.headers.host ?? '').toLowerCase()
  if (!hostHeader || !allowedHosts().has(hostHeader)) {
    throw new HttpError(403, 'CreateCode only answers requests addressed to localhost.', 'bad_host')
  }
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
  }
  const match = /^\/preview\/([A-Za-z0-9_-]{16,64})(\/.*)?$/.exec(rawPath)
  if (!match) throw new HttpError(404, 'Not found.', 'not_found')
  const sessionToken = previewTokens.get(match[1])
  const record = sessionToken ? sessions.get(sessionToken) : null
  if (!record || Date.now() - record.created > SESSION_TTL) {
    previewTokens.delete(match[1])
    throw new HttpError(401, 'This preview link expired. Reopen the preview from CreateCode.', 'preview_expired')
  }
  let relative
  try {
    relative = decodeURIComponent(match[2] ?? '/')
  } catch {
    throw new HttpError(400, 'That path is not valid.', 'invalid_path')
  }
  if (relative.endsWith('/')) relative += 'index.html'
  let target = await resolveWorkspacePath(relative, { allowRoot: false })
  let info = await stat(target.absolute).catch(() => null)
  if (info?.isDirectory()) {
    target = await resolveWorkspacePath(`${relative}/index.html`, { allowRoot: false })
    info = await stat(target.absolute).catch(() => null)
  }
  if (!info?.isFile()) throw new HttpError(404, `Not found: ${relative}`, 'not_found')
  res.setHeader('X-Frame-Options', 'SAMEORIGIN')
  res.setHeader('Content-Security-Policy', PREVIEW_CSP)
  streamFile(req, res, target.absolute, info.size, { 'Cache-Control': 'no-store' })
}

function oauthResultPage(ok, message) {
  const safe = String(message).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>CreateCode · MCP sign-in</title><style>body{margin:0;min-height:100dvh;display:grid;place-items:center;font:15px system-ui,sans-serif;background:#faf9f5;color:#1f1e1d}main{max-width:360px;padding:32px;text-align:center}h1{font-size:20px;margin:0 0 8px}p{margin:0;color:#6b6a68;line-height:1.5}.dot{width:44px;height:44px;border-radius:50%;margin:0 auto 16px;display:grid;place-items:center;color:#fff;font-size:22px;background:${ok ? '#2f9e6b' : '#c4443a'}}@media(prefers-color-scheme:dark){body{background:#141413;color:#f2f1ee}p{color:#a5a39e}}</style></head><body><main><div class="dot">${ok ? '✓' : '!'}</div><h1>${ok ? 'Signed in' : 'Sign-in failed'}</h1><p>${safe}</p></main><script>try{var c=new BroadcastChannel('createcode-mcp-oauth');c.postMessage({ok:${ok ? 'true' : 'false'}});c.close()}catch(e){}${ok ? 'setTimeout(function(){window.close()},900)' : ''}</script></body></html>`
}

async function handleMcpOAuthCallback(req, res, url) {
  const hostHeader = String(req.headers.host ?? '').toLowerCase()
  if (!hostHeader || !allowedHosts().has(hostHeader)) {
    throw new HttpError(403, 'CreateCode only answers requests addressed to localhost.', 'bad_host')
  }
  const send = (status, ok, message) => {
    const body = Buffer.from(oauthResultPage(ok, message))
    res.writeHead(status, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Length': body.length, 'Cache-Control': 'no-store' })
    res.end(body)
  }
  const state = url.searchParams.get('state') ?? ''
  const providerError = url.searchParams.get('error')
  if (providerError) {
    mcp.pendingAuth.take(state)
    send(400, false, url.searchParams.get('error_description') || providerError)
    return
  }
  const code = url.searchParams.get('code') ?? ''
  if (!state || !code) {
    send(400, false, 'The authorization server did not return a code.')
    return
  }
  try {
    const config = await mcp.finishAuth(state, code)
    send(200, true, `${config.name} is connected. You can close this window.`)
  } catch (error) {
    send(error instanceof HttpError ? error.status : 500, false, error instanceof Error ? error.message : 'Sign-in failed.')
  }
}

async function route(req, res) {
  const rawPath = (req.url ?? '/').split('?')[0]
  if (rawPath.startsWith('/preview/')) {
    await handlePreview(req, res, rawPath)
    return
  }
  if (rawPath === '/oauth/mcp/callback' && req.method === 'GET') {
    // The browser arrives here from the authorization server, so Sec-Fetch-Site is cross-site.
    // The one-time `state` created by an authenticated request is the CSRF protection.
    await handleMcpOAuthCallback(req, res, new URL(req.url ?? '/', `http://${req.headers.host}`))
    return
  }
  guardRequest(req)
  const url = new URL(req.url ?? '/', `http://${req.headers.host}`)
  const pathname = url.pathname
  const method = req.method ?? 'GET'

  // Extensions may answer any request first (their `request` hook), the way a middleware would.
  if (await extensionHooks.request(req, res, url)) return

  // Extension files: /ext/<id>/<path>. Same-origin module imports carry the session cookie but cannot send the
  // CSRF header, so this read-only route checks the cookie only.
  const extensionFile = /^\/ext\/([a-z0-9][a-z0-9_-]{1,63})\/(.+)$/.exec(pathname)
  if (extensionFile) {
    requireSession(req)
    await serveExtensionFile(req, res, extensionFile[1], extensionFile[2])
    return
  }

  if (pathname === '/api/health') {
    if (method !== 'GET') throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    const distReady = await stat(path.join(DIST, 'index.html'))
      .then((info) => info.isFile())
      .catch(() => false)
    json(res, 200, {
      ok: true,
      app: 'createcode',
      version: VERSION,
      pid: process.pid,
      port,
      dataDir: DATA_DIR,
      dist: distReady,
      startedAt: new Date(startedAt).toISOString(),
    })
    return
  }

  if (pathname === '/api/session') {
    if (method !== 'POST' && method !== 'GET') throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    purgeSessions()
    const existing = sessionFrom(req)
    if (method === 'POST') {
      if (existing) {
        json(res, 200, { authenticated: true, csrf: existing.csrf })
        return
      }
      const session = createSession(res)
      json(res, 200, { authenticated: true, csrf: session.csrf })
      return
    }
    if (!existing) {
      json(res, 200, { authenticated: false, csrf: '' })
      return
    }
    json(res, 200, { authenticated: true, csrf: existing.csrf })
    return
  }

  if (pathname.startsWith('/api/')) {
    const session = requireSession(req)
    if (!['GET', 'HEAD'].includes(method)) requireCsrf(req, session)

    if (pathname === '/api/state' && method === 'GET') {
      json(res, 200, await buildStatePayload())
      return
    }

    if (pathname === '/api/skills' && method === 'GET') {
      json(res, 200, { skills: await listSkills() })
      return
    }

    if (pathname === '/api/skills/upload' && method === 'POST') {
      const body = await readJson(req, 12 * 1024 * 1024)
      const installed = await installSkillUpload(body.files)
      json(res, 201, { installed, skills: await listSkills() })
      return
    }

    if (pathname === '/api/skills/npm' && method === 'POST') {
      const body = await readJson(req, 16 * 1024)
      const installed = await installSkillFromNpm(body.spec)
      json(res, 201, { installed, skills: await listSkills() })
      return
    }

    if (pathname === '/api/skills/read' && method === 'POST') {
      const body = await readJson(req, 16 * 1024)
      json(res, 200, await readSkill(body.name, body.file))
      return
    }

    const skillRoute = /^\/api\/skills\/([a-z0-9][a-z0-9._-]{0,63})(?:\/(enabled))?$/.exec(pathname)
    if (skillRoute) {
      const [, skillName, action] = skillRoute
      if (action === 'enabled' && method === 'PUT') {
        const body = await readJson(req, 4 * 1024)
        await setSkillEnabled(skillName, body.enabled === true)
        json(res, 200, { skills: await listSkills() })
        return
      }
      if (!action && method === 'DELETE') {
        await removeSkill(skillName)
        json(res, 200, { skills: await listSkills() })
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/extensions' && method === 'GET') {
      json(res, 200, await listExtensions())
      return
    }

    if (pathname === '/api/extensions/events' && method === 'GET') {
      streamHeaders(res)
      res.write('retry: 1500\n\n')
      const send = (event) => {
        if (!res.writableEnded) res.write(`data: ${JSON.stringify(event)}\n\n`)
      }
      const unsubscribe = subscribeExtensionEvents(send)
      const keepAlive = setInterval(() => {
        if (!res.writableEnded) res.write(': keep-alive\n\n')
      }, 25_000)
      keepAlive.unref?.()
      await new Promise((resolve) => {
        res.on('close', () => {
          clearInterval(keepAlive)
          unsubscribe()
          resolve()
        })
      })
      return
    }

    // Install: { archive: <base64 .cce>, enable?: boolean }. Enabling is the person's explicit trust decision.
    if (pathname === '/api/extensions' && method === 'POST') {
      const body = await readJson(req, 380 * 1024 * 1024)
      if (typeof body.archive !== 'string' || body.archive.length < 8) {
        throw new HttpError(400, 'An .cce archive is required.', 'missing_extension_archive')
      }
      json(res, 201, await installArchive(Buffer.from(body.archive, 'base64'), { enable: body.enable === true }))
      return
    }

    // Build an .cce from { manifest, files } without installing it (the in-app editor's "Download").
    if (pathname === '/api/extensions/build' && method === 'POST') {
      const body = await readJson(req, 64 * 1024 * 1024)
      const files = {}
      for (const [name, value] of Object.entries(body.files ?? {})) {
        files[name] = typeof value === 'string' ? value : Buffer.from(String(value?.base64 ?? ''), 'base64')
      }
      json(res, 200, { archive: buildArchive(body.manifest, files).toString('base64') })
      return
    }

    if (pathname === '/api/extensions/new' && method === 'POST') {
      const body = await readJson(req, 64 * 1024)
      json(res, 201, await createExtension({ id: String(body.id ?? ''), name: String(body.name ?? ''), template: String(body.template ?? 'hello') }))
      return
    }

    if (pathname === '/api/extensions/reload' && method === 'POST') {
      json(res, 200, await reloadExtensions())
      return
    }

    if (pathname === '/api/extensions/proxy' && method === 'POST') {
      json(res, 200, await proxyRequest(await readJson(req, 64 * 1024 * 1024)))
      return
    }

    if (pathname === '/api/extensions/restart' && method === 'POST') {
      json(res, 200, { ok: true })
      scheduleRestart()
      return
    }

    const extensionRoute = /^\/api\/extensions\/([a-z0-9][a-z0-9_-]{1,63})(?:\/(enabled|trust|anomaly|sandbox|export|icon|storage|logs|reload|rpc|x)(?:\/(.*))?)?$/.exec(pathname)
    if (extensionRoute) {
      const [, extensionId, action, rest = ''] = extensionRoute
      if (!action && method === 'DELETE') {
        json(res, 200, await uninstallExtension(extensionId, { removeData: url.searchParams.get('data') === '1' }))
        return
      }
      if (action === 'enabled' && method === 'PUT') {
        const body = await readJson(req, 64 * 1024)
        json(res, 200, await setExtensionEnabled(extensionId, body.enabled))
        return
      }
      if (action === 'trust' && method === 'PUT') {
        const body = await readJson(req, 64 * 1024)
        json(res, 200, await setExtensionTrust(extensionId, body.trust, { confirm: typeof body.confirm === 'string' ? body.confirm : undefined }))
        return
      }
      if (action === 'anomaly' && method === 'POST') {
        json(res, 200, await reportAnomaly(extensionId, await readJson(req, 16 * 1024)))
        return
      }
      if (action === 'anomaly' && method === 'DELETE') {
        clearAnomalies(extensionId)
        json(res, 200, { ok: true })
        return
      }
      if (action === 'sandbox' && method === 'GET') {
        await serveSandboxFrame(req, res, extensionId, url.searchParams)
        return
      }
      if (action === 'export' && method === 'GET') {
        json(res, 200, { archive: (await exportExtension(extensionId)).toString('base64') })
        return
      }
      if (action === 'icon' && method === 'GET') {
        await extensionIcon(req, res, extensionId)
        return
      }
      if (action === 'storage') {
        if (method === 'GET') {
          json(res, 200, { value: await getStorage(extensionId) })
          return
        }
        if (method === 'PUT') {
          const body = await readJson(req, 9 * 1024 * 1024)
          json(res, 200, { value: await setStorage(extensionId, body.value) })
          return
        }
      }
      if (action === 'logs' && method === 'GET') {
        json(res, 200, { logs: extensionLogs(extensionId) })
        return
      }
      if (action === 'reload' && method === 'POST') {
        json(res, 200, await reloadExtensions(extensionId))
        return
      }
      if (action === 'rpc' || action === 'x') {
        await handleExtensionRoute(req, res, extensionId, action, rest, { readJson, json })
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/settings' && method === 'PATCH') {
      const state = await loadState()
      const patch = await readJson(req)
      const settings = sanitizeSettings(patch, state.settings ?? {})
      await saveSettings(settings)
      json(res, 200, { settings })
      return
    }

    if (pathname === '/api/chats' && method === 'PUT') {
      const payload = await readJson(req, 40 * 1024 * 1024)
      const chats = sanitizeChats(payload)
      await saveChats(chats)
      json(res, 200, { sessions: chats.sessions.length, activeId: chats.activeId })
      return
    }

    if (pathname === '/api/migrate' && method === 'POST') {
      const payload = await readJson(req, 32 * 1024 * 1024)
      const result = await migrateLegacy(payload)
      json(res, 200, { ...result, state: await buildStatePayload() })
      return
    }

    if (pathname === '/api/providers' && method === 'GET') {
      const state = await loadState()
      json(res, 200, { providers: await providerList(state.settings ?? {}) })
      return
    }

    if (pathname === '/api/models' && method === 'GET') {
      await handleProviderModels(res, url)
      return
    }

    if (pathname.startsWith('/api/providers/') && pathname.endsWith('/key')) {
      const provider = providerFromPath(pathname, '/api/providers/')
      const body = await readJson(req)
      if (method === 'PUT') {
        const key = String(body.apiKey ?? '')
        const formatError = validateKeyFormat(provider, key)
        if (formatError) throw new HttpError(400, formatError, 'invalid_key_format')
        const result = await setProviderSecret(provider, key)
        json(res, 200, result)
        return
      }
      if (method === 'DELETE') {
        const result = await setProviderSecret(provider, '')
        json(res, 200, result)
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/search/key') {
      const body = await readJson(req)
      if (method === 'PUT') {
        json(res, 200, await setSearchSecret(String(body.apiKey ?? '')))
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname.startsWith('/api/deploy/credentials/')) {
      const provider = pathname.slice('/api/deploy/credentials/'.length)
      if (!['cloudflare', 'netlify', 'vercel'].includes(provider)) {
        throw new HttpError(400, 'Unknown deploy provider.', 'bad_deploy_provider')
      }
      if (method === 'PUT') {
        const body = await readJson(req)
        json(res, 200, await setDeploySecret(provider, body))
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/deploy/status' && method === 'GET') {
      const { secrets } = await loadSecretsSafe()
      json(res, 200, { tools: await deployToolStatus(), secrets: secretSummary(secrets).deploy })
      return
    }

    if (pathname === '/api/deploy/detect' && method === 'POST') {
      const body = await readJson(req, 16 * 1024)
      json(res, 200, { project: await detectProject(body.path) })
      return
    }

    if (pathname === '/api/deploy' && method === 'POST') {
      await handleDeploy(req, res)
      return
    }

    if (pathname === '/api/terminal/run' && method === 'POST') {
      await handleTerminalRun(req, res)
      return
    }

    if (pathname === '/api/llm' && method === 'POST') {
      await handleLlm(req, res)
      return
    }

    if (pathname === '/api/workspaces') {
      if (method === 'GET') {
        json(res, 200, await workspacePayload())
        return
      }
      if (method === 'POST') {
        const body = await readJson(req)
        const found = await discoverWorkspace(String(body.path ?? ''))
        const entry = await addWorkspace(found.path)
        json(res, 200, { workspace: await workspacePayload(), entry })
        return
      }
      if (method === 'DELETE') {
        const target = url.searchParams.get('path')
        if (target) await removeWorkspace(target)
        else await forgetWorkspace()
        json(res, 200, await workspacePayload())
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/mcp' && method === 'GET') {
      json(res, 200, { servers: mcp.list() })
      return
    }

    if (pathname === '/api/mcp' && method === 'PUT') {
      const body = await readJson(req, 512 * 1024)
      const incoming = Array.isArray(body.servers) ? body.servers.slice(0, 30) : []
      const previous = new Map((await getMcpServers()).map((item) => [item.id, item]))
      const seen = new Set()
      const configs = incoming.map((item) => {
        let config = sanitizeServerConfig(item, previous.get(item?.id))
        let suffix = 2
        const base = config.id
        while (seen.has(config.id)) config = { ...config, id: `${base}-${suffix++}` }
        seen.add(config.id)
        return config
      })
      await saveMcpServers(configs)
      // Tokens belong to one server URL: drop them when the server is removed, moved, or OAuth is turned off.
      for (const [id, old] of previous) {
        const next = configs.find((config) => config.id === id)
        if (!next || next.url !== old.url || !next.oauth?.enabled) await mcp.authStore.delete(id).catch(() => undefined)
      }
      await mcp.setConfigs(configs)
      for (const config of configs) {
        const runtime = mcp.runtime.get(config.id)
        if (config.enabled && (!runtime || runtime.status === 'disconnected')) void mcp.connect(config.id)
        if (!config.enabled && runtime?.status === 'connected') await mcp.disconnect(config.id)
      }
      json(res, 200, { servers: mcp.list() })
      return
    }

    const mcpRoute = /^\/api\/mcp\/([a-z0-9][a-z0-9-]{0,39})\/(connect|disconnect|refresh)$/.exec(pathname)
    if (mcpRoute && method === 'POST') {
      const [, id, action] = mcpRoute
      if (action === 'connect') await mcp.connect(id)
      else if (action === 'disconnect') await mcp.disconnect(id)
      else await mcp.refresh(id)
      json(res, 200, { servers: mcp.list() })
      return
    }

    const mcpAuthRoute = /^\/api\/mcp\/([a-z0-9][a-z0-9-]{0,39})\/(authorize|logout)$/.exec(pathname)
    if (mcpAuthRoute && method === 'POST') {
      const [, id, action] = mcpAuthRoute
      if (action === 'authorize') {
        const redirectUri = `http://${req.headers.host}/oauth/mcp/callback`
        json(res, 200, await mcp.startAuth(id, redirectUri))
      } else {
        await mcp.signOut(id)
        json(res, 200, { servers: mcp.list() })
      }
      return
    }

    if (pathname === '/api/mcp/call' && method === 'POST') {
      const body = await readJson(req, 4 * 1024 * 1024)
      const { toolsChanged, ...result } = await mcp.callTool(String(body.server ?? ''), String(body.tool ?? ''), body.args ?? {})
      json(res, 200, { result, ...(toolsChanged ? { toolsChanged } : {}) })
      return
    }

    // Live MCP updates (status, tool list, reconnects). Pushed when something changes — nothing polls.
    if (pathname === '/api/mcp/events' && method === 'GET') {
      streamHeaders(res)
      res.write('retry: 1500\n\n')
      const send = (event) => {
        if (!res.writableEnded) res.write(`data: ${JSON.stringify(event)}\n\n`)
      }
      const unsubscribe = mcp.subscribe(send)
      // Comment lines keep proxies and idle-timeouts from closing a quiet stream; they carry no data.
      const keepAlive = setInterval(() => {
        if (!res.writableEnded) res.write(': keep-alive\n\n')
      }, 25_000)
      keepAlive.unref?.()
      const close = () => {
        clearInterval(keepAlive)
        unsubscribe()
      }
      await new Promise((resolve) => {
        res.on('close', () => {
          close()
          resolve()
        })
      })
      return
    }

    if (pathname === '/api/workspaces/browse') {
      if (method === 'GET') {
        json(res, 200, await browseDirectories(url.searchParams.get('path') ?? ''))
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/workspace/tree' && method === 'GET') {
      const depth = Number(url.searchParams.get('depth') ?? 3)
      const showHidden = url.searchParams.get('hidden') === '1'
      const result = await listTree(url.searchParams.get('path') ?? '', { depth, showHidden })
      json(res, 200, { ...result, workspace: await workspacePayload() })
      return
    }

    if (pathname === '/api/workspace/file') {
      if (method === 'GET') {
        const file = await readWorkspaceFile(url.searchParams.get('path') ?? '')
        json(res, 200, file)
        return
      }
      if (method === 'PUT') {
        const body = await readJson(req, 20 * 1024 * 1024)
        const result = await writeWorkspaceFile(String(body.path ?? ''), String(body.content ?? ''))
        json(res, 200, result)
        return
      }
      if (method === 'POST') {
        const body = await readJson(req, 8 * 1024 * 1024)
        const action = String(body.action ?? 'create')
        if (action === 'create') {
          const result = await createWorkspaceEntry(
            String(body.path ?? ''),
            body.type === 'dir' ? 'dir' : 'file',
            String(body.content ?? ''),
          )
          json(res, 200, result)
          return
        }
        if (action === 'rename') {
          const result = await renameWorkspaceEntry(String(body.from ?? ''), String(body.to ?? ''))
          json(res, 200, result)
          return
        }
        if (action === 'delete') {
          const result = await deleteWorkspaceEntry(String(body.path ?? ''))
          json(res, 200, result)
          return
        }
        throw new HttpError(400, 'Unknown file action.', 'bad_action')
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/workspace/edit' && method === 'POST') {
      const body = await readJson(req, 20 * 1024 * 1024)
      const result = await editWorkspaceFile(
        String(body.path ?? ''),
        String(body.oldText ?? ''),
        String(body.newText ?? ''),
        { replaceAll: body.replaceAll === true },
      )
      json(res, 200, result)
      return
    }

    if (pathname === '/api/preview/token' && method === 'GET') {
      json(res, 200, { token: previewTokenFor(session.token) })
      return
    }

    if (pathname === '/api/workspace/instructions' && method === 'GET') {
      json(res, 200, await readProjectInstructions())
      return
    }

    const checkpointRoute = /^\/api\/checkpoints\/([A-Za-z0-9_-]{1,120})(\/restore)?$/.exec(pathname)
    if (checkpointRoute) {
      const [, checkpointId, restore] = checkpointRoute
      if (!restore && method === 'GET') {
        const summary = await checkpointSummary(checkpointId)
        if (!summary) throw new HttpError(404, 'This checkpoint has expired or does not exist.', 'checkpoint_missing')
        json(res, 200, summary)
        return
      }
      if (restore && method === 'POST') {
        const body = await readJson(req, 64 * 1024).catch(() => ({}))
        const paths = Array.isArray(body?.paths)
          ? body.paths.filter((value) => typeof value === 'string').slice(0, 200)
          : null
        json(res, 200, await restoreCheckpoint(checkpointId, paths && paths.length > 0 ? paths : null))
        return
      }
      throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
    }

    if (pathname === '/api/workspace/root' && method === 'GET') {
      const root = await workspaceRoot()
      json(res, 200, { root, workspace: await workspacePayload() })
      return
    }

    if (pathname === '/api/git' && method === 'GET') {
      json(res, 200, await gitSummary())
      return
    }

    if (pathname === '/api/git' && method === 'POST') {
      const body = await readJson(req)
      const result = await runGit(String(body.action ?? 'status'), body.args ?? {}, {
        mode: body.mode === 'plan' ? 'plan' : 'build',
      })
      json(res, 200, result)
      return
    }

    if (pathname === '/api/tools/execute' && method === 'POST') {
      const body = await readJson(req, Infinity)
      const name = String(body.name ?? '')
      if (!TOOL_NAMES.has(name) || name === 'subagent' || name === 'skill' || name === 'ask_question' || name === 'todo_write') {
        throw new HttpError(400, `Unknown tool: ${name}`, 'unknown_tool')
      }
      const mode = body.mode === 'plan' ? 'plan' : 'build'
      const exec = { name, mode, args: body.args ?? {} }
      const before = await extensionHooks.toolBefore(exec)
      let result =
        before.result ??
        (await executeTool(name, before.args ?? {}, {
          mode,
          checkpoint: typeof body.checkpoint === 'string' ? body.checkpoint : '',
        }))
      result = await extensionHooks.toolAfter({ ...exec, args: before.args }, result)
      json(res, 200, { name, result })
      return
    }

    if (pathname === '/api/shell' && method === 'POST') {
      const body = await readJson(req, 2 * 1024 * 1024)
      json(res, 200, await runShell(String(body.command ?? ''), {
        mode: body.mode === 'plan' ? 'plan' : 'build',
        timeoutMs: body.timeoutMs,
      }))
      return
    }

    if (pathname === '/api/reset' && method === 'POST') {
      const body = await readJson(req)
      const scope = String(body.scope ?? '')
      if (scope === 'history') {
        await saveChats({ sessions: [], activeId: null })
      } else if (scope === 'secrets') {
        await resetSecrets()
      } else if (scope === 'settings') {
        await saveSettings({})
      } else if (scope === 'all') {
        await resetAll({ keepMaster: true })
      } else {
        throw new HttpError(400, 'Unknown reset scope.', 'bad_scope')
      }
      json(res, 200, await buildStatePayload())
      return
    }

    if (pathname === '/api/export' && method === 'GET') {
      const state = await loadState()
      json(res, 200, {
        app: 'createcode',
        version: VERSION,
        exportedAt: new Date().toISOString(),
        settings: state.settings,
        chats: state.chats,
        workspaces: state.workspaces,
      })
      return
    }

    if (pathname === '/api/shutdown' && method === 'POST') {
      json(res, 200, { ok: true })
      setTimeout(() => process.kill(process.pid, 'SIGTERM'), 100).unref()
      return
    }

    throw new HttpError(404, 'Unknown API route.', 'not_found')
  }

  if (method !== 'GET' && method !== 'HEAD') {
    throw new HttpError(405, 'Method not allowed.', 'method_not_allowed')
  }
  if (pathname === '/preview-host.html') {
    // Hosts model-written pages inside a sandboxed iframe (opaque origin: no cookies, no
    // access to CreateCode). It needs CDN scripts and inline code, so it gets its own CSP.
    res.removeHeader('X-Frame-Options')
    res.setHeader(
      'Content-Security-Policy',
      [
        "default-src 'none'",
        "script-src * 'unsafe-inline' 'unsafe-eval' data: blob:",
        "style-src * 'unsafe-inline' data:",
        'img-src * data: blob:',
        'media-src * data: blob:',
        'font-src * data:',
        'connect-src https: wss: data: blob:',
        "frame-ancestors 'self'",
      ].join('; '),
    )
  }
  await serveStatic(req, res, DIST, pathname, { transform: transformAppFile })
}

const startedAt = Date.now()

async function handler(req, res) {
  securityHeaders(res, { extended: extensionsActive() })
  try {
    await route(req, res)
  } catch (error) {
    if (res.headersSent) {
      res.destroy()
      return
    }
    if (!(error instanceof HttpError)) {
      console.error(`[createcode] ${clientIp(req)} ${req.method} ${req.url}`)
      console.error(error)
    }
    sendError(res, error)
  }
}

async function findPort(start) {
  for (let candidate = start; candidate < start + 30; candidate += 1) {
    const free = await new Promise((resolve) => {
      const probe = http.createServer()
      probe.once('error', () => resolve(false))
      probe.once('listening', () => probe.close(() => resolve(true)))
      probe.listen(candidate, '127.0.0.1')
    })
    if (free) return candidate
  }
  throw new Error(`No free port found between ${start} and ${start + 29}.`)
}

/** Restarts the daemon (needed after server patches change). The desktop app restarts its own daemon when it exits. */
function scheduleRestart() {
  setTimeout(() => {
    if (process.env.ELECTRON_RUN_AS_NODE === '1') {
      process.kill(process.pid, 'SIGTERM')
      return
    }
    const helper = `
      const [pid, port, boot, daemon] = process.argv.slice(1)
      const { spawn } = require('node:child_process')
      const started = Date.now()
      const wait = () => {
        let alive = true
        try { process.kill(Number(pid), 0) } catch { alive = false }
        if (alive && Date.now() - started < 20000) return setTimeout(wait, 120)
        spawn(process.execPath, ['--import', boot, daemon, '--port=' + port], { detached: true, stdio: 'ignore' }).unref()
      }
      wait()
    `
    spawn(process.execPath, ['-e', helper, String(process.pid), String(port), pathToFileURL(path.join(HERE, 'lib', 'ext-boot.mjs')).href, path.join(HERE, 'daemon.mjs')], {
      detached: true,
      stdio: 'ignore',
      env: process.env,
    }).unref()
    process.kill(process.pid, 'SIGTERM')
  }, 200).unref()
}

export async function startServer({ port: requested = 4174 } = {}) {
  await mkdir(DATA_DIR, { recursive: true, mode: 0o700 })
  // Scan extensions before listening so the very first page is served with the right CSP and patches.
  await prepareExtensions(VERSION).catch((error) => console.error('[createcode] extensions scan failed', error))
  mcp.getCwd = async () => (await workspaceRoot().catch(() => '')) || os.homedir()
  // OAuth clients and tokens live in the encrypted secrets file, never in state.json.
  mcp.authStore = {
    get: async (id) => (await loadSecrets()).mcpOAuth?.[id] ?? null,
    set: async (id, value) => {
      const secrets = await loadSecrets()
      await saveSecrets({ ...secrets, mcpOAuth: { ...(secrets.mcpOAuth ?? {}), [id]: value } })
    },
    delete: async (id) => {
      const secrets = await loadSecrets()
      if (!secrets.mcpOAuth?.[id]) return
      const { [id]: _removed, ...rest } = secrets.mcpOAuth
      await saveSecrets({ ...secrets, mcpOAuth: rest })
    },
  }
  port = requested === 0 ? await findPort(4174) : requested
  const server = http.createServer((req, res) => {
    handler(req, res)
  })
  server.keepAliveTimeout = 65_000
  server.headersTimeout = 70_000
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, host, resolve)
  })

  const shutdown = async (signal) => {
    console.log(`[createcode] ${signal} received, shutting down.`)
    server.close()
    await extensionHooks.shutdown().catch(() => undefined)
    await mcp.shutdown().catch(() => undefined)
    process.exit(0)
  }
  process.on('SIGTERM', () => void shutdown('SIGTERM'))
  process.on('SIGINT', () => void shutdown('SIGINT'))
  process.on('uncaughtException', (error) => console.error('[createcode] uncaught exception', error))
  process.on('unhandledRejection', (error) => console.error('[createcode] unhandled rejection', error))

  const url = `http://${host}:${port}`
  console.log(`[createcode] daemon listening on ${url}`)
  console.log(`[createcode] data: ${DATA_DIR}`)
  console.log(`[createcode] dist: ${DIST}`)
  // Probe the user's shell only after the port is printed: a slow or hanging shell profile must never keep the app from loading.
  await repairProcessEnv()
  await mcp.setConfigs(await getMcpServers())
  void mcp.connectAll().catch(() => undefined)
  await startExtensions(VERSION).catch((error) => console.error('[createcode] extensions failed to start', error))
  await extensionHooks.ready()
  return { server, url, port }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2)
  if (!globalThis.__createcodeServerPatches && process.env.CREATECODE_PRELOADED !== '1') {
    // Started as `node server/daemon.mjs` without the preload: run again with it so extension patches can
    // reach the daemon's own modules. The desktop app already passes --import.
    const child = spawn(
      process.execPath,
      ['--import', pathToFileURL(path.join(HERE, 'lib', 'ext-boot.mjs')).href, fileURLToPath(import.meta.url), ...args],
      { stdio: 'inherit', env: { ...process.env, CREATECODE_PRELOADED: '1' } },
    )
    for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => child.kill(signal))
    child.on('exit', (code) => process.exit(code ?? 0))
  } else {
    const portArg = args.find((value) => value.startsWith('--port='))
    const parsedPort = portArg ? Number(portArg.split('=')[1]) : 4174
    startServer({ port: parsedPort }).catch((error) => {
      console.error(error)
      process.exit(1)
    })
  }
}
