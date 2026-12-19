import { Modal, ModalHeader, Kbd } from './ui'
import { useUi } from '../store/ui'

interface Shortcut {
  keys: string[]
  label: string
}

const GROUPS: Array<{ title: string; description: string; items: Shortcut[] }> = [
  {
    title: 'App',
    description: 'Move around CreateCode without leaving the keyboard.',
    items: [
      { keys: ['Ctrl', 'K'], label: 'Open the command palette' },
      { keys: ['Ctrl', 'B'], label: 'Toggle the sidebar' },
      { keys: ['Ctrl', 'J'], label: 'Toggle the terminal' },
      { keys: ['Ctrl', '.'], label: 'Toggle the workspace panel' },
      { keys: ['Ctrl', ','], label: 'Open Preferences' },
      { keys: ['Ctrl', 'M'], label: 'Choose the model' },
      { keys: ['?'], label: 'Show this shortcut sheet' },
      { keys: ['Esc'], label: 'Close dialogs and menus' },
    ],
  },
  {
    title: 'Composer',
    description: 'Write messages and pull in files or prompts.',
    items: [
      { keys: ['Enter'], label: 'Send the message' },
      { keys: ['Shift', 'Enter'], label: 'Insert a new line' },
      { keys: ['/'], label: 'Pick a slash command or custom prompt' },
      { keys: ['@'], label: 'Attach a workspace file by name' },
      { keys: ['↑', '↓'], label: 'Move through suggestions' },
      { keys: ['Tab'], label: 'Accept the highlighted @-file' },
    ],
  },
  {
    title: 'Workspace files',
    description: 'Edit files in the workspace panel.',
    items: [{ keys: ['Ctrl', 'S'], label: 'Save the open file' }],
  },
]

function formatKey(key: string, mac: boolean) {
  if (!mac) return key
  if (key === 'Ctrl') return '⌘'
  if (key === 'Shift') return '⇧'
  if (key === 'Enter') return '↵'
  if (key === 'Esc') return '⎋'
  if (key === 'Tab') return '⇥'
  return key
}

export function ShortcutsModal() {
  const open = useUi((state) => state.shortcutsOpen)
  const setOpen = useUi((state) => state.setShortcutsOpen)
  const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)

  return (
    <Modal open={open} onClose={() => setOpen(false)} labelledBy="shortcuts-title">
      <div className="flex min-h-0 flex-1 flex-col">
        <ModalHeader
          title="Keyboard shortcuts"
          description="Every shortcut in CreateCode"
          id="shortcuts-title"
          onClose={() => setOpen(false)}
        />
        <div className="thin-scroll min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6">
          <div className="grid gap-3 sm:grid-cols-2">
            {GROUPS.map((group) => (
              <section key={group.title} className="adw-boxed p-3.5">
                <h3 className="text-[13px] font-bold text-ink">{group.title}</h3>
                <p className="mt-0.5 text-[12px] leading-relaxed text-muted">{group.description}</p>
                <ul className="mt-2 divide-y divide-line">
                  {group.items.map((item) => (
                    <li key={item.label} className="flex items-center justify-between gap-3 py-1.5">
                      <span className="min-w-0 text-[13px] text-ink">{item.label}</span>
                      <span className="flex shrink-0 items-center gap-1">
                        {item.keys.map((key) => (
                          <Kbd key={key}>{formatKey(key, mac)}</Kbd>
                        ))}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        </div>
      </div>
    </Modal>
  )
}
