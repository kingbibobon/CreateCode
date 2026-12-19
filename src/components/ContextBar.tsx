/**
 * ContextBar — quiet 12px context-usage status shown in the headerbar.
 *
 * Shows used / total context tokens, percentage and spent credits as plain tabular text.
 * While the session is compacting it shows a spinner and "Compacting…". Text grades from
 * neutral → warning → danger as the context window fills up.
 */

import { useMemo } from 'react'
import type { ModelInfo, Message } from '../types'
import { getContextUsage, AUTO_COMPACT_THRESHOLD } from '../lib/context'
import { useRuntime } from '../store/ui'
import { formatCredits, sumCost } from '../lib/credits'
import { Spinner } from './ui'

interface ContextBarProps {
  messages: Message[]
  model: ModelInfo | null
  sessionId: string | null
}

function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
  if (n >= 1_000) return `${(n / 1_000).toFixed(0)}k`
  return String(n)
}

export function ContextBar({ messages, model, sessionId }: ContextBarProps) {
  const usage = useMemo(() => getContextUsage(messages, model), [messages, model])
  const spent = useMemo(() => sumCost(messages), [messages])
  const compacting = useRuntime((state) => (sessionId ? Boolean(state.compacting[sessionId]) : false))

  if (messages.length === 0) return null

  const { pct, used, limit } = usage
  const isDanger = pct >= AUTO_COMPACT_THRESHOLD * 100
  const isWarning = pct >= 70 && !isDanger

  return (
    <div
      className="context-pill"
      data-tone={isDanger ? 'danger' : isWarning ? 'warning' : 'ok'}
      title={`Context window: ~${used.toLocaleString()} of ${limit.toLocaleString()} tokens used (${pct}%)${spent > 0 ? ` · ${formatCredits(spent)} spent` : ''}`}
      aria-label={`Context window used: ${pct}%`}
    >
      {compacting ? (
        <>
          <Spinner size={12} />
          <span>Compacting…</span>
        </>
      ) : (
        <>
          <span className="context-track" aria-hidden="true">
            <span className="context-fill" style={{ width: `${Math.max(4, Math.min(100, pct))}%` }} />
          </span>
          <span className="font-semibold">{pct}%</span>
          <span className="context-detail opacity-80">
            {formatTokens(used)} / {formatTokens(limit)}
          </span>
          {spent > 0 && (
            <span className="opacity-80">
              <span className="context-detail opacity-50"> · </span>
              {formatCredits(spent)}
            </span>
          )}
        </>
      )}
    </div>
  )
}
