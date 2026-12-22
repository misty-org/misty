import { invoke } from "@tauri-apps/api/core";

export interface SlideSize {
  cx: number;
  cy: number;
}

export interface SlideLayoutInfo {
  ordinal: number;
  name: string;
}

export interface SlideOutlineMeta {
  part: number;
  titleNode: number | null;
  titleText: string;
  bodyNode: number | null;
  bodyText: string;
}

export interface SlideMeta {
  index: number;
  part: number;
  hidden: boolean;
  layout: number | null;
  notes: string;
  commentCount: number;
  outline: SlideOutlineMeta | null;
}

export interface SlideSectionInfo {
  index: number;
  name: string;
  startSlide: number;
}

export interface SlideShapeBox {
  node: number;
  name: string;
  x: number;
  y: number;
  cx: number;
  cy: number;
  rotation: number;
  flags: number;
  flipH: boolean;
  flipV: boolean;
  noMove: boolean;
  noResize: boolean;
  noRotate: boolean;
  keepAspect: boolean;
  isGroup: boolean;
  isPlaceholder: boolean;
  isTable: boolean;
  isChart: boolean;
  isPicture: boolean;
}

export interface SelectionListItem {
  node: number;
  name: string;
  hidden?: boolean;
  kind?: string;
}

export interface SlideCommentReply {
  id: string;
  text: string;
  author?: { name?: string; initials?: string };
  created?: string;
}

export interface SlideCommentThread {
  id: string;
  text: string;
  node?: number | null;
  status?: string;
  author?: { name?: string; initials?: string };
  created?: string;
  replies?: SlideCommentReply[];
}

export interface SlideTransitionInfo {
  kind: number;
  option: number | null;
  durationMs: number;
  onClick: boolean;
  afterMs: number | null;
  direction?: string;
}

export interface SlideAnimationInfo {
  index: number;
  node: number | null;
  shapeName: string;
  kind: number | null;
  class?: "entrance" | "emphasis" | "exit" | "other";
  option: number | null;
  start: number;
  durationMs: number;
  delayMs: number;
}

export interface SlideThemeInfo {
  index: number;
  name: string;
  major: string;
  minor: string;
  variants: string[][];
}

export interface WordArtStyleInfo {
  index: number;
  name: string;
  fill: string;
  outline: string;
  warp: string;
}

export interface SlidesDocumentInfo {
  properties?: Record<string, string>;
  custom?: Array<{ name: string; kind: string; value: string }>;
  words?: number;
  slides?: number;
  format?: string;
}

export interface SlidesSnapshot {
  revision: number;
  slideCount: number;
  activeSlide: number;
  activePart: number;
  slideSize: SlideSize;
  canUndo: boolean;
  canRedo: boolean;
  hasShapeClipboard: boolean;
  hasSlideClipboard: boolean;
  layouts: SlideLayoutInfo[];
  slides: SlideMeta[];
  sections: SlideSectionInfo[];
  shapes: SlideShapeBox[];
  selectionList: SelectionListItem[];
  comments: SlideCommentThread[];
  transition: SlideTransitionInfo | null;
  animations: SlideAnimationInfo[];
  palette: string[];
  themes: SlideThemeInfo[];
  wordartStyles: WordArtStyleInfo[];
  documentInfo: SlidesDocumentInfo;
  customProperties: Array<{ name: string; kind: string; value: string }>;
  fontFamilies: string[];
  presetNames: string[];
}

export interface SlidesOpenResult {
  sessionId: string;
  snapshot: SlidesSnapshot;
}

export interface SlidesActionResult {
  snapshot: SlidesSnapshot;
  result: Record<string, unknown>;
  mutated: boolean;
}

export interface SlidesUndoResult {
  snapshot: SlidesSnapshot;
  changed: boolean;
}

export const TRANSITION_LIST: Array<{ code: number; label: string }> = [
  { code: 0, label: "None" },
  { code: 2, label: "Fade" },
  { code: 3, label: "Push" },
  { code: 4, label: "Wipe" },
  { code: 5, label: "Split" },
  { code: 9, label: "Reveal" },
  { code: 1, label: "Cut" },
  { code: 7, label: "Uncover" },
  { code: 6, label: "Cover" },
  { code: 8, label: "Zoom" },
];

export const ANIMATION_LIST: Array<{
  code: number;
  label: string;
  group: "entrance" | "emphasis";
}> = [
  { code: 0, label: "Appear", group: "entrance" },
  { code: 1, label: "Fade", group: "entrance" },
  { code: 2, label: "Fly In", group: "entrance" },
  { code: 3, label: "Float In", group: "entrance" },
  { code: 4, label: "Split", group: "entrance" },
  { code: 5, label: "Wipe", group: "entrance" },
  { code: 6, label: "Zoom", group: "entrance" },
  { code: 7, label: "Pulse", group: "emphasis" },
  { code: 8, label: "Grow/Shrink", group: "emphasis" },
  { code: 9, label: "Spin", group: "emphasis" },
];

