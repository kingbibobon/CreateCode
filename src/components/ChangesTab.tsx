import { useEffect, useMemo, useState } from 'react'
import { Check, FileDiff as FileDiffIcon, RotateCcw } from 'lucide-react'
import type { ChatSession } from '../types'
import { restoreCheckpoint } from '../lib/daemon'
import { formatRelativeTime } from '../lib/utils'
import { useChats } from '../store/chats'
import { useUi } from '../store/ui'
import { useWorkspace } from '../store/workspace'
import { diffForTool } from './ToolCallCard'
import { FileIcon } from './FileIcon'
import { Spinner } from './ui'

const FILE_TOOLS = new Set(['write_file', 'edit_file', 'rewrite_file'])

export interface ChangedFile {
  path: string
  edits: number
  added: number
  removed: number
}

export interface TurnChanges {
  turnId: string
  label: string
  at: number
  files: ChangedFile[]
}

/** Files the agent wrote or edited in a conversation, grouped by user turn (newest first). */
export function collectSessionChanges(session: ChatSession | undefined): TurnChanges[] {
  if (!session) return []
  const turns: TurnChanges[] = []
  const byTurn = new Map<string, { turn: TurnChanges; files: Map<string, ChangedFile> }>()
  let currentTurnId = ''
  let currentLabel = 'Conversation'
  for (const message of session.messages) {
    if (message.role === 'user') {
      currentTurnId = message.id
      const first = message.content.replace(/\s+/g, ' ').trim()
      currentLabel = first.length > 64 ? `${first.slice(0, 64).trim()}…` : first || 'Message'
      continue
    }
    if (message.role !== 'tool') continue
    if (!FILE_TOOLS.has(message.call.name)) continue
    if (message.status === 'error' || message.status === 'denied') continue
    const rawPath = message.call.args?.path
    const path = typeof rawPath === 'string' ? rawPath.trim().replace(/^\/+/, '') : ''
    if (!path) continue
    const turnId = currentTurnId || `turn-${message.id}`
    let group = byTurn.get(turnId)
    if (!group) {
      group = { turn: { turnId, label: currentLabel, at: message.createdAt, files: [] }, files: new Map() }
      byTurn.set(turnId, group)
      turns.push(group.turn)
    }
    let file = group.files.get(path)
    if (!file) {
      file = { path, edits: 0, added: 0, removed: 0 }
      group.files.set(path, file)
      group.turn.files.push(file)
    }
    file.edits += 1
    const diff = diffForTool(message)
    if (diff) {
      file.added += diff.added
      file.removed += diff.removed
    }
    group.turn.at = Math.max(group.turn.at, message.createdAt)
  }
  return turns.reverse()
}

