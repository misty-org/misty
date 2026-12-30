import type { Person } from "@/model/chat_types";
import type { LibraryFile } from "@/model/library_types";
import { shownWith } from "./kinds";

export type CommentStatus = "open" | "resolved";
export type CommentFilter = "open" | "resolved" | "all";

export interface ArtifactCommentAnchor {
  kind?: string;
  quote?: string;
  sheet?: string;
  cellRef?: string;
  row?: number;
  col?: number;
  slideIndex?: number;
  x?: number;
  y?: number;
  selector?: string;
  label?: string;
}

export interface ArtifactCommentReply {
  id: string;
  thread_id: string;
  author_user_id?: string;
  author_name?: string;
  body: string;
  mentions: string[];
  created_at: string;
  can_delete: boolean;
}

export interface ArtifactCommentThread {
  id: string;
  space_id: string;
  artifact_id: string;
  artifact_type: string;
  anchor: ArtifactCommentAnchor;
  author_user_id?: string;
  author_name?: string;
  body: string;
  mentions: string[];
  status: CommentStatus;
  created_at: string;
  updated_at: string;
  can_delete: boolean;
  replies: ArtifactCommentReply[];
}

export function commentTypeForFile(file: LibraryFile): string {
  const shown = shownWith(file.name);
  if (shown === "page") return "page";
  if (shown === "docs") return "doc";
  if (shown === "sheets") return "sheet";
  if (shown === "slides") return "slide";
  if (shown === "whiteboard") return "whiteboard";
  if (/\.html?$/i.test(file.name) || file.mime === "text/html") return "html";
  return "file";
}

export function anchorSummary(anchor: ArtifactCommentAnchor | undefined): string {
  if (!anchor || !anchor.kind || anchor.kind === "general") return "";
  if (anchor.kind === "text") return anchor.quote?.trim() ? `“${anchor.quote.trim()}”` : "Selection";
  if (anchor.kind === "cell") {
    const prefix = anchor.sheet ? `${anchor.sheet}!` : "";
    if (anchor.cellRef) return `${prefix}${anchor.cellRef}`;
    if (anchor.row !== undefined && anchor.col !== undefined) return `${prefix}R${anchor.row + 1}C${anchor.col + 1}`;
    return anchor.sheet ?? "Cell";
  }
  if (anchor.kind === "slide" && anchor.slideIndex !== undefined) return `Slide ${anchor.slideIndex}`;
  if (anchor.kind === "canvas" && anchor.x !== undefined && anchor.y !== undefined) {
    return anchor.label
      ? `${anchor.label} (${Math.round(anchor.x)}%, ${Math.round(anchor.y)}%)`
      : `Pin (${Math.round(anchor.x)}%, ${Math.round(anchor.y)}%)`;
  }
  if (anchor.kind === "html") {
    if (anchor.selector) return anchor.selector;
    if (anchor.quote) return `“${anchor.quote}”`;
    return "HTML preview";
  }
  return "";
}

export function activeMentionQuery(text: string): { start: number; query: string } | null {
  const match = /(^|[\s(])@([A-Za-z0-9_.-]{0,30})$/.exec(text);
  if (!match) return null;
  const query = match[2] ?? "";
  return { start: text.length - query.length - 1, query };
}

export function mentionUserIds(body: string, people: readonly Person[]): string[] {
  const ids = new Set<string>();
  for (const match of body.matchAll(/@([A-Za-z0-9_.-]{2,30})/g)) {
    const token = (match[1] ?? "").toLowerCase();
    const person = people.find((item) => !item.ownerId && item.name.toLowerCase() === token);
    if (person) ids.add(person.id);
  }
  return [...ids];
}