export const PRESET_SHAPES: Array<{
  category: string;
  items: Array<{ preset: string; label: string }>;
}> = [
  {
    category: "Basic Shapes",
    items: [
      { preset: "rect", label: "Rectangle" },
      { preset: "roundRect", label: "Rounded Rectangle" },
      { preset: "ellipse", label: "Oval" },
      { preset: "triangle", label: "Triangle" },
      { preset: "rtTriangle", label: "Right Triangle" },
      { preset: "diamond", label: "Diamond" },
      { preset: "parallelogram", label: "Parallelogram" },
      { preset: "trapezoid", label: "Trapezoid" },
      { preset: "pentagon", label: "Pentagon" },
      { preset: "hexagon", label: "Hexagon" },
      { preset: "octagon", label: "Octagon" },
      { preset: "plus", label: "Cross" },
      { preset: "heart", label: "Heart" },
      { preset: "cloud", label: "Cloud" },
    ],
  },
  {
    category: "Block Arrows",
    items: [
      { preset: "rightArrow", label: "Right Arrow" },
      { preset: "leftArrow", label: "Left Arrow" },
      { preset: "upArrow", label: "Up Arrow" },
      { preset: "downArrow", label: "Down Arrow" },
      { preset: "leftRightArrow", label: "Left-Right Arrow" },
      { preset: "chevron", label: "Chevron" },
      { preset: "homePlate", label: "Pentagon Arrow" },
    ],
  },
  {
    category: "Callouts & Stars",
    items: [
      { preset: "wedgeRoundRectCallout", label: "Rounded Callout" },
      { preset: "wedgeEllipseCallout", label: "Oval Callout" },
      { preset: "cloudCallout", label: "Cloud Callout" },
      { preset: "star4", label: "4-Point Star" },
      { preset: "star5", label: "5-Point Star" },
      { preset: "star8", label: "8-Point Star" },
      { preset: "ribbon", label: "Ribbon" },
    ],
  },
  {
    category: "Flowchart",
    items: [
      { preset: "flowChartProcess", label: "Process" },
      { preset: "flowChartDecision", label: "Decision" },
      { preset: "flowChartTerminator", label: "Terminator" },
      { preset: "flowChartDocument", label: "Document" },
      { preset: "flowChartInputOutput", label: "Data" },
      { preset: "flowChartConnector", label: "Connector" },
    ],
  },
];

export const isOfficeSlidesArtifact = (name: string) => /\.(pptx|ppsx|potx)$/i.test(name);

export async function slidesOpen(
  bytes: Uint8Array | null,
  author?: string,
  theme?: number,
): Promise<SlidesOpenResult> {
  return invoke<SlidesOpenResult>("slides_open", {
    bytes: bytes ? Array.from(bytes) : null,
    author: author ?? null,
    theme: theme ?? null,
  });
}

export async function slidesClose(sessionId: string): Promise<void> {
  await invoke("slides_close", { sessionId });
}

export async function slidesSnapshot(sessionId: string, slide?: number): Promise<SlidesSnapshot> {
  return invoke<SlidesSnapshot>("slides_snapshot", {
    sessionId,
    slide: slide ?? null,
  });
}

export async function slidesAction(
  sessionId: string,
  action: Record<string, unknown>,
): Promise<SlidesActionResult> {
  return invoke<SlidesActionResult>("slides_action", { sessionId, action });
}

export async function slidesUndo(sessionId: string): Promise<SlidesUndoResult> {
  return invoke<SlidesUndoResult>("slides_undo", { sessionId });
}

export async function slidesRedo(sessionId: string): Promise<SlidesUndoResult> {
  return invoke<SlidesUndoResult>("slides_redo", { sessionId });
}

export async function slidesExport(
  sessionId: string,
  format: "pptx" | "ppsx" | "potx" | "pdf" | "png",
  slide?: number,
  width?: number,
): Promise<Uint8Array> {
  const raw = await invoke<number[]>("slides_export", {
    sessionId,
    format,
    slide: slide ?? null,
    width: width ?? null,
  });
  return new Uint8Array(raw);
}

export async function createBlankPptxBytes(theme?: number): Promise<Uint8Array> {
  const opened = await slidesOpen(null, undefined, theme);
  try {
    return await slidesExport(opened.sessionId, "pptx");
  } finally {
    void slidesClose(opened.sessionId);
  }
}
