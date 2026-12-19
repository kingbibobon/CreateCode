import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ClipboardEvent,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react'
import { FileText, ShieldCheck, Square, Upload, X } from 'lucide-react'
import type { Attachment, WorkspaceEntry } from '../types'
import { activeModelId, hasCredentials, useSettings } from '../store/settings'
import { useActiveModel, useProviderModels } from '../store/models'
import { useUi } from '../store/ui'
import { useWorkspace } from '../store/workspace'
import { effortLabel, EFFORT_LABELS } from '../data/providers'
import { effortOptions } from '../lib/reasoning'
import { PERMISSION_MODES, permissionLabel, permissionMode, permissionTools } from '../lib/permissions'
import { expandCustomCommand } from '../lib/custom-commands'
import { readWorkspaceFile } from '../lib/daemon'
import { cn, formatBytes, readFileAsDataUrl, readFileAsText } from '../lib/utils'
import { ModelDeck, ModelDeckTrigger } from './ModelDeck'
import { Popover, MenuLabel, MenuOption, TextButton } from './composer/Popover'
import { createPortal } from 'react-dom'
import { Kbd, Spinner } from './ui'
import { PlusMenu } from './composer/PlusMenu'
import { WorkspacePicker } from './composer/WorkspacePicker'
import { TodoDock } from './TodoList'

const TEXT_EXTENSIONS = /\.(txt|md|markdown|ts|tsx|js|jsx|mjs|cjs|json|css|scss|html|vue|svelte|py|go|rs|rb|java|kt|cs|c|h|cpp|hpp|php|swift|sh|bash|zsh|yml|yaml|toml|ini|sql|csv|xml|gitignore|env)$/i
const MAX_ATTACHMENTS = 6
const MAX_IMAGE_BYTES = 5 * 1024 * 1024
const MAX_TEXT_BYTES = 512 * 1024
const MAX_MENTIONS = 8

const IMAGE_MIMES: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
  gif: 'image/gif',
}

function imageMimeFor(path: string) {
  const match = /\.([a-z0-9]+)$/i.exec(path)
  return match ? IMAGE_MIMES[match[1].toLowerCase()] ?? '' : ''
}

interface ComposerCommand {
  name: string
  usage: string
  description: string
  takesArgs: boolean
  custom?: boolean
}

const SLASH_COMMANDS: ComposerCommand[] = [
  { name: 'search', usage: '/search <query>', description: 'Search the web and answer with sources', takesArgs: true },
  { name: 'plan', usage: '/plan [task]', description: 'Read-only investigation, then a plan', takesArgs: false },
  { name: 'build', usage: '/build [task]', description: 'Allow edits and commands', takesArgs: false },
  { name: 'new', usage: '/new', description: 'Start a new conversation', takesArgs: false },
  { name: 'workspace', usage: '/workspace', description: 'Open the folder panel', takesArgs: false },
  { name: 'deploy', usage: '/deploy', description: 'Deploy a project folder', takesArgs: false },
  { name: 'settings', usage: '/settings', description: 'Open settings', takesArgs: false },
  { name: 'compact', usage: '/compact [focus]', description: 'Summarise older context to free up space', takesArgs: true },
  { name: 'clear', usage: '/clear', description: 'Clear this conversation', takesArgs: false },
]

