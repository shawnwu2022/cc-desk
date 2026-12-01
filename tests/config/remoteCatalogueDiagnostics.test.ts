import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

it('distinguishes an unavailable source from a changing source in fixed desktop diagnostics', () => {
  const owner = readFileSync('src-tauri/src/remote_native_observer_catalogue_owner.rs', 'utf8')
  const start = owner.indexOf("let status = match rows")
  const end = owner.indexOf("let pause = if let Some", start)
  expect(start >= 0 && end > start).toBe(true)
  const source = owner.slice(start, end)
  expect(source).toMatch(/"REMOTE_CATALOGUE_SOURCE_UNAVAILABLE"\s*=>\s*"source_unavailable"/)
  expect(source).toMatch(/"REMOTE_CATALOGUE_SOURCE_CHANGED"\s*=>\s*"source_changed"/)
  expect(source).toMatch(/_\s*=>\s*"source_failed"/)
  expect(source).toMatch(/"desktop_cache outcome=\{\} elapsed_ms=\{\}",\s*status,\s*observed\.elapsed\(\)\.as_millis\(\)/)
})
