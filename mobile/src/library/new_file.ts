import type { NewKind } from "../../../packages/boards/src/bridge";
import { whiteboardText } from "@misty/work/files/whiteboard_file";
import { useLibrary } from "@/model/library_store";
import type { LibraryPlace } from "@/model/library_types";
import { OfficeFile, type OfficeKind } from "../../modules/office";
import { keptFile } from "./contents";
import { freeName } from "./upload";

/** An empty page as its file holds it. */
const pageText = `${JSON.stringify({ format: "misty-page", version: 1, state: "" })}\n`;

const texts = {
  notebook: ["Untitled notebook", ".notebook", () => pageText],
  page: ["Untitled page", ".page", () => pageText],
  whiteboard: ["Untitled whiteboard", ".excalidraw", whiteboardText],
} as const;
const office = {
  docs: ["Untitled doc", "docx"],
  sheets: ["Untitled sheet", "xlsx"],
  slides: ["Untitled slides", "pptx"],
} as const satisfies Record<OfficeKind, readonly [string, string]>;

/** Makes something new in a Space's Library and returns its ID. */
export async function makeFile(spaceId: string, kind: NewKind | "notebook", place?: LibraryPlace): Promise<string> {
  const { add } = useLibrary.getState();
  if (kind === "docs" || kind === "sheets" || kind === "slides") {
    const [title, format] = office[kind];
    const name = freeName(spaceId, title, `.${format}`);
    const made = await OfficeFile.open(kind);
    const to = keptFile(name);
    const { size } = await made.save(format, to.uri).finally(() => made.close());
    return add(spaceId, name, to.uri, size, place);
  }
  const [title, extension, text] = texts[kind];
  const name = freeName(spaceId, title, extension);
  const to = keptFile(name);
  to.writeSync(text());
  return add(spaceId, name, to.uri, to.size, kind === "notebook" ? { shared: false, ...place, notebook: true } : place);
}
