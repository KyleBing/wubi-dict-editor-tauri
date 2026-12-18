export const FONT_SIZE_DEFAULT = 13
export const FONT_SIZE_MIN = 12
export const FONT_SIZE_MAX = 16

export function normalizeFontSize(fontSize) {
  const size = Number(fontSize)
  if (!Number.isFinite(size)) return FONT_SIZE_DEFAULT
  return Math.min(FONT_SIZE_MAX, Math.max(FONT_SIZE_MIN, Math.round(size)))
}

export function systemPrefersDark() {
  return typeof window !== 'undefined' &&
    window.matchMedia &&
    window.matchMedia('(prefers-color-scheme: dark)').matches
}

export function applyTheme(theme) {
  const root = document.documentElement
  root.classList.remove('theme-auto', 'theme-dark', 'theme-white')
  if (theme === 'black') root.classList.add('theme-dark')
  else if (theme === 'white') root.classList.add('theme-white')
  else root.classList.add('theme-auto')
}

export function getListItemMetrics(fontSize) {
  const fzMain = normalizeFontSize(fontSize)
  const fzList = fzMain + 1 // 与 main.css 中 --fz-list 保持一致
  const paddingY = Math.max(2, Math.floor((fzMain - 6) / 2)) // 12->3, 13->3, 14->4, 15->4, 16->5
  const itemHeight = fzMain * 2 - 2 // 12->22, 13->24, 14->26, 15->28, 16->30
  const lineHeight = itemHeight - paddingY * 2 // 12->16, 13->18, 14->18, 15->20, 16->20
  return { fzMain, fzList, paddingY, lineHeight, itemHeight }
}

export function applyFontSize(fontSize) {
  const root = document.documentElement
  const { fzMain, paddingY, lineHeight, itemHeight } = getListItemMetrics(fontSize)
  root.style.setProperty('--fz-main', `${fzMain}px`)
  root.style.setProperty('--item-padding-y', `${paddingY}px`)
  root.style.setProperty('--item-line-height', `${lineHeight}px`)
  root.style.setProperty('--item-height', `${itemHeight}px`)
}

export function applyAppearance(config) {
  if (!config) return
  applyTheme(config.theme)
  applyFontSize(config.fontSize)
}
