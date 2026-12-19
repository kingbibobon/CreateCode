import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import {
  ArrowDownToLine,
  Bot,
  Check,
  ChevronDown,
  Cloud,
  Command,
  Cpu,
  Download,
  Eye,
  EyeOff,
  FilePenLine,
  FilePlus2,
  FileSearch,
  FileText,
  FolderTree,
  FolderUp,
  GitBranch,
  Globe2,
  HardDrive,
  Info,
  Link2,
  LockKeyhole,
  Monitor,
  Moon,
  Package,
  Palette,
  Pencil,
  RefreshCw,
  Rocket,
  RotateCcw,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  CircleHelp,
  SquareTerminal,
  Sun,
  Terminal,
  Trash2,
  Upload,
  Wrench,
  X,
  ListChecks,
} from 'lucide-react'
import type { CustomCommand, DeployProviderId, Effort, InstalledSkill, ModelInfo, ProviderId, SearchProvider, BuiltinToolName } from '../types'
import type { LucideIcon } from 'lucide-react'
import { EFFORT_LABELS, PROVIDERS, PROVIDER_MAP } from '../data/providers'
import { useSkills } from '../store/skills'
import {
  DEFAULT_SYSTEM_PROMPT,
  activeModelId,
  providerHasCredentials,
  useSettings,
} from '../store/settings'
import { useActiveModel, useModelCatalog } from '../store/models'
import { useUi } from '../store/ui'
import { useChats, exportChats, importChats } from '../store/chats'
import { useWorkspace } from '../store/workspace'
import { stopAllRuns } from '../agent'
import { applySnapshot } from '../lib/boot'
import { executeDaemonTool, resetScope } from '../lib/daemon'
import { effortOptions, reasoningSummary } from '../lib/reasoning'
import { scopeGatewayModels } from '../lib/gateway'
import { PERMISSION_MODES, permissionMode, permissionTools } from '../lib/permissions'
import { CUSTOM_COMMAND_NAME, MAX_CUSTOM_COMMANDS, RESERVED_COMMANDS } from '../lib/custom-commands'
import { requestNotifyPermission } from '../lib/notify'
import { cn, formatBytes } from '../lib/utils'
import { LogoMark } from './Logo'
import { useMcp } from '../store/mcp'
import { useUiRegistry } from '../extensions/registry'
import { Modal, Segmented, Spinner, Switch } from './ui'

type TabDef = { id: string; label: string; icon: typeof Info; description: string; disabled?: boolean; soon?: boolean }
const TABS: readonly TabDef[] = [
  { id: 'general', label: 'General', icon: SlidersHorizontal, description: 'Permissions, appearance and conversation display.' },
  { id: 'models', label: 'Models', icon: Cpu, description: 'Providers, encrypted keys, live models and reasoning defaults.' },
  { id: 'tools', label: 'Tools', icon: Wrench, description: 'What CreateCode can do on this machine, and when it must ask.' },
  { id: 'commands', label: 'Commands', icon: Command, description: 'Custom slash prompts you can run from the composer.' },
  { id: 'search', label: 'Search', icon: Globe2, description: 'Give the agent current web results with your own key.' },
  { id: 'skills', label: 'Skills', icon: Sparkles, description: 'Skill folders the agent loads on demand: upload a folder or install from npm.' },
  { id: 'mcp', label: 'MCP', icon: Link2, description: 'Model Context Protocol servers now have their own panel, with OAuth sign-in and local, HTTP and SSE connections.' },
  { id: 'deploy', label: 'Deploy', icon: Rocket, description: 'Hosting credentials and command-line tools.' },
  { id: 'appearance', label: 'Appearance', icon: Palette, description: 'Theme and interface preferences.' },
  { id: 'about', label: 'About', icon: Info, description: 'Local storage, history and reset controls.' },
]

const fieldClass = 'adw-entry w-full'

function Label({ children, hint }: { children: ReactNode; hint?: string }) {
  return (
    <div className="mb-1 flex items-baseline justify-between gap-3">
      <span className="text-[13px] font-semibold text-ink">{children}</span>
      {hint && <span className="text-[12px] text-muted">{hint}</span>}
    </div>
  )
}

function SettingsSection({
  title,
  description,
  children,
  action,
}: {
  title: string
  description?: string
  children: ReactNode
  action?: ReactNode
}) {
  return (
    <section className="mx-5 my-5 sm:mx-8">
      <div className="mb-2 flex items-start justify-between gap-3 px-1">
        <div className="min-w-0">
          <h3 className="adw-heading">{title}</h3>
          {description && <p className="mt-1 max-w-[620px] text-[13px] leading-relaxed text-muted">{description}</p>}
        </div>
        {action && <div className="shrink-0">{action}</div>}
      </div>
      <div className="adw-boxed p-4">{children}</div>
    </section>
  )
}

function PasswordInput({
  value,
  onChange,
  placeholder,
  disabled,
  label,
}: {
  value: string
  onChange: (value: string) => void
  placeholder?: string
  disabled?: boolean
  label: string
}) {
  const [visible, setVisible] = useState(false)
  return (
    <div className="relative">
      <input
        type={visible ? 'text' : 'password'}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder={placeholder}
        disabled={disabled}
        autoComplete="off"
        spellCheck={false}
        aria-label={label}
        className={cn(fieldClass, 'pr-10 font-mono text-[12px]')}
      />
      <button
        type="button"
        onClick={() => setVisible((current) => !current)}
        className="adw-icon-btn adw-icon-btn-sm absolute right-1 top-1/2 -translate-y-1/2"
        aria-label={visible ? 'Hide secret' : 'Show secret'}
        tabIndex={-1}
      >
        {visible ? <EyeOff size={16} /> : <Eye size={16} />}
      </button>
    </div>
  )
}

const NO_MODELS: ModelInfo[] = []

function tokenLabel(value?: number) {
  if (!value) return ''
  return value >= 1000 ? `${Math.round(value / 1000)}k` : String(value)
}

const KEY_FORMATS: Record<string, { prefix: string; label: string }> = {
  openrouter: { prefix: 'sk-or-', label: 'OpenRouter' },
  anthropic: { prefix: 'sk-ant-', label: 'Anthropic' },
  google: { prefix: 'AIza', label: 'Google' },
  groq: { prefix: 'gsk_', label: 'Groq' },
  xai: { prefix: 'xai-', label: 'xAI' },
}

