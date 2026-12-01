import { expect, test } from '@playwright/test'
import { readFile } from 'node:fs/promises'
import { extname, resolve, sep } from 'node:path'

test.use({ serviceWorkers: 'block' })

const contentType: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' }

for (const entry of ['browser-remote', 'browser-registration']) {
  test(`BrowserSystemTheme_${entry}_TracksPreferenceOnLoadAndChange`, async ({ page, context }) => {
    const site = resolve(process.env.CC_DESK_TEST_ONLY_BROWSER_SITE ?? 'dist')
    await context.route('**/*', async route => {
      const url = new URL(route.request().url())
      if (url.origin !== 'https://desk.invalid' || !url.pathname.startsWith('/mobile/')) return route.abort()
      const file = resolve(site, '.' + url.pathname.slice('/mobile'.length))
      if (!file.startsWith(site + sep)) return route.abort()
      try {
        await route.fulfill({
          headers: { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' },
          contentType: contentType[extname(file)],
          body: await readFile(file),
        })
      } catch { await route.fulfill({ status: 404 }) }
    })

    const root = page.locator('html')
    const body = page.locator('body')
    await page.emulateMedia({ colorScheme: 'light' })
    await page.goto(`https://desk.invalid/mobile/${entry}.html`)
    await expect(root).toHaveAttribute('data-theme', 'light')
    await expect(root).toHaveCSS('color-scheme', 'light')
    await expect(body).toHaveCSS('background-color', 'rgb(250, 249, 246)')

    await page.emulateMedia({ colorScheme: 'dark' })
    await expect(root).toHaveAttribute('data-theme', 'dark')
    await expect(root).toHaveCSS('color-scheme', 'dark')
    await expect(body).toHaveCSS('background-color', 'rgb(28, 26, 23)')
    await page.reload()
    await expect(root).toHaveAttribute('data-theme', 'dark')
    await expect(root).toHaveCSS('color-scheme', 'dark')
    await expect(body).toHaveCSS('background-color', 'rgb(28, 26, 23)')

    await page.emulateMedia({ colorScheme: 'light' })
    await expect(root).toHaveAttribute('data-theme', 'light')
    await expect(root).toHaveCSS('color-scheme', 'light')
    await expect(body).toHaveCSS('background-color', 'rgb(250, 249, 246)')
  })
}
