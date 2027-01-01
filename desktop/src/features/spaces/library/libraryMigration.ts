import JSZip from "jszip";

export type LibraryImportKind = "note" | "sheet" | "doc" | "slides" | "attachment";

export interface PreparedLibraryNode {
  relativePath: string;
  folderParts: string[];
  title: string;
  kind: LibraryImportKind;
  extension: string;
  markdown?: string;
  csvText?: string;
  blob?: Blob;
  mime: string;
}

const NOTION_UUID_SUFFIX = /\s+[0-9a-f]{32}(?=\.[^.]+$|$)/i;

/** Strips Notion's 32-hex UUID suffix from exported folder or file names. */
export function stripNotionUuid(name: string): string {
  return name.replace(NOTION_UUID_SUFFIX, "").trim() || name;
}

/**
 * Rewrites Obsidian `[[wikilinks]]`, `[[path|alias]]`, `![[embeds]]`, and relative `.md` links
 * into clean Markdown links referencing normalized Note titles.
 */
export function rewriteObsidianLinks(
  markdown: string,
  knownTitles: ReadonlyMap<string, string>,
): string {
  // Rewrite ![[attachment.png]] image/file embeds
  let out = markdown.replace(
    /!\[\[([^\]|#]+)(?:#[^\]|]*)?(?:\|([^\]]+))?\]\]/g,
    (_, target: string, alias?: string) => {
      const clean = target.trim();
      const label = (alias ?? clean.split("/").pop() ?? clean).trim();
      const isImage = /\.(png|jpe?g|gif|webp|svg)$/i.test(clean);
      return isImage ? `![${label}](${encodeURI(clean)})` : `[${label}](${encodeURI(clean)})`;
    },
  );

  // Rewrite [[Page Name|Alias]] or [[folder/Page#Heading]]
  out = out.replace(
    /\[\[([^\]|#]+)(?:#([^\]|]*))?(?:\|([^\]]+))?\]\]/g,
    (_, rawTarget: string, heading?: string, alias?: string) => {
      const targetKey = rawTarget.trim().replace(/\.md$/i, "").toLowerCase();
      const baseKey = (targetKey.split("/").pop() ?? targetKey).trim();
      const resolvedTitle =
        knownTitles.get(targetKey) ?? knownTitles.get(baseKey) ?? rawTarget.trim();
      const label =
        alias?.trim() || (heading ? `${resolvedTitle} (${heading.trim()})` : resolvedTitle);
      return `**${label}**`;
    },
  );

  // Clean relative .md links and Notion UUID suffixes inside Markdown links
  out = out.replace(
    /\[([^\]]+)\]\(([^)]+\.md(?:#[^)]*)?)\)/gi,
    (_, label: string, href: string) => {
      if (/^https?:\/\//i.test(href)) return `[${label}](${href})`;
      const decoded = decodeURIComponent(href.split("#")[0] ?? href);
      const cleaned = stripNotionUuid(decoded.replace(/\.md$/i, "").split("/").pop() ?? label);
      return `**${label || cleaned}**`;
    },
  );

  return out;
}

export function classifyLibraryFile(filename: string): {
  kind: LibraryImportKind;
  extension: string;
  mime: string;
} {
  const ext = (filename.split(".").pop() ?? "").toLowerCase();
  if (ext === "md" || ext === "markdown" || ext === "txt" || ext === "html" || ext === "htm") {
    return { kind: "note", extension: ext, mime: "text/markdown" };
  }
  if (ext === "csv" || ext === "tsv") {
    return { kind: "sheet", extension: ext, mime: "text/csv" };
  }
  if (ext === "docx") {
    return {
      kind: "doc",
      extension: ext,
      mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    };
  }
  if (ext === "xlsx") {
    return {
      kind: "sheet",
      extension: ext,
      mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    };
  }
  if (ext === "pptx") {
    return {
      kind: "slides",
      extension: ext,
      mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    };
  }
  if (ext === "png") return { kind: "attachment", extension: ext, mime: "image/png" };
  if (ext === "jpg" || ext === "jpeg")
    return { kind: "attachment", extension: ext, mime: "image/jpeg" };
  if (ext === "webp") return { kind: "attachment", extension: ext, mime: "image/webp" };
  if (ext === "pdf") return { kind: "attachment", extension: ext, mime: "application/pdf" };
  return { kind: "attachment", extension: ext, mime: "application/octet-stream" };
}

/** Parses a Notion `.zip` export into a hierarchy of cleaned notes, CSV tables, and attachments. */
export async function parseNotionZipExport(
  zipData: ArrayBuffer | Uint8Array | Blob,
): Promise<PreparedLibraryNode[]> {
  const zip = await JSZip.loadAsync(zipData);
  const rawEntries: { rel: string; entry: JSZip.JSZipObject }[] = [];
  zip.forEach((relativePath, entry) => {
    if (entry.dir) return;
    if (
      relativePath.startsWith("__MACOSX/") ||
      relativePath.split("/").some((p) => p.startsWith("."))
    ) {
      return;
    }
    rawEntries.push({ rel: relativePath, entry });
  });

  const knownTitles = new Map<string, string>();
  for (const { rel } of rawEntries) {
    const parts = rel.split("/").map(stripNotionUuid);
    const file = parts.at(-1) ?? "";
    const stem = file.replace(/\.[^.]+$/, "");
    knownTitles.set(stem.toLowerCase(), stem);
  }

  const nodes: PreparedLibraryNode[] = [];
  for (const { rel, entry } of rawEntries) {
    const parts = rel.split("/").filter(Boolean).map(stripNotionUuid);
    const fileName = parts.pop() ?? "Untitled";
    const info = classifyLibraryFile(fileName);
    const title = fileName.replace(/\.[^.]+$/, "").trim() || "Untitled";

    if (info.kind === "note") {
      const text = await entry.async("string");
      nodes.push({
        relativePath: [...parts, fileName].join("/"),
        folderParts: parts,
        title,
        kind: "note",
        extension: info.extension,
        markdown: rewriteObsidianLinks(text, knownTitles),
        mime: info.mime,
      });
    } else if (info.kind === "sheet" && (info.extension === "csv" || info.extension === "tsv")) {
      const text = await entry.async("string");
      nodes.push({
        relativePath: [...parts, fileName].join("/"),
        folderParts: parts,
        title,
        kind: "sheet",
        extension: info.extension,
        csvText: text,
        mime: info.mime,
      });
    } else {
      const bytes = await entry.async("uint8array");
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes);
      nodes.push({
        relativePath: [...parts, fileName].join("/"),
        folderParts: parts,
        title,
        kind: info.kind,
        extension: info.extension,
        blob: new Blob([copy], { type: info.mime }),
        mime: info.mime,
      });
    }
  }
  return nodes;
}

/** Prepares an Obsidian vault or local Markdown/Office FileList with hierarchy & wikilink rewriting. */
export async function prepareLocalLibraryFiles(
  files: readonly { file: File; relativePath: string }[],
  isObsidian: boolean,
): Promise<PreparedLibraryNode[]> {
  const filtered = files.filter(({ relativePath }) => {
    const parts = relativePath.split("/").filter(Boolean);
    return !parts.some((p) => p.startsWith(".")); // Skip .obsidian/, .git/, .DS_Store
  });

  const knownTitles = new Map<string, string>();
  for (const { relativePath } of filtered) {
    const clean = relativePath.replace(/\.md$/i, "");
    const title = clean.split("/").pop() ?? clean;
    knownTitles.set(clean.toLowerCase(), title);
    knownTitles.set(title.toLowerCase(), title);
  }

  const out: PreparedLibraryNode[] = [];
  for (const { file, relativePath } of filtered) {
    const parts = relativePath.split("/").filter(Boolean);
    // Drop top-level picked vault root folder name if every file shares it
    const fileName = parts.pop() ?? file.name;
    const info = classifyLibraryFile(fileName);
    const title = fileName.replace(/\.[^.]+$/, "").trim() || "Untitled";

    if (info.kind === "note") {
      const raw = await file.text();
      out.push({
        relativePath,
        folderParts: parts,
        title,
        kind: "note",
        extension: info.extension,
        markdown: isObsidian ? rewriteObsidianLinks(raw, knownTitles) : raw,
        mime: info.mime,
      });
    } else if (info.kind === "sheet" && (info.extension === "csv" || info.extension === "tsv")) {
      out.push({
        relativePath,
        folderParts: parts,
        title,
        kind: "sheet",
        extension: info.extension,
        csvText: await file.text(),
        mime: info.mime,
      });
    } else {
      out.push({
        relativePath,
        folderParts: parts,
        title,
        kind: info.kind,
        extension: info.extension,
        blob: file,
        mime: info.mime,
      });
    }
  }
  return out;
}
