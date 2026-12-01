import { expect, test } from '@playwright/test'
import { readFile } from 'node:fs/promises'
import { extname, resolve, sep } from 'node:path'

test.use({ serviceWorkers: 'block' })

const types: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' }

for (const prefix of ['', '/mobile']) {
  test(`BrowserPairingEntry_PackagedSiblingNavigation_${prefix ? 'subpath' : 'root'}`, async ({ page, context }) => {
    const site = resolve(process.env.CC_DESK_TEST_ONLY_BROWSER_SITE ?? 'dist')
    const origin = 'https://desk.invalid'
    const terminal = origin + prefix + '/browser-remote.html'
    const registration = origin + prefix + '/browser-registration.html'
    let profileReads = 0, registrationReads = 0
    await context.route('**/*', async route => {
      const url = new URL(route.request().url())
      if (url.origin !== origin || !url.pathname.startsWith(prefix + '/')) return route.abort()
      const path = url.pathname.slice(prefix.length)
      const headers = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' }
      if (path === '/browser-profile.js') { profileReads++; return route.fulfill({ status: 404, headers }) }
      if (path === '/browser-registration.js') registrationReads++
      const file = resolve(site, '.' + path)
      if (!file.startsWith(site + sep)) return route.abort()
      try { await route.fulfill({ headers, contentType: types[extname(file)], body: await readFile(file) }) }
      catch { await route.fulfill({ status: 404, headers }) }
    })

    await page.goto(terminal)
    await expect(page.getByRole('status')).toContainText('Locked')
    const pair = page.getByRole('link', { name: 'Pair this device' })
    await expect(pair).toHaveAttribute('href', './browser-registration.html', { timeout: 1500 })
    await expect(page.getByText(/reload this page before refreshing again/i)).toBeVisible()
    expect(profileReads).toBe(0)
    expect(registrationReads).toBe(0)
    const refresh = page.getByRole('button', { name: 'Refresh snapshot' })
    await refresh.click()
    await expect.poll(() => profileReads).toBe(1)
    await expect(refresh).toBeEnabled()
    await refresh.click()
    await expect(refresh).toBeEnabled()
    expect(profileReads).toBe(1)

    await pair.click()
    await expect(page).toHaveURL(registration)
    await expect(page.getByRole('heading', { name: 'Pair this device' })).toBeVisible()
    expect(registrationReads).toBe(0)
    await page.getByRole('link', { name: 'Open terminal' }).click()
    await expect(page).toHaveURL(terminal)
    await expect(page.getByRole('status')).toContainText('Locked')
    expect(profileReads).toBe(1)
    await refresh.click()
    await expect.poll(() => profileReads).toBe(2)
  })
}
