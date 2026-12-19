import test from 'node:test'
import assert from 'node:assert/strict'
import { expandCustomCommand, sanitizeCustomCommands } from './custom-commands.ts'

test('custom command expansion fills {{args}} or appends arguments', () => {
  assert.equal(expandCustomCommand('Review: {{args}}', 'src/app.ts'), 'Review: src/app.ts')
  assert.equal(expandCustomCommand('Explain this.', 'the diff'), 'Explain this.\n\nthe diff')
  assert.equal(expandCustomCommand('Explain this.', '   '), 'Explain this.')
})

test('custom commands drop reserved, duplicate and invalid entries', () => {
  const result = sanitizeCustomCommands([
    { name: 'Review', description: 'Check a diff', prompt: 'Review {{args}}' },
    { name: 'review', prompt: 'Duplicate' },
    { name: 'plan', prompt: 'Reserved' },
    { name: 'Bad Name', prompt: 'Invalid' },
    { name: 'empty', prompt: '   ' },
    null,
  ])
  assert.deepEqual(result, [{ name: 'review', description: 'Check a diff', prompt: 'Review {{args}}' }])
})
