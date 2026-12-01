export function applyBrowserSystemTheme() {
  const systemTheme = window.matchMedia?.('(prefers-color-scheme: dark)')
  const update = () => { document.documentElement.dataset.theme = systemTheme?.matches ? 'dark' : 'light' }
  update()
  if (systemTheme?.addEventListener) systemTheme.addEventListener('change', update)
  else systemTheme?.addListener(update)
}
