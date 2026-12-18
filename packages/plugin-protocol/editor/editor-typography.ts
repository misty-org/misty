import type { GlobalSettings } from '../settings/global-settings-types'

const DEFAULT_FONT_FAMILY = 'JetBrains Mono'
const MONOSPACE_FALLBACK = 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace'

export function resolveEditorTypography(
  settings: GlobalSettings | null | undefined,
  zoom = 0,
  _target: 'editor' | 'diff' = 'editor'
): {
  fontFamily: string
  cssFontFamily: string
  fontSize: number
  fontWeight: string
  lineHeight: number
  fontLigatures: boolean
} {
  const rawFamily =
    (typeof settings?.editorFontFamily === 'string' && settings.editorFontFamily.trim()) ||
    (typeof settings?.terminalFontFamily === 'string' && settings.terminalFontFamily.trim()) ||
    DEFAULT_FONT_FAMILY
  const cssFontFamily = rawFamily.includes('monospace')
    ? rawFamily
    : `"${rawFamily.replace(/"/g, '')}", ${MONOSPACE_FALLBACK}`
  const baseSize =
    typeof settings?.editorFontSize === 'number' && settings.editorFontSize > 0
      ? settings.editorFontSize
      : typeof settings?.terminalFontSize === 'number' && settings.terminalFontSize > 0
        ? settings.terminalFontSize
        : 13
  const effectiveZoom =
    typeof zoom === 'number' && Number.isFinite(zoom)
      ? zoom
      : typeof settings?.editorZoomLevel === 'number'
        ? settings.editorZoomLevel
        : 0
  const fontSize = Math.max(
    8,
    Math.min(48, Math.round(baseSize * Math.pow(1.1, effectiveZoom) * 100) / 100)
  )
  const rawWeight = settings?.editorFontWeight ?? settings?.terminalFontWeight
  const fontWeight =
    typeof rawWeight === 'number'
      ? String(rawWeight)
      : typeof rawWeight === 'string' && rawWeight.trim()
        ? rawWeight.trim()
        : '400'
  const lineHeight =
    typeof settings?.editorLineHeight === 'number' && settings.editorLineHeight >= 0
      ? settings.editorLineHeight
      : 0
  const fontLigatures = Boolean(
    settings?.editorFontLigatures ?? settings?.terminalFontLigatures ?? false
  )
  return {
    fontFamily: rawFamily,
    cssFontFamily,
    fontSize,
    fontWeight,
    lineHeight,
    fontLigatures
  }
}

export function resolveFileEditorWordWrap(
  wordWrap: GlobalSettings['editorWordWrap'] | undefined
): 'on' | 'off' {
  if (wordWrap === 'on' || wordWrap === true) return 'on'
  return 'off'
}

export function resolveFileEditorMinimapEnabled(
  settings: GlobalSettings | null | undefined
): boolean {
  return Boolean(settings?.editorMinimap ?? false)
}