function ProviderCard({
  providerId,
  open,
  onToggle,
}: {
  providerId: ProviderId
  open: boolean
  onToggle: () => void
}) {
  const settings = useSettings()
  const selectModel = useSettings((state) => state.selectModel)
  const updateProvider = useSettings((state) => state.updateProvider)
  const saveProviderKey = useSettings((state) => state.saveProviderKey)
  const notify = useUi((state) => state.notify)
  const askConfirm = useUi((state) => state.askConfirm)
  const fetchModels = useModelCatalog((state) => state.fetchModels)
  const models = useModelCatalog((state) => state.byProvider[providerId]) ?? NO_MODELS
  const loading = useModelCatalog((state) => Boolean(state.loading[providerId]))
  const error = useModelCatalog((state) => state.errors[providerId] ?? '')
  const note = useModelCatalog((state) => state.notes[providerId] ?? '')
  const source = useModelCatalog((state) => state.source[providerId] ?? '')
  const [keyDraft, setKeyDraft] = useState('')
  const [manual, setManual] = useState('')
  const [saving, setSaving] = useState(false)

  const preset = PROVIDER_MAP[providerId]
  const status = settings.providerStatus.find((entry) => entry.id === providerId)
  const configured = providerHasCredentials(settings, providerId)
  const isActive = settings.provider === providerId
  const baseUrl = settings.providers[providerId]?.baseUrl ?? ''
  const keyHint = status?.hint ?? ''
  const activeModel = activeModelId(settings)
  const currentModel = models.find((model) => model.id === activeModel)
  const visibleModels = useMemo(
    () =>
      providerId === 'custom'
        ? scopeGatewayModels(models, isActive ? activeModel : '')
        : models,
    [providerId, models, isActive, activeModel],
  )

  useEffect(() => {
    if (!open || !configured) return
    const timer = window.setTimeout(() => void fetchModels(providerId), 400)
    return () => window.clearTimeout(timer)
  }, [open, configured, providerId, baseUrl, fetchModels])

  const saveKey = async () => {
    const key = keyDraft.trim()
    if (!key) {
      notify(`Paste a ${preset.name} API key first.`, 'error')
      return
    }
    const expected = KEY_FORMATS[providerId]
    if (expected && !key.startsWith(expected.prefix)) {
      let hint = ''
      if (providerId === 'openrouter' && key.startsWith('sk-')) {
        hint = ' (looks like a DeepSeek or OpenAI key). If you are using DeepSeek, please paste it under DeepSeek instead.'
      }
      notify(`A key for ${expected.label} must start with "${expected.prefix}"${hint}`, 'error')
      return
    }
    setSaving(true)
    try {
      await saveProviderKey(providerId, key)
      setKeyDraft('')
      notify(`${preset.name} key saved and encrypted.`, 'success')
      void fetchModels(providerId, true)
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not save that key.', 'error')
    } finally {
      setSaving(false)
    }
  }

  const clearKey = async () => {
    const confirmed = await askConfirm({
      title: `Remove the ${preset.name} key?`,
      body: 'The encrypted key is deleted from this computer. You can add it again at any time.',
      confirmLabel: 'Remove key',
      tone: 'danger',
    })
    if (!confirmed) return
    try {
      await saveProviderKey(providerId, '')
      notify(`${preset.name} key removed.`, 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not remove that key.', 'error')
    }
  }

  const activate = async () => {
    if (visibleModels.length === 0) {
      const loaded = await fetchModels(providerId, true)
      if (loaded[0]) selectModel(providerId, loaded[0].id)
      else notify('No usable model was returned by this provider.', 'error')
      return
    }
    selectModel(providerId, visibleModels[0].id)
  }

  return (
    <div className={cn('rounded-[18px] border transition-colors', open ? 'border-line bg-raised/25' : 'border-line bg-panel')}>
      <button type="button" onClick={onToggle} className="flex w-full items-center gap-3 px-3 py-2.5 text-left">
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[12px] border border-line bg-raised text-[12px] font-bold text-muted">
          {preset.name.slice(0, 1)}
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-center gap-2">
            <span className="text-[12px] font-medium text-ink">{preset.name}</span>
            {isActive && (
              <span className="rounded bg-accent-soft px-1.5 py-0.5 text-[12px] font-medium text-accent">Active</span>
            )}
          </span>
          <span
            className={cn(
              'mt-0.5 flex items-center gap-1 text-[12px]',
              configured ? 'text-success' : 'text-faint',
            )}
          >
            <span className={cn('h-1 w-1 rounded-full', configured ? 'bg-success' : 'bg-faint')} />
            {configured
              ? providerId === 'custom'
                ? 'Endpoint configured'
                : preset.keyless
                  ? 'No key needed'
                  : `Connected ${keyHint}`
              : preset.keyless
                ? 'Local endpoint'
                : 'No key'}
          </span>
        </span>
        {!open && (
          <span className="hidden max-w-[170px] truncate text-[12px] text-faint sm:block">
            {isActive && activeModel
              ? currentModel?.name ?? activeModel
              : models.length
                ? `${models.length} live models`
                : ''}
          </span>
        )}
        <ChevronDown size={14} className={cn('shrink-0 text-faint transition-transform', open && 'rotate-180')} />
      </button>

      {open && (
        <div className="border-t border-line px-3 pb-3 pt-3">
          {!preset.keyless && (
            <div className="mb-2.5">
              <Label hint={configured ? 'Saved and encrypted' : 'Required'}>API key</Label>
              <div className="flex items-center gap-1.5">
                <div className="min-w-0 flex-1">
                  <PasswordInput
                    value={keyDraft}
                    onChange={setKeyDraft}
                    placeholder={configured ? `Replace key ${keyHint}` : preset.keyHint}
                    label={`${preset.name} API key`}
                  />
                </div>
                <button
                  type="button"
                  onClick={() => void saveKey()}
                  disabled={!keyDraft.trim() || saving}
                  className="adw-btn adw-btn-suggested shrink-0"
                >
                  {saving ? <Spinner size={10} /> : <LockKeyhole size={10} />}
                  Save
                </button>
              </div>
              {configured && (
                <button
                  type="button"
                  onClick={() => void clearKey()}
                  className="mt-1.5 text-[12px] font-medium text-faint transition-colors hover:text-danger"
                >
                  Remove saved key
                </button>
              )}
            </div>
          )}

          <div className="mb-2.5">
            <Label hint={providerId === 'custom' ? 'Required' : 'Optional'}>Base URL</Label>
            <input
              value={baseUrl}
              onChange={(event) => updateProvider(providerId, { baseUrl: event.target.value })}
              placeholder={preset.baseUrl || 'https://example.com/v1'}
              spellCheck={false}
              className={cn(fieldClass, 'font-mono text-[12px]')}
            />
            <p className="mt-1 text-[12px] leading-relaxed text-faint">
              {providerId === 'custom'
                ? 'Point this at an OpenAI-compatible endpoint or proxy you control.'
                : `Leave blank for ${preset.baseUrl || 'the provider default'}. Useful for a gateway or local proxy.`}
            </p>
          </div>

          {preset.note && <p className="mb-2.5 text-[12px] leading-relaxed text-faint">{preset.note}</p>}

          <div>
            <div className="mb-1 flex items-center justify-between gap-2">
              <span className="text-[12px] font-medium text-ink">Model</span>
              <button
                type="button"
                onClick={() => void fetchModels(providerId, true)}
                disabled={!configured || loading}
                className="inline-flex items-center gap-1 text-[12px] font-medium text-faint transition-colors hover:text-ink disabled:cursor-not-allowed disabled:opacity-40"
              >
                {loading ? <Spinner size={10} /> : <RefreshCw size={10} />}
                {loading ? 'Loading' : 'Refresh live models'}
              </button>
            </div>

            {error && (
              <p className="mb-1.5 rounded-[8px] border border-danger/20 bg-danger/[0.04] px-2 py-1.5 text-[12px] leading-relaxed text-danger">
                {error}
              </p>
            )}
            {note && !error && <p className="mb-1.5 text-[12px] leading-relaxed text-faint">{note}</p>}

            {models.length > 0 ? (
              <>
                <select
                  value={isActive && visibleModels.some((model) => model.id === activeModel) ? activeModel : ''}
                  onChange={(event) => {
                    if (event.target.value) selectModel(providerId, event.target.value)
                  }}
                  className={cn(fieldClass, 'font-mono text-[12px]')}
                  aria-label={`${preset.name} model`}
                >
                  <option value="">Choose a model…</option>
                  {isActive && activeModel && !models.some((model) => model.id === activeModel) && (
                    <option value={activeModel}>{activeModel} (not listed)</option>
                  )}
                  {visibleModels.map((model) => (
                    <option key={model.id} value={model.id}>
                      {model.name || model.id}
                      {model.context ? ` · ${tokenLabel(model.context)} ctx` : ''}
                    </option>
                  ))}
                </select>
                <p className="mt-1 text-[12px] text-faint">
                  {visibleModels.length} usable chat model{visibleModels.length === 1 ? '' : 's'}
                  {source === 'catalog' ? ' from the models.dev fallback' : ' loaded live from the provider'}.
                </p>
              </>
            ) : (
              <p className="text-[12px] leading-relaxed text-faint">
                {loading
                  ? 'Loading the provider’s current models…'
                  : !configured
                    ? providerId === 'custom'
                      ? 'Set a base URL, then refresh.'
                      : preset.keyless
                        ? 'Start the local server, then refresh.'
                        : 'Add a key to load the provider’s current models.'
                    : 'No usable models were returned. You can still enter an exact model ID.'}
              </p>
            )}

            <div className="mt-2 flex items-center gap-1.5">
              <input
                value={manual}
                onChange={(event) => setManual(event.target.value)}
                placeholder="or enter a model ID"
                spellCheck={false}
                aria-label={`${preset.name} model ID`}
                className={cn(fieldClass, 'font-mono text-[12px]')}
              />
              <button
                type="button"
                onClick={() => {
                  const id = manual.trim()
                  if (!id) return
                  selectModel(providerId, id)
                  setManual('')
                }}
                disabled={!manual.trim()}
                className="inline-flex h-8 shrink-0 items-center rounded-[12px] border border-line px-2.5 text-[12px] font-medium text-ink disabled:opacity-40"
              >
                Use ID
              </button>
            </div>
          </div>

          <div className="mt-2.5 flex items-center justify-between gap-3">
            <p className="text-[12px] leading-relaxed text-faint">
              {preset.keyless
                ? 'No key is stored for this provider.'
                : configured
                  ? 'The daemon decrypts the key only when it calls the provider.'
                  : 'The key never enters the page after saving.'}
            </p>
            {configured && !isActive && (
              <button
                type="button"
                onClick={() => void activate()}
                className="shrink-0 text-[12px] font-medium text-accent hover:underline"
              >
                Use {preset.name}
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  )
}

function ModelsTab() {
  const settings = useSettings()
  const update = useSettings((state) => state.update)
  const refreshProviders = useSettings((state) => state.refreshProviders)
  const [expanded, setExpanded] = useState<ProviderId | null>(settings.provider)
  const [refreshing, setRefreshing] = useState(false)
  const active = useActiveModel()
  const efforts = effortOptions(active)
  const chosenEffort = efforts.includes(settings.effort) ? settings.effort : efforts[0]

  return (
    <>
      <SettingsSection
        title="Providers"
        description="Keys and base URLs are stored by the local daemon. Model lists are fetched live from the provider; the bundled catalog is only a fallback when the provider list cannot be reached."
        action={
          <button
            type="button"
            onClick={async () => {
              setRefreshing(true)
              try {
                await refreshProviders()
              } catch (cause) {
                useUi.getState().notify(cause instanceof Error ? cause.message : 'Could not refresh providers.', 'error')
              } finally {
                setRefreshing(false)
              }
            }}
            className="inline-flex h-7 items-center gap-1 rounded-[12px] border border-line px-2 text-[12px] font-medium text-muted hover:text-ink"
          >
            {refreshing ? <Spinner size={10} /> : <RefreshCw size={10} />}
            Refresh
          </button>
        }
      >
        <div className="mb-3 flex items-start gap-2 rounded-[12px] border border-line bg-raised/50 px-3 py-2.5">
          <ShieldCheck size={14} className="mt-0.5 shrink-0 text-success" />
          <p className="text-[12px] leading-relaxed text-muted">
            Keys are encrypted with AES-256-GCM under <code className="font-mono text-[12px]">~/.createcode</code>. The
            browser only receives a masked hint; the daemon decrypts a key in memory for the provider request.
          </p>
        </div>
        <div className="space-y-2">
          {PROVIDERS.map((provider) => (
            <ProviderCard
              key={provider.id}
              providerId={provider.id}
              open={expanded === provider.id}
              onToggle={() => setExpanded(expanded === provider.id ? null : provider.id)}
            />
          ))}
        </div>
      </SettingsSection>

      <SettingsSection
        title="Reasoning defaults"
        description="Only controls advertised by the live model are offered; an unsupported field is never sent."
      >
        {active ? (
          <div className="space-y-2.5">
            {efforts.length > 0 ? (
              <div className="flex items-center justify-between gap-4">
                <div>
                  <p className="text-[12px] font-medium text-ink">Effort</p>
                  <p className="mt-0.5 text-[12px] text-faint">
                    Options come from {active.name || active.id} · {active.apiKind}
                  </p>
                </div>
                <select
                  value={chosenEffort}
                  onChange={(event) => update({ effort: event.target.value as Effort })}
                  className="h-8 rounded-[12px] border border-line bg-panel px-2 text-[12px] text-ink outline-none"
                  aria-label="Reasoning effort"
                >
                  {efforts.map((effort) => (
                    <option key={effort} value={effort}>
                      {EFFORT_LABELS[effort].label}
                    </option>
                  ))}
                </select>
              </div>
            ) : (
              <p className="rounded-[12px] border border-line bg-raised/30 px-3 py-2.5 text-[12px] leading-relaxed text-faint">
                {reasoningSummary(active)}
              </p>
            )}
          </div>
        ) : (
          <p className="rounded-[12px] border border-line bg-raised/30 px-3 py-3 text-[12px] leading-relaxed text-faint">
            Choose a model in the composer to see the reasoning controls this provider actually advertises.
          </p>
        )}
      </SettingsSection>

      <SettingsSection
        title="Advanced request settings"
        description="Defaults for every provider. The adapter ignores fields the selected model cannot accept."
      >
        <details className="group/advanced rounded-[18px] border border-line bg-raised/20">
          <summary className="flex cursor-pointer list-none items-center justify-between px-3 py-2.5 text-[12px] font-medium text-ink [&::-webkit-details-marker]:hidden">
            Request controls and system prompt
            <ChevronDown size={13} className="text-faint transition-transform group-open/advanced:rotate-180" />
          </summary>
          <div className="border-t border-line px-3 py-3">
            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <Label hint="0 – 2">Temperature</Label>
                <input
                  type="number"
                  min={0}
                  max={2}
                  step={0.1}
                  value={settings.temperature}
                  onChange={(event) => {
                    const value = Number(event.target.value)
                    if (Number.isFinite(value)) update({ temperature: Math.min(2, Math.max(0, value)) })
                  }}
                  className={fieldClass}
                />
              </div>
              <div>
                <Label hint="256 – 200,000">Max output tokens</Label>
                <input
                  type="number"
                  min={256}
                  max={200000}
                  step={256}
                  value={settings.maxTokens}
                  onChange={(event) => {
                    const value = Number(event.target.value)
                    if (Number.isFinite(value)) {
                      update({ maxTokens: Math.min(200000, Math.max(256, Math.round(value))) })
                    }
                  }}
                  className={fieldClass}
                />
              </div>
            </div>
            <div className="mt-3">
              <div className="mb-1 flex items-center justify-between gap-3">
                <span className="text-[12px] font-medium text-ink">System prompt</span>
                <button
                  type="button"
                  onClick={() => update({ systemPrompt: DEFAULT_SYSTEM_PROMPT })}
                  className="inline-flex items-center gap-1 text-[12px] font-medium text-faint hover:text-ink"
                >
                  <RotateCcw size={10} /> Restore default
                </button>
              </div>
              <textarea
                value={settings.systemPrompt}
                onChange={(event) => update({ systemPrompt: event.target.value })}
                rows={9}
                spellCheck={false}
                className="thin-scroll w-full resize-y rounded-[12px] border border-line bg-panel px-2.5 py-2 font-mono text-[12px] leading-relaxed text-ink outline-none focus:border-accent/50"
              />
              <p className="mt-1 text-[12px] leading-relaxed text-faint">
                The installed skill list and the current workspace/git context are appended after this prompt.
              </p>
            </div>
          </div>
        </details>
      </SettingsSection>
    </>
  )
}

const TOOL_ORDER: Array<{ title: string; tools: BuiltinToolName[] }> = [
  {
    title: 'Workspace and shell',
    tools: ['read_file', 'list_files', 'grep', 'write_file', 'edit_file', 'rewrite_file', 'shell', 'git'],
  },
  { title: 'Web', tools: ['web_search', 'read_url'] },
  { title: 'Delegation', tools: ['subagent', 'skill'] },
  { title: 'Conversation', tools: ['ask_question', 'todo_write'] },
]

const TOOL_ICONS: Record<BuiltinToolName, LucideIcon> = {
  shell: SquareTerminal,
  read_file: FileText,
  list_files: FolderTree,
  write_file: FilePlus2,
  edit_file: FilePenLine,
  rewrite_file: FilePenLine,
  grep: FileSearch,
  web_search: Globe2,
  read_url: Link2,
  git: GitBranch,
  subagent: Bot,
  skill: Sparkles,
  ask_question: CircleHelp,
  todo_write: ListChecks,
}

const TOOL_COPY: Record<BuiltinToolName, { label: string; description: string }> = {
  shell: { label: 'Shell', description: 'Run commands in the workspace root. Plan mode allows read-only commands only.' },
  read_file: { label: 'Read file', description: 'Inspect a file on disk before changing it.' },
  list_files: { label: 'List files', description: 'Explore the real workspace tree.' },
  write_file: { label: 'Write file', description: 'Create a file or replace its complete contents.' },
  edit_file: { label: 'Edit file', description: 'Replace an exact passage in a file.' },
  rewrite_file: { label: 'Rewrite file', description: 'Replace the entire content of an existing file.' },
  grep: { label: 'Grep', description: 'Search file contents with a regular expression.' },
  web_search: { label: 'Web search', description: 'Find current pages and cite the sources.' },
  read_url: { label: 'Read URL', description: 'Open a public http(s) page as plain text.' },
  git: { label: 'Git', description: 'Inspect or change repository state. Plan mode is read-only.' },
  subagent: { label: 'Subagent', description: 'Delegate a read-only investigation and return a concise report.' },
  skill: { label: 'Skill', description: 'Load an installed skill (SKILL.md and its bundled files) when a task matches it.' },
  todo_write: { label: 'Todo list', description: 'Let the agent plan a task list and tick items off as it works. Works in Plan mode too.' },
  ask_question: { label: 'Ask question', description: 'Let the agent ask you multiple-choice questions (with a free-text field) when it needs a decision. Works in Plan mode.' },
}

function ToolsTab() {
  const settings = useSettings()
  const updateTool = useSettings((state) => state.updateTool)
  const openSettings = useUi((state) => state.openSettings)

  return (
    <SettingsSection
      title="Tool permissions"
      description="Ask adds an approval card to the conversation. Auto runs immediately. Disabled tools are not sent to the model at all. Plan mode always hides write tools."
    >
      <div className="space-y-5">
        {TOOL_ORDER.map((group) => (
          <div key={group.title}>
            <p className="mb-2 text-[12px] font-medium text-faint">{group.title}</p>
            <div className="overflow-hidden rounded-[18px] border border-line">
              {group.tools.map((tool, index) => {
                const config = settings.tools[tool]
                const Icon = TOOL_ICONS[tool]
                const copy = TOOL_COPY[tool]
                return (
                  <div
                    key={tool}
                    className={cn(
                      'flex flex-col gap-2.5 px-3 py-3 sm:flex-row sm:items-center',
                      index !== 0 && 'border-t border-line',
                      !config.enabled && 'opacity-60',
                    )}
                  >
                    <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[12px] border border-line bg-panel text-muted">
                      <Icon size={13} />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <p className="text-[12px] font-medium text-ink">{copy.label}</p>
                        <span className="font-mono text-[12px] text-faint">{tool}</span>
                      </div>
                      <p className="mt-0.5 text-[12px] leading-relaxed text-muted">{copy.description}</p>
                      {group.title === 'Web' && !settings.webSearchEnabled && (
                        <button
                          type="button"
                          onClick={() => openSettings('search')}
                          className="mt-1 text-[12px] font-medium text-warning hover:underline"
                        >
                          Web access is off. Turn it on in Search.
                        </button>
                      )}
                    </div>
                    <div className="flex shrink-0 items-center gap-2 pl-9 sm:pl-0">
                      {config.enabled && tool !== 'ask_question' && (
                        <Segmented<'auto' | 'ask'>
                          value={config.approval}
                          onChange={(approval) => updateTool(tool, { approval })}
                          options={[
                            { value: 'auto', label: 'Auto', title: 'Run without asking' },
                            { value: 'ask', label: 'Ask', title: 'Ask before running' },
                          ]}
                        />
                      )}
                      <Switch
                        checked={config.enabled}
                        onChange={(enabled) => updateTool(tool, { enabled })}
                        label={`Enable ${copy.label}`}
                      />
                    </div>
                  </div>
                )
              })}
            </div>
          </div>
        ))}
      </div>
      <div className="mt-3 flex items-start gap-1.5 rounded-[12px] border border-line bg-raised/40 px-3 py-2.5 text-[12px] leading-relaxed text-faint">
        <ShieldCheck size={11} className="mt-0.5 shrink-0" />
        Shell and Git approval are on by default. Approvals apply to the open workspace only; the daemon rejects paths
        outside it with <code className="font-mono">..</code> or absolute escapes.
      </div>
    </SettingsSection>
  )
}

const SEARCH_OPTIONS: Array<{ id: SearchProvider; name: string; description: string; keyless?: boolean }> = [
  {
    id: 'duckduckgo',
    name: 'DuckDuckGo',
    description: 'No key. HTML results with a Wikipedia fallback; coverage is limited.',
    keyless: true,
  },
  { id: 'tavily', name: 'Tavily', description: 'Built for AI agents. Search in, clean results out.' },
  { id: 'brave', name: 'Brave Search', description: 'Independent web index with a free tier.' },
  { id: 'serper', name: 'Serper', description: 'Google results through a simple API.' },
]

function SearchTab() {
  const settings = useSettings()
  const update = useSettings((state) => state.update)
  const saveSearchKey = useSettings((state) => state.saveSearchKey)
  const notify = useUi((state) => state.notify)
  const [keyDraft, setKeyDraft] = useState('')
  const [saving, setSaving] = useState(false)
  const [testing, setTesting] = useState(false)
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null)
  const searchSecret = settings.secretStatus?.search
  const keyless = settings.searchProvider === 'duckduckgo'
  const configured = Boolean(searchSecret?.configured)

  const save = async () => {
    if (!keyDraft.trim()) {
      notify('Paste a search API key first.', 'error')
      return
    }
    setSaving(true)
    try {
      await saveSearchKey(keyDraft.trim())
      setKeyDraft('')
      setTestResult(null)
      notify('Search key saved and encrypted.', 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not save that key.', 'error')
    } finally {
      setSaving(false)
    }
  }

  const clear = async () => {
    try {
      await saveSearchKey('')
      setTestResult(null)
      notify('Search key removed.', 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not remove that key.', 'error')
    }
  }

  const test = async () => {
    setTesting(true)
    setTestResult(null)
    try {
      const response = await executeDaemonTool(
        'web_search',
        { query: 'CreateCode local coding agent', provider: settings.searchProvider },
        'build',
      )
      const result = response.result && typeof response.result === 'object' ? (response.result as Record<string, unknown>) : {}
      const results = Array.isArray(result.results) ? result.results : []
      setTestResult({
        ok: results.length > 0,
        message:
          results.length > 0
            ? `${results.length} results via ${String(result.provider ?? settings.searchProvider)}.`
            : 'No results were returned. Try another provider or query.',
      })
    } catch (cause) {
      setTestResult({ ok: false, message: cause instanceof Error ? cause.message : 'Search failed.' })
    } finally {
      setTesting(false)
    }
  }

  return (
    <>
      <SettingsSection
        title="Web access"
        description="When enabled, the agent may search and read public pages. The daemon performs the requests; this page never sees the raw results."
      >
        <div className="flex items-center justify-between gap-4">
          <div>
            <p className="text-[12px] font-medium text-ink">Allow web tools</p>
            <p className="mt-0.5 text-[12px] text-faint">
              Adds web_search and read_url when they are also enabled under Tools.
            </p>
          </div>
          <Switch
            checked={settings.webSearchEnabled}
            onChange={(webSearchEnabled) => update({ webSearchEnabled })}
            label="Allow web tools"
          />
        </div>
      </SettingsSection>

      <SettingsSection title="Search provider" description="Choose where current results come from. A key is encrypted by the daemon.">
        <div className="grid gap-2 sm:grid-cols-2">
          {SEARCH_OPTIONS.map((option) => {
            const selected = settings.searchProvider === option.id
            return (
              <button
                key={option.id}
                type="button"
                onClick={() => {
                  update({ searchProvider: option.id })
                  setTestResult(null)
                }}
                className={cn(
                  'rounded-[18px] border p-3 text-left transition-colors',
                  selected ? 'border-accent bg-accent-soft' : 'border-line hover:bg-ink/[.05]',
                )}
              >
                <span className="flex items-center justify-between gap-2">
                  <span className="text-[12px] font-medium text-ink">{option.name}</span>
                  <span
                    className={cn(
                      'flex h-4 w-4 items-center justify-center rounded-full border',
                      selected ? 'border-accent bg-accent text-on-accent' : 'border-line',
                    )}
                  >
                    {selected && <Check size={12} strokeWidth={3} />}
                  </span>
                </span>
                <span className="mt-1 block text-[12px] leading-relaxed text-muted">{option.description}</span>
                {option.keyless && (
                  <span className="mt-1.5 inline-block rounded bg-raised px-1.5 py-0.5 text-[12px] font-medium text-faint">
                    No key
                  </span>
                )}
              </button>
            )
          })}
        </div>

        {!keyless && (
          <div className="mt-3">
            <Label hint={configured ? `Saved ${searchSecret?.hint ?? ''}` : 'Required'}>
              {settings.searchProvider === 'tavily'
                ? 'Tavily API key'
                : settings.searchProvider === 'brave'
                  ? 'Brave Search API key'
                  : 'Serper API key'}
            </Label>
            <div className="flex items-center gap-1.5">
              <div className="min-w-0 flex-1">
                <PasswordInput
                  value={keyDraft}
                  onChange={setKeyDraft}
                  placeholder={
                    settings.searchProvider === 'tavily' ? 'tvly-…' : settings.searchProvider === 'brave' ? 'BSA…' : '…'
                  }
                  label="Search API key"
                />
              </div>
              <button
                type="button"
                onClick={() => void save()}
                disabled={!keyDraft.trim() || saving}
                className="adw-btn adw-btn-suggested shrink-0"
              >
                {saving ? <Spinner size={10} /> : <LockKeyhole size={10} />}
                Save
              </button>
            </div>
            {configured && (
              <button
                type="button"
                onClick={() => void clear()}
                className="mt-1.5 text-[12px] font-medium text-faint hover:text-danger"
              >
                Remove saved key
              </button>
            )}
            <p className="mt-1 text-[12px] leading-relaxed text-faint">
              One key is stored. If you switch providers, replace the key with one issued by the new provider.
            </p>
          </div>
        )}

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void test()}
            disabled={testing || (!keyless && !configured)}
            className="inline-flex h-8 items-center gap-1.5 rounded-[12px] border border-line bg-panel px-2.5 text-[12px] font-medium text-ink transition-colors hover:bg-raised disabled:cursor-not-allowed disabled:opacity-40"
          >
            {testing ? <Spinner size={12} /> : <Search size={12} />}
            {testing ? 'Testing…' : 'Test search'}
          </button>
          {!keyless && !configured && <span className="text-[12px] text-faint">Add a key to test.</span>}
        </div>

        {testResult && (
          <div
            className={cn(
              'mt-2.5 rounded-[12px] border px-3 py-2 text-[12px] leading-relaxed',
              testResult.ok
                ? 'border-success/25 bg-success/[0.04] text-success'
                : 'border-warning/30 bg-warning/[0.04] text-warning',
            )}
          >
            {testResult.message}
          </div>
        )}
      </SettingsSection>
    </>
  )
}

interface PickedFile {
  path: string
  file: File
}

const SKIP_PATH = /(^|\/)(node_modules|\.git|__pycache__)(\/|$)/
const MAX_SKILL_FILE = 1024 * 1024

async function fileToBase64(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer())
  let binary = ''
  const chunk = 0x8000
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk))
  }
  return btoa(binary)
}

function formatSkillSource(source: string) {
  if (source.startsWith('npm:')) return source
  if (source === 'upload') return 'Folder'
  if (source === 'legacy') return 'Migrated'
  return 'Local'
}

function SkillsTab() {
  const skills = useSkills((state) => state.skills)
  const loading = useSkills((state) => state.loading)
  const error = useSkills((state) => state.error)
  const load = useSkills((state) => state.load)
  const upload = useSkills((state) => state.upload)
  const installNpm = useSkills((state) => state.installNpm)
  const setEnabled = useSkills((state) => state.setEnabled)
  const remove = useSkills((state) => state.remove)
  const askConfirm = useUi((state) => state.askConfirm)
  const notify = useUi((state) => state.notify)
  const folderRef = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState<'folder' | 'npm' | null>(null)
  const [npmSpec, setNpmSpec] = useState('')
  const active = skills.filter((skill) => skill.enabled).length

  useEffect(() => {
    void load()
  }, [load])

  const uploadFolder = async (list: FileList) => {
    const picked: PickedFile[] = Array.from(list)
      .map((file) => ({ file, path: (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name }))
      .filter((item) => !SKIP_PATH.test(item.path))
    if (picked.length === 0) return
    const tooBig = picked.filter((item) => item.file.size > MAX_SKILL_FILE)
    const usable = picked.filter((item) => item.file.size <= MAX_SKILL_FILE)
    if (!usable.some((item) => /(^|\/)skill\.md$/i.test(item.path))) {
      notify('That folder has no SKILL.md. Choose the skill folder itself (or a folder that contains skill folders).', 'error')
      return
    }
    setBusy('folder')
    try {
      const files = await Promise.all(usable.map(async (item) => ({ path: item.path, data: await fileToBase64(item.file) })))
      const installed = await upload(files)
      notify(
        `Installed ${installed.join(', ')}${tooBig.length > 0 ? ` · skipped ${tooBig.length} file${tooBig.length === 1 ? '' : 's'} over 1 MB` : ''}.`,
        'success',
      )
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not install that skill folder.', 'error')
    } finally {
      setBusy(null)
    }
  }

  const installFromNpm = async () => {
    const spec = npmSpec.trim()
    if (!spec) return
    setBusy('npm')
    try {
      const installed = await installNpm(spec)
      setNpmSpec('')
      notify(`Installed ${installed.join(', ')} from npm.`, 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not install that npm package.', 'error')
    } finally {
      setBusy(null)
    }
  }

  const askRemove = async (skill: InstalledSkill) => {
    const confirmed = await askConfirm({
      title: 'Delete this skill?',
      body: `“${skill.name}” and its folder will be removed from this computer.`,
      confirmLabel: 'Delete skill',
      tone: 'danger',
    })
    if (!confirmed) return
    try {
      await remove(skill.name)
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not delete the skill.', 'error')
    }
  }

  return (
    <SettingsSection
      title="Installed skills"
      description={`${active} of ${skills.length} enabled. The model sees each skill's name and description, then loads the full SKILL.md and bundled files on demand with the skill tool.`}
    >
      <div className="mb-3 rounded-[18px] border border-line p-3">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => folderRef.current?.click()}
            disabled={busy !== null}
            className="adw-btn adw-btn-suggested"
          >
            {busy === 'folder' ? <Spinner size={12} /> : <FolderUp size={12} />} Upload skill folder
          </button>
          <input
            ref={folderRef}
            type="file"
            className="hidden"
            multiple
            // @ts-expect-error webkitdirectory is a non-standard but widely supported attribute
            webkitdirectory=""
            directory=""
            onChange={(event) => {
              if (event.target.files) void uploadFolder(event.target.files)
              event.target.value = ''
            }}
          />
          <span className="text-[12px] text-faint">A folder with a SKILL.md, plus optional scripts/ and references/.</span>
        </div>
        <form
          className="mt-2.5 flex flex-wrap items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            void installFromNpm()
          }}
        >
          <div className="relative min-w-[220px] flex-1">
            <Package size={12} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
            <input
              value={npmSpec}
              onChange={(event) => setNpmSpec(event.target.value)}
              placeholder="npm package, e.g. @scope/my-skills"
              className={cn(fieldClass, 'pl-7 font-mono text-[12px]')}
              aria-label="npm package"
              spellCheck={false}
            />
          </div>
          <button
            type="submit"
            disabled={busy !== null || !npmSpec.trim()}
            className="inline-flex h-8 items-center gap-1.5 rounded-[12px] border border-line bg-panel px-2.5 text-[12px] font-medium text-ink hover:bg-raised disabled:opacity-50"
          >
            {busy === 'npm' ? <Spinner size={12} /> : <Download size={12} />} Install from npm
          </button>
        </form>
        <p className="mt-2 text-[12px] leading-relaxed text-faint">
          npm installs run with scripts disabled; CreateCode only copies the SKILL.md folders the package ships. Skill scripts run
          only when the model calls the shell tool, and that still asks for approval.
        </p>
      </div>

      {error && <p className="mb-2 text-[12px] text-danger">{error}</p>}

      {skills.length === 0 ? (
        <div className="rounded-[18px] border border-dashed border-line px-4 py-8 text-center">
          <Sparkles size={16} className="mx-auto text-faint" />
          <p className="mt-2 text-[12px] font-medium text-ink">{loading ? 'Loading skills…' : 'No skills installed'}</p>
          <p className="mt-1 text-[12px] text-muted">Upload a skill folder or install one from npm to give the agent new abilities.</p>
        </div>
      ) : (
        <div className="overflow-hidden rounded-[18px] border border-line">
          {skills.map((skill, index) => (
            <div key={skill.name} className={cn('px-3 py-3', index !== 0 && 'border-t border-line')}>
              <div className="flex items-start gap-2.5">
                <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-[8px] bg-accent-soft text-accent">
                  <Sparkles size={11} />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <p className="font-mono text-[12px] font-medium text-ink">{skill.name}</p>
                    <span className="rounded bg-raised px-1.5 py-0.5 text-[12px] font-medium text-faint">{formatSkillSource(skill.source)}</span>
                    <span className="text-[12px] text-faint">
                      {skill.fileCount} file{skill.fileCount === 1 ? '' : 's'} · {formatBytes(skill.size)}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[12px] leading-relaxed text-muted">{skill.description || 'No description.'}</p>
                  <p className="mt-0.5 truncate font-mono text-[12px] text-faint" title={skill.path}>
                    {skill.path}
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    onClick={() => void askRemove(skill)}
                    className="adw-icon-btn adw-icon-btn-sm hover:!text-danger"
                    aria-label={`Delete ${skill.name}`}
                    title="Delete skill"
                  >
                    <Trash2 size={12} />
                  </button>
                  <Switch
                    checked={skill.enabled}
                    onChange={(enabled) => void setEnabled(skill.name, enabled)}
                    label={`Enable ${skill.name}`}
                  />
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
    </SettingsSection>
  )
}

const DEPLOY_META: Record<
  DeployProviderId,
  {
    label: string
    short: string
    icon: LucideIcon
    description: string
    fields: Array<{ key: string; label: string; secret: boolean; hint: string; placeholder: string }>
  }
> = {
  cloudflare: {
    label: 'Cloudflare Pages',
    short: 'Cloudflare',
    icon: Cloud,
    description: 'API token + account id. Create a token with the Cloudflare Pages edit permission.',
    fields: [
      { key: 'apiToken', label: 'API token', secret: true, hint: 'Required', placeholder: 'Cloudflare API token' },
      { key: 'accountId', label: 'Account ID', secret: false, hint: 'Required', placeholder: 'a1b2c3…' },
    ],
  },
  netlify: {
    label: 'Netlify',
    short: 'Netlify',
    icon: Globe2,
    description: 'Personal access token. A new site is created when no site id is set.',
    fields: [
      { key: 'authToken', label: 'Personal access token', secret: true, hint: 'Required', placeholder: 'nfp_…' },
      { key: 'siteId', label: 'Site ID', secret: false, hint: 'Optional', placeholder: 'Existing site id' },
    ],
  },
  vercel: {
    label: 'Vercel',
    short: 'Vercel',
    icon: Cloud,
    description: 'Access token. The CLI deploys a new production build through npx when needed.',
    fields: [
      { key: 'token', label: 'Access token', secret: true, hint: 'Required', placeholder: 'vercel token' },
      { key: 'teamId', label: 'Team / scope ID', secret: false, hint: 'Optional', placeholder: 'team_…' },
    ],
  },
}

function DeployCredentialCard({ providerId }: { providerId: DeployProviderId }) {
  const meta = DEPLOY_META[providerId]
  const secret = useSettings((state) => state.deploySecrets?.[providerId])
  const tool = useSettings((state) => state.deployTools?.[providerId])
  const save = useSettings((state) => state.saveDeployCredentials)
  const notify = useUi((state) => state.notify)
  const askConfirm = useUi((state) => state.askConfirm)
  const [open, setOpen] = useState(false)
  const [drafts, setDrafts] = useState<Record<string, string>>({})
  const [secretDraft, setSecretDraft] = useState('')
  const [saving, setSaving] = useState(false)

  const nonSecret = meta.fields.filter((field) => !field.secret)
  const secretField = meta.fields.find((field) => field.secret)

  useEffect(() => {
    const next: Record<string, string> = {}
    for (const field of nonSecret) next[field.key] = secret?.fields?.[field.key] ?? ''
    setDrafts(next)
  }, [secret, nonSecret.length])

  const saveCreds = async () => {
    setSaving(true)
    try {
      const payload: Record<string, string> = { ...drafts }
      if (secretDraft.trim() && secretField) payload[secretField.key] = secretDraft.trim()
      await save(providerId, payload)
      setSecretDraft('')
      notify(`${meta.label} credentials saved and encrypted.`, 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not save those credentials.', 'error')
    } finally {
      setSaving(false)
    }
  }

  const clearCreds = async () => {
    const confirmed = await askConfirm({
      title: `Remove ${meta.label} credentials?`,
      body: 'The encrypted token and ids are deleted from this computer. Deployments for this host will stop until you add them again.',
      confirmLabel: 'Remove credentials',
      tone: 'danger',
    })
    if (!confirmed) return
    try {
      const payload: Record<string, string> = {}
      for (const field of meta.fields) payload[field.key] = ''
      await save(providerId, payload)
      setSecretDraft('')
      notify(`${meta.label} credentials removed.`, 'success')
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not remove those credentials.', 'error')
    }
  }

  const Icon = meta.icon

  return (
    <div className="rounded-[18px] border border-line bg-panel">
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        className="flex w-full items-center gap-3 px-3 py-2.5 text-left"
      >
        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[12px] border border-line bg-raised/60 text-muted">
          <Icon size={13} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-center gap-2">
            <span className="text-[12px] font-medium text-ink">{meta.label}</span>
            {secret?.configured ? (
              <span className="flex items-center gap-1 text-[12px] text-success">
                <span className="h-1 w-1 rounded-full bg-success" /> configured
              </span>
            ) : (
              <span className="text-[12px] text-faint">not configured</span>
            )}
          </span>
          <span className="mt-0.5 block text-[12px] text-faint">
            {tool?.installed ? `${tool.label} ${tool.version || 'installed'}` : 'Uses npx on deploy'}
            {secret?.hint ? ` · token ${secret.hint}` : ''}
          </span>
        </span>
        <ChevronDown size={13} className={cn('shrink-0 text-faint transition-transform', open && 'rotate-180')} />
      </button>
      {open && (
        <div className="border-t border-line px-3 py-3">
          <p className="mb-2.5 text-[12px] leading-relaxed text-faint">{meta.description}</p>
          {secretField && (
            <div className="mb-2.5">
              <Label hint={secret?.configured ? 'Saved; leave blank to keep' : 'Required'}>{secretField.label}</Label>
              <PasswordInput
                value={secretDraft}
                onChange={setSecretDraft}
                placeholder={secret?.configured ? `Replace token ${secret.hint}` : secretField.placeholder}
                label={`${meta.label} ${secretField.label}`}
              />
            </div>
          )}
          <div className="grid gap-2 sm:grid-cols-2">
            {nonSecret.map((field) => (
              <div key={field.key}>
                <Label hint={field.hint}>{field.label}</Label>
                <input
                  value={drafts[field.key] ?? ''}
                  onChange={(event) => setDrafts((current) => ({ ...current, [field.key]: event.target.value }))}
                  placeholder={field.placeholder}
                  spellCheck={false}
                  className={cn(fieldClass, 'font-mono text-[12px]')}
                />
              </div>
            ))}
          </div>
          <div className="mt-2.5 flex items-center justify-between gap-2">
            {secret?.configured ? (
              <button
                type="button"
                onClick={() => void clearCreds()}
                className="text-[12px] font-medium text-faint hover:text-danger"
              >
                Remove credentials
              </button>
            ) : (
              <span className="text-[12px] text-faint">Values are encrypted at rest.</span>
            )}
            <button
              type="button"
              onClick={() => void saveCreds()}
              disabled={saving}
              className="adw-btn adw-btn-suggested"
            >
              {saving ? <Spinner size={10} /> : <Check size={10} />}
              Save
            </button>
          </div>
        </div>
      )}
    </div>
  )
}

function DeployTab() {
  const deployTools = useSettings((state) => state.deployTools)
  const secretsError = useSettings((state) => state.secretsError)

  return (
    <>
      <SettingsSection
        title="Hosting credentials"
        description="Tokens are encrypted by the local daemon and passed to the deploy CLI through environment variables. They are never written to logs or returned to this page."
      >
        {secretsError && (
          <p className="mb-3 rounded-[12px] border border-warning/30 bg-warning/[0.04] px-3 py-2 text-[12px] text-warning">
            {secretsError}
          </p>
        )}
        <div className="space-y-2">
          {(Object.keys(DEPLOY_META) as DeployProviderId[]).map((provider) => (
            <DeployCredentialCard key={provider} providerId={provider} />
          ))}
        </div>
      </SettingsSection>

      <SettingsSection
        title="Command-line tools"
        description="CreateCode uses an installed CLI when available and falls back to npx. Node.js must be on PATH."
      >
        <div className="overflow-hidden rounded-[18px] border border-line">
          {(Object.keys(DEPLOY_META) as DeployProviderId[]).map((provider, index) => {
            const tool = deployTools?.[provider]
            const meta = DEPLOY_META[provider]
            return (
              <div
                key={provider}
                className={cn('flex items-center gap-3 px-3 py-2.5', index !== 0 && 'border-t border-line')}
              >
                <Terminal size={16} className="shrink-0 text-muted" />
                <div className="min-w-0 flex-1">
                  <p className="adw-row-title">{meta.short}</p>
                  <p className="adw-row-subtitle truncate font-mono">
                    {tool?.bin ?? '—'} {tool?.installed ? `· ${tool.version || 'installed'}` : '· not installed, uses npx'}
                  </p>
                </div>
                <span
                  className={cn(
                    'adw-badge shrink-0',
                    tool?.installed && 'text-success',
                  )}
                >
                  {tool?.installed ? 'installed' : 'npx fallback'}
                </span>
              </div>
            )
          })}
        </div>
        <button
          type="button"
          onClick={() => useUi.getState().setDeployOpen(true)}
          className="adw-btn adw-btn-suggested mt-3"
        >
          <Rocket size={16} /> Open deploy panel
        </button>
      </SettingsSection>
    </>
  )
}

function CommandsTab() {
  const customCommands = useSettings((state) => state.customCommands)
  const update = useSettings((state) => state.update)
  const askConfirm = useUi((state) => state.askConfirm)
  const notify = useUi((state) => state.notify)
  const [draft, setDraft] = useState({ name: '', description: '', prompt: '' })
  const [editing, setEditing] = useState<string | null>(null)

  const resetDraft = () => {
    setDraft({ name: '', description: '', prompt: '' })
    setEditing(null)
  }

  const save = () => {
    const name = draft.name.trim().toLowerCase().replace(/^\/+/, '')
    if (!CUSTOM_COMMAND_NAME.test(name)) {
      notify('Use 1–24 lowercase letters, digits or dashes for the command name.', 'error')
      return
    }
    if (RESERVED_COMMANDS.has(name)) {
      notify(`/${name} is a built-in command. Pick another name.`, 'error')
      return
    }
    const prompt = draft.prompt.trim()
    if (!prompt) {
      notify('Write the prompt this command should send.', 'error')
      return
    }
    const existing = customCommands.find((item) => item.name === name)
    if (existing && editing !== name) {
      notify(`/${name} already exists. Edit it instead.`, 'error')
      return
    }
    if (!editing && customCommands.length >= MAX_CUSTOM_COMMANDS) {
      notify(`You can keep up to ${MAX_CUSTOM_COMMANDS} custom commands.`, 'error')
      return
    }
    const entry: CustomCommand = { name, description: draft.description.trim().slice(0, 160), prompt: prompt.slice(0, 8000) }
    const next = editing
      ? customCommands.map((item) => (item.name === editing ? entry : item))
      : [...customCommands, entry]
    update({ customCommands: next })
    resetDraft()
    notify(`Saved /${name}.`, 'success')
  }

  const edit = (command: CustomCommand) => {
    setEditing(command.name)
    setDraft({ name: command.name, description: command.description, prompt: command.prompt })
  }

  const remove = async (command: CustomCommand) => {
    const confirmed = await askConfirm({
      title: `Delete /${command.name}?`,
      body: 'The custom command is removed from Settings. Your conversations are not changed.',
      confirmLabel: 'Delete command',
      tone: 'danger',
    })
    if (!confirmed) return
    update({ customCommands: customCommands.filter((item) => item.name !== command.name) })
    if (editing === command.name) resetDraft()
  }

  return (
    <div className="mx-5 my-5 sm:mx-8">
      <div className="adw-boxed p-4">
        <p className="adw-row-title">{editing ? `Edit /${editing}` : 'New command'}</p>
        <p className="adw-row-subtitle">
          Type /name in the composer and the command expands into this prompt. Use {'{{args}}'} where the text typed after the
          command should go; otherwise those words are appended at the end.
        </p>
        <div className="mt-3 grid gap-2.5 sm:grid-cols-[180px_1fr]">
          <div>
            <Label hint="a-z, 0-9, -">Command</Label>
            <div className="flex items-center gap-1.5">
              <span className="font-mono text-[13px] text-muted">/</span>
              <input
                value={draft.name}
                onChange={(event) => setDraft({ ...draft, name: event.target.value })}
                placeholder="review"
                spellCheck={false}
                autoCapitalize="none"
                autoCorrect="off"
                className={cn(fieldClass, 'font-mono text-[12px]')}
              />
            </div>
          </div>
          <div>
            <Label hint="optional">Description</Label>
            <input
              value={draft.description}
              onChange={(event) => setDraft({ ...draft, description: event.target.value })}
              placeholder="Review the diff like a senior engineer"
              className={fieldClass}
            />
          </div>
        </div>
        <div className="mt-2.5">
          <Label hint="up to 8000 characters">Prompt</Label>
          <textarea
            value={draft.prompt}
            onChange={(event) => setDraft({ ...draft, prompt: event.target.value })}
            placeholder="Review this change for bugs, missing tests and risky edits: {{args}}"
            rows={4}
            className={cn(fieldClass, 'thin-scroll min-h-[92px] resize-y py-2 leading-[1.6]')}
          />
        </div>
        <div className="mt-2.5 flex items-center gap-2">
          <button type="button" onClick={save} className="adw-btn adw-btn-suggested">
            <Check size={16} />
            {editing ? 'Save changes' : 'Add command'}
          </button>
          {editing && (
            <button type="button" onClick={resetDraft} className="adw-btn">
              <X size={16} />
              Cancel
            </button>
          )}
        </div>
      </div>

      <div className="mt-4">
        <div className="mb-2 flex items-center justify-between px-1">
          <h3 className="adw-heading">Your commands</h3>
          <span className="text-[12px] text-muted">
            {customCommands.length} of {MAX_CUSTOM_COMMANDS}
          </span>
        </div>
        {customCommands.length === 0 ? (
          <div className="adw-boxed px-4 py-5 text-[13px] text-muted">
            No custom commands yet. Add one above and it appears in the composer&apos;s / menu.
          </div>
        ) : (
          <div className="adw-boxed divide-y divide-line">
            {customCommands.map((command) => (
              <div key={command.name} className="flex items-start gap-2 px-4 py-3">
                <div className="min-w-0 flex-1">
                  <p className="font-mono text-[13px] font-semibold text-ink">/{command.name}</p>
                  {command.description && <p className="mt-0.5 text-[13px] text-ink">{command.description}</p>}
                  <p className="mt-1 line-clamp-2 whitespace-pre-wrap text-[12px] leading-relaxed text-muted">{command.prompt}</p>
                </div>
                <button
                  type="button"
                  onClick={() => edit(command)}
                  className="adw-icon-btn adw-icon-btn-sm"
                  title={`Edit /${command.name}`}
                  aria-label={`Edit /${command.name}`}
                >
                  <Pencil size={16} />
                </button>
                <button
                  type="button"
                  onClick={() => void remove(command)}
                  className="adw-icon-btn adw-icon-btn-sm hover:!text-danger"
                  title={`Delete /${command.name}`}
                  aria-label={`Delete /${command.name}`}
                >
                  <Trash2 size={16} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
      <p className="mt-3 px-1 text-[12px] text-muted">Changes are saved automatically to this computer.</p>
    </div>
  )
}

function GeneralTab() {
  const settings = useSettings()
  const update = useSettings((state) => state.update)
  const openSettings = useUi((state) => state.openSettings)
  const notify = useUi((state) => state.notify)
  const permission = permissionMode(settings.tools)

  const quickThemes = [
    { id: 'light' as const, label: 'Light', icon: Sun },
    { id: 'dark' as const, label: 'Dark', icon: Moon },
    { id: 'system' as const, label: 'System', icon: Monitor },
  ]

  const copyConfig = async () => {
    const path = settings.daemon?.dataDir ?? '~/.createcode'
    try {
      await navigator.clipboard.writeText(path)
      notify(`Copied the data folder path: ${path}`, 'success')
    } catch {
      notify(`Data folder: ${path}`, 'info')
    }
  }

  return (
    <div className="mx-5 my-5 sm:mx-8">
      <div className="adw-boxed">
      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Permission</p>
          <p className="adw-row-subtitle">Choose the default permission mode for new sessions.</p>
        </div>
        <select
          value={permission}
          onChange={(event) =>
            update({ tools: permissionTools(settings.tools, event.target.value as typeof permission) })
          }
          className={cn('adw-select w-full sm:w-[210px]')}
          aria-label="Default permission mode"
        >
          {PERMISSION_MODES.map((entry) => (
            <option key={entry.value} value={entry.value}>
              {entry.label}
            </option>
          ))}
        </select>
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Appearance</p>
          <p className="adw-row-subtitle">Follow the system or pick a fixed theme.</p>
        </div>
        <div className="w-full sm:w-[360px]">
          <div className="grid grid-cols-3 gap-2">
            {quickThemes.map((theme) => {
              const Icon = theme.icon
              const selected = settings.theme === theme.id
              return (
                <button
                  key={theme.id}
                  type="button"
                  onClick={() => update({ theme: theme.id })}
                  className={cn(
                    'flex flex-col items-center gap-1.5 rounded-[18px] border px-2 py-2.5 transition-colors',
                    selected ? 'border-accent bg-accent-soft text-ink' : 'border-line text-muted hover:bg-ink/[.05] hover:text-ink',
                  )}
                >
                  <Icon size={16} />
                  <span className="text-[12px] font-medium">{theme.label}</span>
                </button>
              )
            })}
          </div>
          <button
            type="button"
            onClick={() => openSettings('appearance')}
            className="adw-btn adw-btn-flat mt-2 h-8 px-2 text-[13px] text-link"
          >
            More themes and theme previews
          </button>
        </div>
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Font size</p>
          <p className="adw-row-subtitle">Only affects conversation content.</p>
        </div>
        <div className="flex items-center gap-2">
          <select
            value={settings.chatFontSize}
            onChange={(event) => update({ chatFontSize: Number(event.target.value) })}
            className={cn('adw-select w-[84px] text-center')}
            aria-label="Conversation font size"
          >
            {Array.from({ length: 9 }, (_, index) => index + 12).map((size) => (
              <option key={size} value={size}>
                {size}
              </option>
            ))}
          </select>
          <span className="text-[12px] text-faint">px</span>
        </div>
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Work details</p>
          <p className="adw-row-subtitle">Choose how much detail to show for tool calls.</p>
        </div>
        <select
          value={settings.workDetail}
          onChange={(event) => update({ workDetail: event.target.value === 'concise' ? 'concise' : 'detailed' })}
          className={cn('adw-select w-full sm:w-[180px]')}
          aria-label="Work details"
        >
          <option value="concise">Concise</option>
          <option value="detailed">Detailed</option>
        </select>
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">When to collapse work details</p>
          <p className="adw-row-subtitle">Choose when to automatically collapse work details.</p>
        </div>
        <select
          value={settings.autoCollapseWork ? 'completion' : 'never'}
          onChange={(event) => update({ autoCollapseWork: event.target.value === 'completion' })}
          className={cn('adw-select w-full sm:w-[180px]')}
          aria-label="When to collapse work details"
        >
          <option value="completion">On completion</option>
          <option value="never">Never</option>
        </select>
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Let AI name sessions</p>
          <p className="adw-row-subtitle">After the first answer, the model writes a short title for the session. Names you type yourself are never replaced.</p>
        </div>
        <Switch
          checked={settings.aiSessionTitles}
          onChange={(aiSessionTitles) => update({ aiSessionTitles })}
          label="Let AI name sessions"
        />
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Show mascot</p>
          <p className="adw-row-subtitle">The CreateCode mark above the greeting on the home screen. Off by default.</p>
        </div>
        <Switch checked={settings.showMascot} onChange={(showMascot) => update({ showMascot })} label="Show mascot" />
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Notify when a turn finishes</p>
          <p className="adw-row-subtitle">Send a system notification when a reply is ready while CreateCode is hidden or in another window.</p>
        </div>
        <Switch
          checked={settings.notifyOnFinish}
          onChange={async (enabled) => {
            if (!enabled) {
              update({ notifyOnFinish: false })
              return
            }
            const granted = await requestNotifyPermission()
            if (!granted) {
              notify('Notifications are blocked by the browser or system settings.', 'error')
              return
            }
            update({ notifyOnFinish: true })
          }}
          label="Notify when a turn finishes"
        />
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Show token estimates</p>
          <p className="adw-row-subtitle">When a provider does not report usage, show a rough output estimate.</p>
        </div>
        <Switch
          checked={settings.showTokenEstimate}
          onChange={(showTokenEstimate) => update({ showTokenEstimate })}
          label="Show token estimates"
        />
      </div>

      <div className="adw-row flex-wrap justify-between gap-3">
        <div className="min-w-0">
          <p className="adw-row-title">Local configuration</p>
          <p className="adw-row-subtitle">Settings, conversations and encrypted keys live in this folder.</p>
        </div>
        <button
          type="button"
          onClick={() => void copyConfig()}
          className="adw-btn"
          title={settings.daemon?.dataDir ?? '~/.createcode'}
        >
          <HardDrive size={16} />
          Copy data folder path
        </button>
      </div>

      </div>
      <p className="mt-3 px-1 text-[12px] text-muted">Changes are saved automatically to this computer.</p>
    </div>
  )
}

function AppearanceTab() {
  const settings = useSettings()
  const update = useSettings((state) => state.update)
  const registry = useUiRegistry()
  const themes = [
    { id: 'light' as const, label: 'Light', className: 'bg-[#f6f6f8]', line: 'bg-[#e5e5eb]', bar: 'bg-[#ececf1]', accent: 'bg-[#3478d6]' },
    { id: 'dark' as const, label: 'Dark', className: 'bg-[#222226]', line: 'bg-[#3c3c43]', bar: 'bg-[#2b2b30]', accent: 'bg-[#3e86e0]' },
    // Themes contributed by extensions; their swatch is drawn from their own palette.
    ...registry.themes.map((theme) => ({
      id: theme.id,
      label: theme.label,
      className: '',
      line: '',
      bar: '',
      accent: '',
      palette: theme.palette,
    })),
  ] as Array<{ id: string; label: string; className: string; line: string; bar: string; accent: string; palette?: Record<string, string> }>
  const swatch = (palette: Record<string, string> | undefined, token: string) => (palette?.[token] ? { backgroundColor: `rgb(${palette[token]})` } : undefined)

  return (
    <>
      <SettingsSection title="Theme" description="Adwaita Light or Dark.">
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
          {themes.map((theme) => {
            const selected = settings.theme === theme.id
            return (
              <button
                key={theme.id}
                type="button"
                onClick={() => update({ theme: theme.id })}
                aria-pressed={selected}
                className={cn(
                  'rounded-[18px] border p-2 text-left transition-colors',
                  selected ? 'border-accent bg-accent-soft' : 'border-line hover:bg-ink/[.05]',
                )}
              >
                <span className={cn('block h-16 w-full overflow-hidden rounded-[12px] border border-line', theme.className)} style={swatch(theme.palette, 'canvas')}>
                  <span className={cn('block h-3 w-full', theme.bar)} style={swatch(theme.palette, 'headerbar') ?? swatch(theme.palette, 'panel')} />
                  <span className="block p-2">
                    <span className={cn('block h-1.5 w-8 rounded-[3px]', theme.line)} style={swatch(theme.palette, 'line')} />
                    <span className={cn('mt-1.5 block h-1.5 w-12 rounded-[3px]', theme.line)} style={swatch(theme.palette, 'line')} />
                    <span className={cn('mt-2 block h-2 w-5 rounded-[3px]', theme.accent)} style={swatch(theme.palette, 'accent')} />
                  </span>
                </span>
                <span className="mt-1.5 flex items-center justify-between px-0.5">
                  <span className="text-[13px] font-semibold text-ink">{theme.label}</span>
                  {selected && <Check size={16} className="text-accent" />}
                </span>
              </button>
            )
          })}
        </div>
      </SettingsSection>

      <SettingsSection title="Style" description="Liquid Glass restyles the whole window with frosted, translucent panes. Switch back any time.">
        <div className="grid grid-cols-2 gap-2">
          {(
            [
              { id: 'default' as const, label: 'Default', note: 'Clean, solid Adwaita-like surfaces.' },
              { id: 'glass' as const, label: 'Liquid Glass', note: 'Frosted panes over a living gradient.' },
            ] as const
          ).map((style) => {
            const selected = settings.uiStyle === style.id
            const glass = style.id === 'glass'
            return (
              <button
                key={style.id}
                type="button"
                onClick={() => update({ uiStyle: style.id })}
                aria-pressed={selected}
                className={cn(
                  'rounded-[18px] border p-2 text-left transition-colors',
                  selected ? 'border-accent bg-accent-soft' : 'border-line hover:bg-ink/[.05]',
                )}
              >
                <span
                  className="relative block h-20 w-full overflow-hidden rounded-[14px] border border-line"
                  style={
                    glass
                      ? { background: 'radial-gradient(70% 90% at 15% 10%, rgb(var(--glass-a) / .75), transparent 60%), radial-gradient(60% 80% at 90% 90%, rgb(var(--glass-b) / .65), transparent 60%), rgb(var(--glass-c) / .35)' }
                      : { background: 'rgb(var(--canvas))' }
                  }
                >
                  <span
                    className={cn('absolute left-2 top-2 bottom-2 w-7', glass ? 'rounded-[10px] border border-white/40 bg-white/25' : 'rounded-[3px] bg-sidebar')}
                    style={glass ? { backdropFilter: 'blur(6px)' } : undefined}
                  />
                  <span
                    className={cn('absolute left-11 right-2 top-2 h-4', glass ? 'rounded-full border border-white/40 bg-white/25' : 'rounded-[3px] bg-headerbar')}
                    style={glass ? { backdropFilter: 'blur(6px)' } : undefined}
                  />
                  <span
                    className={cn('absolute left-11 right-2 bottom-2 h-8', glass ? 'rounded-[14px] border border-white/40 bg-white/25' : 'rounded-[3px] bg-card')}
                    style={glass ? { backdropFilter: 'blur(6px)' } : undefined}
                  />
                </span>
                <span className="mt-1.5 flex items-center justify-between px-0.5">
                  <span className="text-[13px] font-semibold text-ink">{style.label}</span>
                  {selected && <Check size={16} className="text-accent" />}
                </span>
                <span className="block px-0.5 text-[12px] text-muted">{style.note}</span>
              </button>
            )
          })}
        </div>
      </SettingsSection>

      <SettingsSection title="Interface">
        <div className="flex items-center justify-between gap-4">
          <div>
            <p className="adw-row-title">Show token estimates</p>
            <p className="adw-row-subtitle">
              When a provider does not report usage, show a rough output estimate.
            </p>
          </div>
          <Switch
            checked={settings.showTokenEstimate}
            onChange={(showTokenEstimate) => update({ showTokenEstimate })}
            label="Show token estimates"
          />
        </div>
      </SettingsSection>

      <SettingsSection title="Shortcuts">
        <div className="space-y-1 text-[13px]">
          {[
            ['Search and commands', '⌘ K / Ctrl K'],
            ['Send message', 'Enter'],
            ['New line', 'Shift Enter'],
            ['Save file in the editor', '⌘ S / Ctrl S'],
          ].map(([label, shortcut]) => (
            <div key={label} className="flex items-center justify-between px-1 py-1">
              <span className="text-muted">{label}</span>
              <kbd className="adw-kbd">
                {shortcut}
              </kbd>
            </div>
          ))}
        </div>
      </SettingsSection>
    </>
  )
}

function AboutTab() {
  const sessions = useChats((state) => state.sessions)
  const daemon = useSettings((state) => state.daemon)
  const secretStatus = useSettings((state) => state.secretStatus)
  const entries = useWorkspace((state) => state.entries)
  const workspace = useWorkspace((state) => state.info)
  const askConfirm = useUi((state) => state.askConfirm)
  const notify = useUi((state) => state.notify)
  const importRef = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState('')
  const messageCount = sessions.reduce((sum, session) => sum + session.messages.length, 0)
  const fileCount = entries.filter((entry) => entry.type === 'file').length

  const runReset = async (scope: 'history' | 'settings' | 'all', copy: { title: string; body: string; label: string }) => {
    const confirmed = await askConfirm({ ...copy, tone: 'danger', confirmLabel: copy.label })
    if (!confirmed) return
    setBusy(scope)
    try {
      stopAllRuns()
      const snapshot = await resetScope(scope)
      await applySnapshot(snapshot)
      notify(
        scope === 'history'
          ? 'Conversation history cleared.'
          : scope === 'settings'
            ? 'Settings restored to defaults.'
            : 'CreateCode was reset.',
        'success',
      )
    } catch (cause) {
      notify(cause instanceof Error ? cause.message : 'Could not reset that data.', 'error')
    } finally {
      setBusy('')
    }
  }

  return (
    <>
      <SettingsSection title="About">
        <div className="flex items-start gap-3.5">
          <LogoMark size={46} />
          <div>
            <div className="flex flex-wrap items-baseline gap-2">
              <h3 className="text-[16px] font-bold text-ink">CreateCode</h3>
              <span className="text-[12px] text-faint">v{daemon?.version ?? '1.0.0'}</span>
            </div>
            <p className="mt-0.5 text-[12px] font-medium text-muted">A Bibobonking product</p>
            <p className="mt-2 max-w-[520px] text-[12px] leading-relaxed text-muted">
              A local-first coding agent with a real workspace, shell, git, web research, subagents and deploy flows.
              No CreateCode account and no Bibobonking server. Your keys never leave this machine.
            </p>
          </div>
        </div>
        <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-3">
          {[
            ['Conversations', String(sessions.length)],
            ['Messages', String(messageCount)],
            ['Workspace files', workspace.available ? String(fileCount) : 'None'],
          ].map(([label, value]) => (
            <div key={label} className="rounded-[12px] border border-line bg-raised/30 px-3 py-2">
              <p className="text-[12px] text-faint">{label}</p>
              <p className="mt-0.5 text-[13px] font-bold text-ink">{value}</p>
            </div>
          ))}
        </div>
      </SettingsSection>

      <SettingsSection title="Local data" description="Everything is stored under ~/.createcode. Clearing that folder removes CreateCode’s local state.">
        <div className="space-y-1.5 rounded-[12px] border border-line bg-raised/30 px-3 py-2.5 text-[12px]">
          <p className="flex items-center justify-between gap-3">
            <span className="text-faint">Data folder</span>
            <span className="min-w-0 truncate font-mono text-ink" title={daemon?.dataDir}>
              {daemon?.dataDir ?? '~/.createcode'}
            </span>
          </p>
          <p className="flex items-center justify-between gap-3">
            <span className="text-faint">Encryption</span>
            <span className="text-muted">{secretStatus?.encryption ?? 'AES-256-GCM'}</span>
          </p>
          <p className="flex items-center justify-between gap-3">
            <span className="text-faint">Runtime</span>
            <span className="truncate text-muted">
              {daemon?.platform ?? '—'} · Node {daemon?.node ?? '—'}
            </span>
          </p>
          <p className="flex items-center justify-between gap-3">
            <span className="text-faint">Workspace</span>
            <span className="min-w-0 truncate font-mono text-muted" title={workspace.root}>
              {workspace.available ? workspace.root : 'No folder open'}
            </span>
          </p>
        </div>
        <div className="mt-3 flex flex-wrap gap-2">
          <button
            type="button"
            onClick={exportChats}
            className="inline-flex h-8 items-center gap-1.5 rounded-[12px] border border-line bg-panel px-2.5 text-[12px] font-medium text-ink hover:bg-raised"
          >
            <ArrowDownToLine size={12} /> Export conversations
          </button>
          <button
            type="button"
            onClick={() => importRef.current?.click()}
            className="inline-flex h-8 items-center gap-1.5 rounded-[12px] border border-line bg-panel px-2.5 text-[12px] font-medium text-ink hover:bg-raised"
          >
            <Upload size={12} /> Import conversations
          </button>
          <input
            ref={importRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(event) => {
              const file = event.target.files?.[0]
              if (!file) return
              importChats(file)
                .then((count) =>
                  notify(
                    count > 0
                      ? `Imported ${count} conversation${count === 1 ? '' : 's'}.`
                      : 'Those conversations are already in your history.',
                    count > 0 ? 'success' : 'info',
                  ),
                )
                .catch((cause: unknown) =>
                  notify(cause instanceof Error ? cause.message : 'Could not import that file.', 'error'),
                )
              event.target.value = ''
            }}
          />
          <button
            type="button"
            onClick={() =>
              void runReset('history', {
                title: 'Clear conversation history?',
                body: 'Every conversation saved on this computer will be deleted. Keys, skills and workspace files are kept.',
                label: 'Clear history',
              })
            }
            disabled={busy === 'history'}
            className="inline-flex h-8 items-center gap-1.5 rounded-[12px] border border-line bg-panel px-2.5 text-[12px] font-medium text-ink hover:bg-raised disabled:opacity-40"
          >
            {busy === 'history' ? <Spinner size={12} /> : <Trash2 size={12} />} Clear history
          </button>
        </div>
        <p className="mt-3 flex items-center gap-2 text-[12px] text-faint">
          <HardDrive size={11} />
          {formatBytes(new Blob([JSON.stringify(sessions)]).size)} of conversation history
          <span className="text-line">·</span>
          <LockKeyhole size={10} />
          secrets encrypted at rest
        </p>
      </SettingsSection>

      <SettingsSection title="Danger zone">
        <div className="space-y-2">
          <div className="flex flex-col gap-2 rounded-[12px] border border-line px-3 py-2.5 sm:flex-row sm:items-center sm:justify-between">
            <div>
              <p className="text-[12px] font-medium text-ink">Restore default settings</p>
              <p className="mt-0.5 text-[12px] text-muted">Reset prompt, modes, tool permissions and skills. Keys and chats stay.</p>
            </div>
            <button
              type="button"
              onClick={() =>
                void runReset('settings', {
                  title: 'Restore default settings?',
                  body: 'Your prompt, tool permissions, skills and interface settings return to their defaults. Conversations and encrypted keys are kept.',
                  label: 'Restore defaults',
                })
              }
              disabled={busy === 'settings'}
              className="inline-flex h-7 shrink-0 items-center gap-1 self-start rounded-[12px] border border-line px-2.5 text-[12px] font-medium text-muted hover:border-warning/30 hover:text-warning disabled:opacity-40 sm:self-auto"
            >
              {busy === 'settings' ? <Spinner size={11} /> : <RotateCcw size={11} />} Restore defaults
            </button>
          </div>
          <div className="flex flex-col gap-2 rounded-[12px] border border-danger/20 bg-danger/[0.02] px-3 py-2.5 sm:flex-row sm:items-center sm:justify-between">
            <div>
              <p className="text-[12px] font-medium text-ink">Reset CreateCode</p>
              <p className="mt-0.5 text-[12px] text-muted">
                Delete conversations, encrypted keys, skills, settings and the remembered workspace.
              </p>
            </div>
            <button
              type="button"
              onClick={() =>
                void runReset('all', {
                  title: 'Reset everything?',
                  body: 'Conversations, API keys, hosting credentials, skills, settings and the workspace list will be permanently removed from this computer. Files in your project folder are never deleted.',
                  label: 'Reset everything',
                })
              }
              disabled={busy === 'all'}
              className="inline-flex h-7 shrink-0 items-center gap-1 self-start rounded-[12px] bg-danger px-2.5 text-[12px] font-medium text-on-accent hover:bg-danger/90 disabled:opacity-40 sm:self-auto"
            >
              {busy === 'all' ? <Spinner size={11} /> : <Trash2 size={11} />} Reset everything
            </button>
          </div>
        </div>
      </SettingsSection>
    </>
  )
}

function McpLauncher() {
  const servers = useMcp((state) => state.servers)
  const loaded = useMcp((state) => state.loaded)
  const load = useMcp((state) => state.load)
  const setMcpOpen = useUi((state) => state.setMcpOpen)
  useEffect(() => {
    void load()
  }, [load])
  const connected = servers.filter((server) => server.status === 'connected').length
  const waiting = servers.filter((server) => server.status === 'needs_auth').length
  return (
    <div className="space-y-5 px-5 py-6 sm:px-8">
      <div className="adw-boxed flex flex-wrap items-center gap-4 p-4">
        <Link2 size={16} className="shrink-0 text-muted" />
        <div className="min-w-0 flex-1">
          <p className="adw-row-title">MCP panel</p>
          <p className="adw-row-subtitle">
            {!loaded
              ? 'Loading…'
              : servers.length === 0
                ? 'No servers yet. Add a local command or a remote URL, with OAuth where the service asks for it.'
                : `${connected} of ${servers.length} server${servers.length === 1 ? '' : 's'} connected${waiting ? ` · ${waiting} waiting for sign-in` : ''}.`}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setMcpOpen(true)}
          className="adw-btn adw-btn-suggested shrink-0"
        >
          Open MCP panel
        </button>
      </div>
    </div>
  )
}

export function SettingsModal() {
  const open = useUi((state) => state.settingsOpen)
  const tab = useUi((state) => state.settingsTab)
  const close = useUi((state) => state.closeSettings)
  const openSettings = useUi((state) => state.openSettings)
  const notify = useUi((state) => state.notify)
  const daemon = useSettings((state) => state.daemon)
  const contentRef = useRef<HTMLDivElement>(null)
  const activeIndex = Math.max(0, TABS.findIndex((item) => item.id === tab))
  const current = TABS[activeIndex]

  useEffect(() => {
    if (open) contentRef.current?.scrollTo({ top: 0 })
  }, [open, tab])

  const copyConfig = async () => {
    const path = daemon?.dataDir ?? '~/.createcode'
    try {
      await navigator.clipboard.writeText(path)
      notify(`Copied the data folder path: ${path}`, 'success')
    } catch {
      notify(`Data folder: ${path}`, 'info')
    }
  }

  return (
    <Modal
      open={open}
      onClose={close}
      labelledBy="settings-title"
      className="h-[94dvh] p-0 sm:h-[min(92dvh,900px)] sm:w-[min(1240px,97vw)]"
    >
      <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
        <aside className="hidden w-[270px] shrink-0 flex-col border-r border-line bg-sidebar sm:flex">
          <div className="px-4 pb-3 pt-4">
            <h2 id="settings-title" className="text-[16px] font-bold text-ink">
              Preferences
            </h2>
            <p className="text-[12px] text-muted">CreateCode · v4.2.0</p>
          </div>
          <nav className="flex-1 space-y-0.5 overflow-y-auto px-2 pb-3" aria-label="Preferences">
            {TABS.map((item) => {
              const Icon = item.icon
              const active = tab === item.id
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => openSettings(item.id as typeof tab)}
                  title={item.description}
                  aria-current={active ? 'page' : undefined}
                  className="adw-nav-row disabled:cursor-not-allowed disabled:opacity-45"
                >
                  <Icon size={16} className="shrink-0" />
                  <span className="min-w-0 flex-1 truncate text-left">{item.label}</span>
                  {item.soon && <span className="adw-badge adw-badge-accent text-link">Soon</span>}
                </button>
              )
            })}
          </nav>
          <p className="flex items-center gap-1.5 px-4 py-3 text-[12px] text-muted">
            <LockKeyhole size={12} /> Keys encrypted on this machine
          </p>
        </aside>

        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col bg-panel">
          <div className="thin-scroll flex shrink-0 gap-1 overflow-x-auto border-b border-line px-3 py-2 sm:hidden">
            {TABS.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => openSettings(item.id as typeof tab)}
                disabled={item.disabled}
                aria-pressed={tab === item.id}
                className={cn(
                  'h-8 shrink-0 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-45',
                  tab === item.id ? 'bg-ink/[.11] text-ink' : 'text-muted hover:bg-ink/[.07]',
                )}
              >
                {item.label}
              </button>
            ))}
          </div>

          <header className="adw-headerbar shrink-0 border-b border-line">
            <div className="min-w-0 flex-1">
              <h3 className="adw-headerbar-title truncate">{current.label}</h3>
              <p className="adw-headerbar-subtitle truncate">{current.description}</p>
            </div>
            <button
              type="button"
              onClick={() => void copyConfig()}
              className="adw-btn hidden h-8 sm:inline-flex"
              title={daemon?.dataDir ?? '~/.createcode'}
            >
              <HardDrive size={16} />
              Data folder
            </button>
            <button type="button" className="adw-icon-btn" onClick={close} aria-label="Close settings">
              <X size={16} />
            </button>
          </header>

          <div ref={contentRef} className="thin-scroll min-h-0 flex-1 overflow-y-auto pb-6">
            <div key={tab} className="settings-tab">
              {tab === 'general' && <GeneralTab />}
              {tab === 'models' && <ModelsTab />}
              {tab === 'tools' && <ToolsTab />}
              {tab === 'commands' && <CommandsTab />}
              {tab === 'search' && <SearchTab />}
              {tab === 'skills' && <SkillsTab />}
              {tab === 'mcp' && <McpLauncher />}
              {tab === 'deploy' && <DeployTab />}
              {tab === 'appearance' && <AppearanceTab />}
              {tab === 'about' && <AboutTab />}
            </div>
          </div>
        </div>
      </div>
    </Modal>
  )
}
