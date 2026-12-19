import { useChats } from '../store/chats'
import { useSettings } from '../store/settings'

export function notificationsSupported(): boolean {
  return typeof window !== 'undefined' && 'Notification' in window
}

/** Ask the browser or desktop shell for notification permission (needs a user gesture). */
export async function requestNotifyPermission(): Promise<boolean> {
  if (!notificationsSupported()) return false
  if (Notification.permission === 'granted') return true
  if (Notification.permission === 'denied') return false
  try {
    return (await Notification.requestPermission()) === 'granted'
  } catch {
    return false
  }
}

/** Tell the user a turn finished when CreateCode is hidden or in the background. */
export function notifyTurnFinish(sessionId: string): void {
  if (!notificationsSupported()) return
  if (!document.hidden && document.hasFocus()) return
  if (Notification.permission !== 'granted') return
  if (!useSettings.getState().notifyOnFinish) return
  const session = useChats.getState().sessions.find((item) => item.id === sessionId)
  try {
    const notification = new Notification(session?.title || 'CreateCode', {
      body: 'The turn is finished.',
      tag: `createcode-turn-${sessionId}`,
    })
    notification.onclick = () => {
      window.focus()
      useChats.getState().setActive(sessionId)
      notification.close()
    }
  } catch {
    // Notifications can be blocked by policy or unavailable in this shell.
  }
}