export function ChangesTab({ onShowFile }: { onShowFile: () => void }) {
  const sessions = useChats((state) => state.sessions)
  const activeId = useChats((state) => state.activeId)
  const setActiveFile = useWorkspace((state) => state.setActiveFile)
  const notify = useUi((state) => state.notify)
  const askConfirm = useUi((state) => state.askConfirm)
  const session = useMemo(() => sessions.find((item) => item.id === activeId), [sessions, activeId])
  const turns = useMemo(() => collectSessionChanges(session), [session])
  const [restored, setRestored] = useState<Record<string, boolean>>({})
  const [busy, setBusy] = useState<string | null>(null)

  useEffect(() => {
    setRestored({})
    setBusy(null)
  }, [activeId])

  const totalFiles = turns.reduce((total, turn) => total + turn.files.length, 0)

  const restore = async (turn: TurnChanges, paths?: string[]) => {
    if (busy) return
    const single = paths && paths.length === 1 ? paths[0] : null
    const count = paths ? paths.length : turn.files.length
    const confirmed = await askConfirm({
      title: single ? `Restore ${single}?` : `Restore ${count} file${count === 1 ? '' : 's'}?`,
      body: single
        ? `The contents of ${single} from before this turn replace the current version on disk.`
        : 'The files from before this turn replace their current versions on disk. Other files in the workspace are not touched.',
      confirmLabel: 'Restore',
    })
    if (!confirmed) return
    const key = paths ? `file:${turn.turnId}::${paths[0]}` : `turn:${turn.turnId}`
    setBusy(key)
    try {
      const result = await restoreCheckpoint(turn.turnId, paths)
      const handled = [...result.restored, ...result.removed, ...result.skipped]
      setRestored((current) => {
        const next = { ...current }
        const targets = handled.length > 0 ? handled : paths ?? turn.files.map((file) => file.path)
        for (const path of targets) next[`${turn.turnId}::${path}`] = true
        return next
      })
      await useWorkspace.getState().refresh().catch(() => undefined)
      const total = result.restored.length + result.removed.length
      notify(
        result.skipped.length > 0
          ? `Restored ${total} file${total === 1 ? '' : 's'}; ${result.skipped.length} skipped (binary or too large).`
          : `Restored ${total} file${total === 1 ? '' : 's'}.`,
        'success',
      )
    } catch (error) {
      notify(error instanceof Error ? error.message : 'Could not restore that checkpoint.', 'error')
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-line px-3 py-2.5">
        <FileDiffIcon size={16} className="shrink-0 text-muted" />
        <div className="min-w-0 flex-1">
          <p className="text-[13px] font-semibold text-ink">Changes in this conversation</p>
          <p className="text-[12px] text-muted">
            {totalFiles === 0 ? 'No file edits to review' : `${totalFiles} file${totalFiles === 1 ? '' : 's'} edited by the agent`}
          </p>
        </div>
      </div>

      {turns.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
          <FileDiffIcon size={32} className="text-muted" />
          <p className="text-[16px] font-bold text-ink">No changes yet</p>
          <p className="max-w-[270px] text-[13px] leading-relaxed text-muted">
            Files the agent writes or edits in this conversation appear here, with their line changes and a one-click undo.
          </p>
        </div>
      ) : (
        <div className="thin-scroll min-h-0 flex-1 overflow-y-auto">
          {turns.map((turn) => {
            const turnBusy = busy === `turn:${turn.turnId}`
            const turnRestored = turn.files.every((file) => restored[`${turn.turnId}::${file.path}`])
            return (
              <section key={turn.turnId} className="border-b border-line px-3 py-2.5">
                <div className="mb-1.5 flex items-center gap-2">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[12px] font-semibold text-ink" title={turn.label}>
                      {turn.label}
                    </p>
                    <p className="text-[11px] text-muted">
                      {turn.files.length} file{turn.files.length === 1 ? '' : 's'} · {formatRelativeTime(turn.at)}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => void restore(turn)}
                    disabled={busy !== null || turnRestored}
                    className="adw-btn h-7 shrink-0 px-2 text-[12px]"
                    title={turnRestored ? 'Already restored' : 'Restore every file edited in this turn'}
                  >
                    {turnBusy ? <Spinner size={12} /> : turnRestored ? <Check size={12} /> : <RotateCcw size={12} />}
                    {turnRestored ? 'Restored' : 'Restore turn'}
                  </button>
                </div>
                <ul className="space-y-0.5">
                  {turn.files.map((file) => {
                    const key = `${turn.turnId}::${file.path}`
                    const rowBusy = busy === `file:${key}`
                    const done = Boolean(restored[key])
                    return (
                      <li key={file.path} className="flex items-center gap-1 rounded-[8px] pr-1 hover:bg-ink/[.05]">
                        <button
                          type="button"
                          onClick={() => {
                            setActiveFile(file.path)
                            onShowFile()
                          }}
                          className="flex min-w-0 flex-1 items-center gap-1.5 rounded-[8px] px-1.5 py-1.5 text-left"
                          title={`Open ${file.path}`}
                        >
                          <FileIcon name={file.path.split('/').pop() ?? file.path} size={16} />
                          <span className="min-w-0 flex-1 truncate font-mono text-[12px] text-ink">{file.path}</span>
                          {file.edits > 1 && <span className="shrink-0 text-[11px] text-muted">{file.edits}×</span>}
                          <span className="shrink-0 font-mono text-[11px] tabular-nums text-success">+{file.added}</span>
                          <span className="shrink-0 font-mono text-[11px] tabular-nums text-danger">−{file.removed}</span>
                        </button>
                        {done ? (
                          <span className="flex shrink-0 items-center gap-1 pr-1.5 text-[11px] text-muted">
                            <Check size={12} /> Restored
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={() => void restore(turn, [file.path])}
                            disabled={busy !== null}
                            className="adw-icon-btn adw-icon-btn-sm"
                            title={`Restore ${file.path}`}
                            aria-label={`Restore ${file.path}`}
                          >
                            {rowBusy ? <Spinner size={12} /> : <RotateCcw size={12} />}
                          </button>
                        )}
                      </li>
                    )
                  })}
                </ul>
              </section>
            )
          })}
        </div>
      )}
    </div>
  )
}
