import { File, FileText, PenTool, Presentation, Sheet, type LucideIcon } from "lucide-react";
import { whiteboardText } from "@misty/core/files/whiteboardFile";

/** What Misty edits. A Note is `page` here: saved addresses, file endings, the server and Misty UI
 *  all know it by that word, so this is the one place it gets its name. */
export type RoomKind = "page" | "docs" | "slides" | "sheets" | "whiteboard";

export interface RoomKindInfo {
  kind: RoomKind;
  name: string;
  noun: string;
  extension: string;
  mime: string;
  icon: LucideIcon;
  starter: string;
  opens(name: string): boolean;
}

export const roomKinds: Record<RoomKind, RoomKindInfo> = {
  page: {
    kind: "page",
    name: "Note",
    noun: "note",
    extension: "page",
    mime: "application/json",
    icon: File,
    starter: `${JSON.stringify({ format: "misty-page", version: 1, state: "" }, null, 2)}\n`,
    // A notebook is a note that holds others.
    opens: (name) => /\.(page|notebook)$/i.test(name),
  },
  docs: {
    kind: "docs",
    name: "Docs",
    noun: "document",
    extension: "docx",
    mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    icon: FileText,
    starter: "",
    opens: (name) => /\.(docx|odt|rtf)$/i.test(name),
  },
  slides: {
    kind: "slides",
    name: "Slides",
    noun: "presentation",
    extension: "pptx",
    mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    icon: Presentation,
    starter: "",
    opens: (name) => /\.(pptx|ppsx|potx)$/i.test(name),
  },
  sheets: {
    kind: "sheets",
    name: "Sheets",
    noun: "sheet",
    extension: "xlsx",
    mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    icon: Sheet,
    starter: "",
    opens: (name) => /\.(xlsx|xlsm|ods|csv|tsv)$/i.test(name),
  },
  whiteboard: {
    kind: "whiteboard",
    name: "Whiteboard",
    noun: "whiteboard",
    extension: "excalidraw",
    mime: "application/vnd.excalidraw+json",
    icon: PenTool,
    starter: whiteboardText(),
    opens: (name) => /\.(excalidraw|board|whiteboard)$/i.test(name),
  },
};

export function roomOf(artifact: { name: string }): RoomKind | null {
  for (const info of Object.values(roomKinds)) if (info.opens(artifact.name)) return info.kind;
  return null;
}

/** The address of anything in the Library: what Misty edits opens in its editor, the rest is shown. */
export const libraryItemPath = (artifact: { space_id: string; id: string; name: string }) =>
  `/spaces/${encodeURIComponent(artifact.space_id)}/${roomOf(artifact) ?? "file"}/${encodeURIComponent(artifact.id)}`;

export const roomPath = (spaceId: string, kind: RoomKind, artifactId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/${kind}/${encodeURIComponent(artifactId)}`;
