// The node views the host app draws. Every block node with a view of its own asks this registry
// when an editor is made; a node with no view registered falls back to its `renderHTML` (or, for
// `mention` and `canvasLink`, a plain DOM view). Register views before creating the editor:
//
//   setNodeViews({ callout: ReactNodeViewRenderer(CalloutView), board: ReactNodeViewRenderer(BoardView, atomViewOptions) })
import type { NodeViewRenderer } from "@tiptap/core";

export type ViewName =
  | "callout"
  | "toggle"
  | "codeBlock"
  | "bookmark"
  | "embed"
  | "fileAttachment"
  | "image"
  | "database"
  | "board"
  | "spreadsheet"
  | "chart"
  | "dateMention"
  | "mention"
  | "canvasLink";

export type NodeViews = Partial<Record<ViewName, NodeViewRenderer>>;

const views: NodeViews = {};

/** Registers views (merged with those already set). Editors made afterwards use them. */
export function setNodeViews(v: NodeViews): void {
  Object.assign(views, v);
}

/** Forgets every registered view. */
export function clearNodeViews(): void {
  for (const k of Object.keys(views) as ViewName[]) delete views[k];
}

/** The view registered for `name`, or null. */
export function nodeViewOf(name: ViewName): NodeViewRenderer | null {
  return views[name] ?? null;
}

/** Interactive atom views (bookmark, embed, file, image, database, board, spreadsheet, chart) own
 *  their events: ProseMirror must not eat them, except drags and drops (the block moves). Pass as
 *  the options of `ReactNodeViewRenderer`. */
export const atomViewOptions = {
  stopEvent: ({ event }: { event: Event }) => !(event.type.startsWith("drag") || event.type === "drop"),
  ignoreMutation: () => true,
};

/** The date chip's view is inline: a span that owns its events except drags. */
export const dateViewOptions = {
  as: "span",
  stopEvent: ({ event }: { event: Event }) => !event.type.startsWith("drag"),
};