function newId() {
  return typeof crypto !== 'undefined' && 'randomUUID' in crypto
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(36).slice(2)}`
}

export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  onCommand,
  streaming,
  hints = false,
  autoFocus = false,
  placeholder = 'How can I help you today?',
  contextPct,
  contextTitle,
}: {
  value: string
  onChange: (value: string) => void
  onSend: (text: string, attachments: Attachment[]) => Promise<boolean> | boolean
  onStop: () => void
  onCommand?: (command: string, args: string) => Promise<boolean> | boolean
  streaming: boolean
  hints?: boolean
  autoFocus?: boolean
  placeholder?: string
  contextPct?: number
  contextTitle?: string
}) {
  const settings = useSettings()
  const update = useSettings((state) => state.update)
  const setMode = useSettings((state) => state.setMode)
  const notify = useUi((state) => state.notify)
  const focusToken = useUi((state) => state.composerFocus)
  const customCommands = useSettings((state) => state.customCommands)
  const entries = useWorkspace((state) => state.entries)
  const [attachments, setAttachments] = useState<Attachment[]>([])
  const [mentionIndex, setMentionIndex] = useState(0)
  const [mentionDismissed, setMentionDismissed] = useState(false)
  const [focused, setFocused] = useState(false)
  const [dragging, setDragging] = useState(false)
  const [pickerOpen, setPickerOpen] = useState(false)
  const [permissionOpen, setPermissionOpen] = useState(false)
  const [effortOpen, setEffortOpen] = useState(false)
  const [modeOpen, setModeOpen] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [commandIndex, setCommandIndex] = useState(0)
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  const fileRef = useRef<HTMLInputElement>(null)
  const modelTriggerRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'm') {
        event.preventDefault()
        setPickerOpen((open) => !open)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const rootRef = useRef<HTMLDivElement>(null)
  const modelId = activeModelId(settings)
  const providerModels = useProviderModels(settings.provider)
  const activeModel = useActiveModel()
  const connected = hasCredentials(settings)
  const efforts = effortOptions(activeModel)
  const permission = permissionMode(settings.tools)
  const modelLabel = !connected
    ? 'No provider'
    : modelId
      ? providerModels.find((model) => model.id === modelId)?.name ?? modelId
      : 'Select model'

  const allCommands = useMemo<ComposerCommand[]>(
    () => [
      ...SLASH_COMMANDS,
      ...customCommands.map((command) => ({
        name: command.name,
        usage: `/${command.name} [args]`,
        description: command.description || 'Custom prompt',
        takesArgs: true,
        custom: true,
      })),
    ],
    [customCommands],
  )

  const commandQuery = useMemo(() => {
    if (!value.startsWith('/') || value.includes('\n')) return null
    const first = value.slice(1).split(/\s/)[0]
    if (value.slice(1).includes(' ')) return null
    return first.toLowerCase()
  }, [value])

  const commandMatches = useMemo(() => {
    if (commandQuery === null) return []
    return allCommands.filter((command) => command.name.startsWith(commandQuery))
  }, [commandQuery, allCommands])

  const mentionQuery = useMemo(() => {
    if (value.includes('\n')) return null
    const match = /(?:^|\s)@([^\s@]*)$/.exec(value)
    return match ? match[1].toLowerCase() : null
  }, [value])

  const mentionMatches = useMemo(() => {
    if (mentionQuery === null) return []
    const attached = new Set(attachments.map((item) => item.name))
    return entries
      .filter((entry) => entry.type === 'file' && !attached.has(entry.name) && entry.path.toLowerCase().includes(mentionQuery))
      .slice(0, MAX_MENTIONS)
  }, [mentionQuery, entries, attachments])
  const showMentions = mentionMatches.length > 0 && !mentionDismissed

  useEffect(() => {
    setCommandIndex(0)
  }, [commandQuery])

  useEffect(() => {
    setMentionIndex(0)
    setMentionDismissed(false)
  }, [mentionQuery])

  useLayoutEffect(() => {
    const node = textareaRef.current
    if (!node) return
    node.style.height = 'auto'
    node.style.height = `${Math.min(Math.max(node.scrollHeight, 36), 220)}px`
  }, [value])

  useEffect(() => {
    if (!autoFocus) return
    if (!window.matchMedia('(pointer: fine)').matches) return
    const timer = window.setTimeout(() => textareaRef.current?.focus(), 80)
    return () => window.clearTimeout(timer)
  }, [autoFocus])

  useEffect(() => {
    if (focusToken > 0) textareaRef.current?.focus()
  }, [focusToken])

  useEffect(() => {
    if (!connected) setPickerOpen(false)
  }, [connected])

  useEffect(() => {
    if (activeModel && !efforts.length) update({ effort: 'medium' })
  }, [activeModel, efforts.length, update])

  const addFiles = async (files: File[]) => {
    if (files.length === 0) return
    let room = MAX_ATTACHMENTS - attachments.length
    if (room <= 0) {
      notify(`You can attach up to ${MAX_ATTACHMENTS} files per message.`, 'error')
      return
    }
    const accepted: Attachment[] = []
    for (const file of files) {
      if (room <= 0) {
        notify(`Only ${MAX_ATTACHMENTS} attachments were added.`, 'info')
        break
      }
      const isImage = /^image\/(png|jpeg|webp|gif)$/i.test(file.type)
      const isText = file.type.startsWith('text/') || TEXT_EXTENSIONS.test(file.name)
      if (isImage) {
        if (file.size > MAX_IMAGE_BYTES) {
          notify(`${file.name} is larger than 5 MB.`, 'error')
          continue
        }
        accepted.push({
          id: newId(),
          name: file.name,
          kind: 'image',
          mime: file.type,
          dataUrl: await readFileAsDataUrl(file),
          size: file.size,
        })
        room -= 1
      } else if (isText) {
        if (file.size > MAX_TEXT_BYTES) {
          notify(`${file.name} is larger than 512 KB.`, 'error')
          continue
        }
        accepted.push({
          id: newId(),
          name: file.name,
          kind: 'text',
          mime: file.type || 'text/plain',
          text: await readFileAsText(file),
          size: file.size,
        })
        room -= 1
      } else {
        notify(`Can't attach ${file.name}. Use an image, text or code file.`, 'error')
      }
    }
    if (accepted.length > 0) setAttachments((current) => [...current, ...accepted])
  }

  const attachMention = async (entry: WorkspaceEntry) => {
    if (attachments.length >= MAX_ATTACHMENTS) {
      notify(`You can attach up to ${MAX_ATTACHMENTS} files per message.`, 'error')
      return
    }
    if (attachments.some((item) => item.name === entry.name)) {
      notify(`${entry.name} is already attached.`, 'info')
      return
    }
    try {
      const file = await readWorkspaceFile(entry.path)
      const baseName = entry.path.split('/').pop() || entry.name
      const imageMime = imageMimeFor(entry.path)
      let attachment: Attachment
      if (file.binary) {
        if (!imageMime || !file.base64) {
          notify(`${baseName} is binary and cannot be attached as text.`, 'error')
          return
        }
        if (file.size > MAX_IMAGE_BYTES) {
          notify(`${baseName} is larger than 5 MB.`, 'error')
          return
        }
        attachment = {
          id: newId(),
          name: baseName,
          kind: 'image',
          mime: imageMime,
          dataUrl: `data:${imageMime};base64,${file.base64}`,
          size: file.size,
        }
      } else {
        if (file.size > MAX_TEXT_BYTES) {
          notify(`${baseName} is larger than 512 KB.`, 'error')
          return
        }
        attachment = {
          id: newId(),
          name: baseName,
          kind: 'text',
          mime: 'text/plain',
          text: file.content,
          size: file.size,
        }
      }
      setAttachments((current) => (current.length >= MAX_ATTACHMENTS ? current : [...current, attachment]))
      onChange(value.replace(/(^|\s)@[^\s@]*$/, '$1'))
      requestAnimationFrame(() => textareaRef.current?.focus())
    } catch (error) {
      notify(error instanceof Error ? error.message : `Could not read ${entry.path}.`, 'error')
    }
  }

  const submit = async () => {
    if (streaming || submitting) return
    const text = value.trim()
    if (!text && attachments.length === 0) return

    if (text.startsWith('/') && !attachments.length) {
      const [rawName, ...rest] = text.slice(1).split(/\s+/)
      const args = rest.join(' ').trim()
      const command = allCommands.find((entry) => entry.name === rawName.toLowerCase())
      if (command?.custom) {
        const snippet = customCommands.find((item) => item.name === command.name)
        if (snippet) {
          setSubmitting(true)
          setPickerOpen(false)
          try {
            const accepted = await onSend(expandCustomCommand(snippet.prompt, args), [])
            if (accepted) {
              onChange('')
              setAttachments([])
              requestAnimationFrame(() => textareaRef.current?.focus())
            }
          } catch (error) {
            notify(error instanceof Error ? error.message : 'That command failed.', 'error')
          } finally {
            setSubmitting(false)
          }
          return
        }
      }
      if (command && onCommand) {
        setSubmitting(true)
        try {
          const handled = await onCommand(command.name, args)
          if (handled) {
            onChange('')
            requestAnimationFrame(() => textareaRef.current?.focus())
          }
        } catch (error) {
          notify(error instanceof Error ? error.message : 'That command failed.', 'error')
        } finally {
          setSubmitting(false)
        }
        return
      }
    }

    setSubmitting(true)
    setPickerOpen(false)
    try {
      const accepted = await onSend(value, attachments)
      if (accepted) {
        onChange('')
        setAttachments([])
        requestAnimationFrame(() => textareaRef.current?.focus())
      }
    } catch (error) {
      notify(error instanceof Error ? error.message : 'The message could not be sent.', 'error')
    } finally {
      setSubmitting(false)
    }
  }

  const chooseCommand = (name: string, takesArgs: boolean) => {
    if (takesArgs) {
      onChange(`/${name} `)
      textareaRef.current?.focus()
      return
    }
    onChange(`/${name}`)
    window.setTimeout(() => void submitWith(`/${name}`), 0)
  }

  const submitWith = async (text: string) => {
    const [rawName] = text.slice(1).split(/\s+/)
    const command = allCommands.find((entry) => entry.name === rawName.toLowerCase())
    if (!command || command.custom || !onCommand) return
    setSubmitting(true)
    try {
      const handled = await onCommand(command.name, text.slice(1).split(/\s+/).slice(1).join(' '))
      if (handled) onChange('')
    } finally {
      setSubmitting(false)
    }
  }

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (showMentions) {
      if (event.key === 'ArrowDown') {
        event.preventDefault()
        setMentionIndex((index) => (index + 1) % mentionMatches.length)
        return
      }
      if (event.key === 'ArrowUp') {
        event.preventDefault()
        setMentionIndex((index) => (index - 1 + mentionMatches.length) % mentionMatches.length)
        return
      }
      if ((event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) || (event.key === 'Tab' && !event.shiftKey)) {
        event.preventDefault()
        const entry = mentionMatches[mentionIndex]
        if (entry) void attachMention(entry)
        return
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        setMentionDismissed(true)
        return
      }
    }
    if (commandMatches.length > 0) {
      if (event.key === 'ArrowDown') {
        event.preventDefault()
        setCommandIndex((index) => (index + 1) % commandMatches.length)
        return
      }
      if (event.key === 'ArrowUp') {
        event.preventDefault()
        setCommandIndex((index) => (index - 1 + commandMatches.length) % commandMatches.length)
        return
      }
      if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
        event.preventDefault()
        const command = commandMatches[commandIndex]
        if (command) chooseCommand(command.name, command.takesArgs)
        return
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        onChange('')
        return
      }
    }
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      if (streaming) return
      void submit()
    }
    if (event.key === 'Escape') setPickerOpen(false)
  }

  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = Array.from(event.clipboardData.files)
    if (files.length > 0) {
      event.preventDefault()
      void addFiles(files)
    }
  }

  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    setDragging(false)
    void addFiles(Array.from(event.dataTransfer.files))
  }

  const disabledSend = (!value.trim() && attachments.length === 0) || submitting || streaming
  const contextTone =
    contextPct === undefined ? '' : contextPct >= 95 ? 'text-danger' : contextPct >= 70 ? 'text-warning' : 'text-muted'

  return (
    <div ref={rootRef} className="relative w-full">
      <ModelDeck open={pickerOpen && connected} onClose={() => setPickerOpen(false)} />

      {showMentions && (
        <SlashMenu anchorRef={rootRef} label="Attach a file">
          <MenuLabel>Attach a file</MenuLabel>
          {mentionMatches.map((entry, index) => (
            <button
              key={entry.path}
              type="button"
              role="option"
              aria-selected={index === mentionIndex}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => void attachMention(entry)}
              className="adw-menu-item gap-2"
            >
              <FileText size={14} className="shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{entry.path}</span>
            </button>
          ))}
        </SlashMenu>
      )}

      {commandMatches.length > 0 && (
        <SlashMenu anchorRef={rootRef}>
          <MenuLabel>Commands</MenuLabel>
          {commandMatches.map((command, index) => (
            <button
              key={command.name}
              type="button"
              role="option"
              aria-selected={index === commandIndex}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => chooseCommand(command.name, command.takesArgs)}
              className="adw-menu-item gap-3"
            >
              <span className="shrink-0 font-mono text-[13px]">{command.usage}</span>
              <span className="min-w-0 flex-1 truncate text-[12px] text-muted">{command.description}</span>
            </button>
          ))}
        </SlashMenu>
      )}

      <TodoDock />

      <div className="mb-1 flex flex-wrap items-center gap-x-1">
        <WorkspacePicker />
      </div>

      <div
        onDragOver={(event) => {
          if (!event.dataTransfer.types.includes('Files')) return
          event.preventDefault()
          setDragging(true)
        }}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node)) setDragging(false)
        }}
        onDrop={onDrop}
        className={cn(
          'composer-shell relative border transition-colors duration-150',
          (focused || dragging) && 'is-focused',
        )}
      >
        {attachments.length > 0 && (
          <ul className="flex flex-wrap gap-2 px-3 pt-3" aria-label="Attachments">
            {attachments.map((attachment) => (
              <li key={attachment.id} className="attach-in">
                {attachment.kind === 'image' ? (
                  <div className="relative">
                    <img src={attachment.dataUrl} alt={attachment.name} className="h-14 w-14 rounded-[12px] border border-line object-cover" />
                    <button
                      type="button"
                      onClick={() => setAttachments((current) => current.filter((item) => item.id !== attachment.id))}
                      className="absolute -right-1.5 -top-1.5 flex h-5 w-5 items-center justify-center rounded-full border border-line bg-panel text-muted hover:text-ink"
                      aria-label={`Remove ${attachment.name}`}
                    >
                      <X size={12} />
                    </button>
                  </div>
                ) : (
                  <span className="inline-flex h-8 max-w-[240px] items-center gap-1.5 rounded-[8px] border border-line bg-raised pl-2 pr-1 text-[12px] text-ink">
                    <FileText size={14} className="shrink-0 text-muted" />
                    <span className="min-w-0 flex-1 truncate">{attachment.name}</span>
                    <span className="shrink-0 text-muted">{formatBytes(attachment.size)}</span>
                    <button
                      type="button"
                      onClick={() => setAttachments((current) => current.filter((item) => item.id !== attachment.id))}
                      className="flex h-6 w-6 shrink-0 items-center justify-center rounded-[8px] text-muted hover:bg-ink/[.1] hover:text-ink"
                      aria-label={`Remove ${attachment.name}`}
                    >
                      <X size={12} />
                    </button>
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}

        <textarea
          ref={textareaRef}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          placeholder={placeholder}
          rows={1}
          aria-label="Message CreateCode"
          className="block w-full resize-none bg-transparent px-4 pb-1 pt-3 text-[13px] leading-[1.5] text-ink outline-none placeholder:text-faint"
          style={{ minHeight: 44, maxHeight: 220 }}
        />

        <div className="flex items-center justify-between gap-2 px-2 pb-2 pt-1">
          <div className="flex min-w-0 items-center gap-0.5">
            <PlusMenu onAddFiles={() => fileRef.current?.click()} />
            <Popover
              open={modeOpen}
              onClose={() => setModeOpen(false)}
              width={310}
              trigger={
                <TextButton
                  open={modeOpen}
                  onClick={() => {
                    setPermissionOpen(false)
                    setEffortOpen(false)
                    setModeOpen((open) => !open)
                  }}
                  title="Build edits files and runs commands; Plan is read-only"
                >
                  {settings.mode === 'plan' ? 'Plan' : 'Build'}
                </TextButton>
              }
            >
              <MenuLabel>Mode</MenuLabel>
              <MenuOption
                selected={settings.mode === 'build'}
                label="Build"
                hint="Edit files and run commands"
                onClick={() => {
                  setMode('build')
                  setModeOpen(false)
                }}
              />
              <MenuOption
                selected={settings.mode === 'plan'}
                label="Plan"
                hint="Read-only investigation"
                onClick={() => {
                  setMode('plan')
                  setModeOpen(false)
                }}
              />
            </Popover>
            <Popover
              open={permissionOpen}
              onClose={() => setPermissionOpen(false)}
              width={350}
              trigger={
                <TextButton
                  open={permissionOpen}
                  onClick={() => {
                    setEffortOpen(false)
                    setModeOpen(false)
                    setPermissionOpen((open) => !open)
                  }}
                  title="Choose how much CreateCode can do without asking"
                >
                  {permissionLabel(permission)}
                </TextButton>
              }
            >
              <MenuLabel>Permissions</MenuLabel>
              {PERMISSION_MODES.map((entry) => (
                <MenuOption
                  key={entry.value}
                  selected={permission === entry.value}
                  label={entry.label}
                  hint={entry.description}
                  onClick={() => {
                    update({ tools: permissionTools(settings.tools, entry.value) })
                    setPermissionOpen(false)
                  }}
                />
              ))}
            </Popover>
            {efforts.length > 1 && (
              <Popover
                open={effortOpen}
                onClose={() => setEffortOpen(false)}
                width={320}
                trigger={
                  <TextButton
                    open={effortOpen}
                    onClick={() => {
                      setPermissionOpen(false)
                      setModeOpen(false)
                      setEffortOpen((open) => !open)
                    }}
                    title="Reasoning effort for this model"
                  >
                    {effortLabel(settings.effort)}
                  </TextButton>
                }
              >
                <MenuLabel>Effort</MenuLabel>
                {efforts.map((effort) => (
                  <MenuOption
                    key={effort}
                    selected={settings.effort === effort}
                    label={EFFORT_LABELS[effort].label}
                    hint={EFFORT_LABELS[effort].description}
                    onClick={() => {
                      update({ effort })
                      setEffortOpen(false)
                    }}
                  />
                ))}
              </Popover>
            )}
            <input
              ref={fileRef}
              type="file"
              multiple
              accept="image/png,image/jpeg,image/webp,image/gif,.md,.markdown,.txt,.ts,.tsx,.js,.jsx,.json,.css,.html,.py,.go,.rs,.rb,.java,.cs,.sh,.yml,.yaml,.toml,.sql"
              className="hidden"
              onChange={(event) => {
                if (event.target.files) void addFiles(Array.from(event.target.files))
                event.target.value = ''
              }}
            />
          </div>

          <div className="flex min-w-0 shrink-0 items-center gap-1">
            {contextPct !== undefined && (
              <span className={cn('hidden px-1 text-[12px] tabular-nums sm:inline', contextTone)} title={contextTitle}>
                {contextPct}%
              </span>
            )}
            <ModelDeckTrigger
              triggerRef={modelTriggerRef}
              label={modelLabel}
              open={pickerOpen}
              disabled={!connected}
              onClick={() => setPickerOpen((open) => !open)}
              title={connected ? 'Choose a model (Ctrl M)' : 'Add a provider key in Settings first'}
            />
            {streaming ? (
              <button
                type="button"
                onClick={onStop}
                className="flex h-8 w-8 items-center justify-center rounded-full bg-ink/[.12] text-ink transition-all duration-150 hover:bg-ink/[.2] active:scale-90"
                aria-label="Stop generating"
                title="Stop"
              >
                <Square size={11} fill="currentColor" />
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void submit()}
                disabled={disabledSend}
                className={cn(
                  'flex h-8 w-8 items-center justify-center rounded-full transition-all duration-200 ease-out active:scale-90',
                  disabledSend
                    ? 'cursor-not-allowed bg-ink/[.08] text-faint'
                    : 'bg-accent text-on-accent hover:bg-accent/90 active:bg-accent/80',
                )}
                aria-label="Send message"
                title="Send (Enter)"
              >
                {submitting ? <Spinner size={16} /> : <ArrowUpIcon />}
              </button>
            )}
          </div>
        </div>

        {dragging && (
          <div className="overlay-in absolute inset-0 z-20 flex flex-col items-center justify-center gap-1 rounded-[12px] border-2 border-dashed border-accent bg-panel">
            <Upload size={20} className="text-link" />
            <p className="text-[13px] font-semibold text-ink">Drop files to attach</p>
            <p className="text-[12px] text-muted">Images up to 5 MB · text up to 512 KB</p>
          </div>
        )}
      </div>

      {hints && (
        <div className="mt-2.5 flex items-center justify-between gap-4 px-1 text-[12px] text-muted">
          <span className="hidden items-center gap-1.5 sm:inline-flex">
            <Kbd>Enter</Kbd> send
            <span className="mx-0.5 text-faint">·</span>
            <Kbd>Shift</Kbd>
            <Kbd>Enter</Kbd> new line
            <span className="mx-0.5 text-faint">·</span>
            <Kbd>/</Kbd> commands
            <span className="mx-0.5 text-faint">·</span>
            <Kbd>@</Kbd> files
          </span>
          <span className="flex items-center gap-1.5 sm:ml-auto">
            <ShieldCheck size={14} />
            Local daemon · keys encrypted at rest
          </span>
        </div>
      )}
    </div>
  )
}

function ArrowUpIcon() {
  return (
    <svg viewBox="0 0 16 16" width="17" height="17" fill="none" aria-hidden="true">
      <path d="M8 12.8V3.4M4 7.4 8 3.4l4 4" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

/** Command list: portalled and fixed-positioned so nothing on the welcome screen can cover it. */
function SlashMenu({
  anchorRef,
  label = 'Commands',
  children,
}: {
  anchorRef: RefObject<HTMLDivElement | null>
  label?: string
  children: ReactNode
}) {
  const [box, setBox] = useState<{ left: number; width: number; bottom?: number; top?: number; maxHeight: number } | null>(null)
  useLayoutEffect(() => {
    const measure = () => {
      const anchor = anchorRef.current
      if (!anchor) return
      const rect = anchor.getBoundingClientRect()
      const width = Math.min(Math.max(rect.width, 360), 560, window.innerWidth - 16)
      const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
      const above = rect.top - 16
      const below = window.innerHeight - rect.bottom - 16
      if (above >= 150 || above >= below) setBox({ left, width, bottom: window.innerHeight - rect.top + 8, maxHeight: Math.min(360, above) })
      else setBox({ left, width, top: rect.bottom + 8, maxHeight: Math.min(360, below) })
    }
    measure()
    window.addEventListener('resize', measure)
    window.addEventListener('scroll', measure, true)
    return () => {
      window.removeEventListener('resize', measure)
      window.removeEventListener('scroll', measure, true)
    }
  }, [anchorRef])
  if (!box) return null
  return createPortal(
    <div
      role="listbox"
      aria-label={label}
      style={{ left: box.left, width: box.width, bottom: box.bottom, top: box.top, maxHeight: box.maxHeight }}
      className="adw-popover thin-scroll fixed z-[95] overflow-y-auto overscroll-contain"
    >
      {children}
    </div>,
    document.body,
  )
}
