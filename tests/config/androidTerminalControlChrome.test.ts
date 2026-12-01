import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

it('AndroidTerminal_ExplicitJumpDoesNotFocusOrSend_001', () => {
  const panel = readFileSync('android-client/src/cn/ccdesk/android/TerminalControlPanel.java', 'utf8')
  expect(panel).toContain('jumpToLatest.setOnClickListener(unused -> scheduleScroll(viewport.returnToLatest()))')
  const scroll = panel.slice(panel.indexOf('private void scheduleScroll('), panel.indexOf('private void removePendingLayout('))
  expect(scroll).toContain('viewport.follow(exactLayout)')
  expect(scroll).not.toMatch(/requestFocus\(|actions\.send|actions\.key|draft\.getText/)
  expect(panel.includes('console.fullScroll(')).toBe(false)
  expect(panel.includes('stop.setOnClickListener(unused -> leave())')).toBe(true)
  expect(panel.includes('uncertain = true;')).toBe(true)
})


it('AndroidTerminal_KeyShelfUsesImeInsetsAndKeepsActionsExplicit_002', () => {
  const panel = readFileSync('android-client/src/cn/ccdesk/android/TerminalControlPanel.java', 'utf8')
  const activity = readFileSync('android-client/src/cn/ccdesk/android/MainActivity.java', 'utf8')
  expect(activity).toContain('setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)')
  expect(activity).toContain('controlPanel.requestApplyInsets()')
  expect(panel).toContain('Math.max(safe.bottom, ime.bottom)')
  expect(panel).toContain('keyShelf.updateIme(insets.isVisible(WindowInsets.Type.ime()))')
  const keyOrder = panel.match(/Key\[\] order = \{([^}]+)\}/)?.[1]
  expect(keyOrder?.match(/Key\.[A-Z_]+/g)?.sort()).toEqual([
    'Key.BACKSPACE', 'Key.CTRL_C', 'Key.DOWN', 'Key.ENTER', 'Key.ESCAPE', 'Key.LEFT', 'Key.RIGHT', 'Key.TAB', 'Key.UP',
  ])
  expect(panel).toContain('request(false, (completion) -> actions.key(key, completion))')
  expect(panel).toContain('draft.setEnabled(!closed && !uncertain && !(pending && pendingText))')
  expect(panel).toContain('boolean enabled = active && !pending && !closed;')
  expect(panel).toContain('send.setEnabled(enabled && draft.length() != 0)')
  const pasteStart = panel.indexOf('private void pasteIntoDraft(')
  const pasteEnd = panel.indexOf('private void scheduleScroll(', pasteStart)
  const paste = panel.slice(pasteStart, pasteEnd)
  expect(panel).toContain('paste.setOnClickListener(unused -> pasteIntoDraft())')
  expect(paste).toContain('draft.getText().replace(')
  expect(paste).toContain('draft.requestFocus()')
  expect(paste).not.toMatch(/actions\.(send|key)|request\(/)
  expect(panel.slice(0, pasteStart) + panel.slice(pasteEnd)).not.toMatch(/requestFocus\(/)
  expect(panel).not.toMatch(/showSoftInput\(|setOnEditorActionListener\(/)
})
