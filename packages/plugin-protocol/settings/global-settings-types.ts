export type GlobalSettings = {
  terminalFontFamily?: string
  terminalFontSize?: number
  terminalFontWeight?: number | string
  terminalFontLigatures?: boolean
  editorFontFamily?: string
  editorFontSize?: number
  editorFontWeight?: number | string
  editorLineHeight?: number
  editorFontLigatures?: boolean
  editorWordWrap?: 'on' | 'off' | boolean
  editorMinimap?: boolean
  editorZoomLevel?: number
  [key: string]: unknown
}
