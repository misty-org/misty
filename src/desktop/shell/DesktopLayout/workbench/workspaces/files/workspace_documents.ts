// Adapted from Orca 298e0587, editor/markdown/documents/useMarkdownDocuments,
// markdown-doc-links and markdown-source-tools/monaco/monaco-markdown-doc-completions.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import type { EditorSymbols } from "@/features/agents/project_repository";
import { isMarkdownFile } from "@/features/agents/project_repository";
import { notify } from "@misty/ui";
import {
  getMarkdownDocCompletionTarget,
  getMarkdownDocumentIndex,
  resolveMarkdownDocLink,
  stripMarkdownExtension,
  type MarkdownDocument,
} from "./markdown_doc_links";
import { getMarkdownDocCompletionMatches } from "./markdown_doc_completions";
import { createMarkdownFenceTracker, forEachMarkdownLine } from "./markdown_fence_scanner";
import { validRelative, type FileTarget } from "./workspace_files";

function catalog(files: readonly string[]) {
  const result: MarkdownDocument[] = [];
  for (const relativePath of new Set(files)) {
    if (
      !validRelative(relativePath) ||
      !isMarkdownFile(relativePath) ||
      /[[\]|\r\n]/.test(relativePath) ||
      relativePath !== relativePath.trim()
    )
      continue;
    const name = stripMarkdownExtension(relativePath.slice(relativePath.lastIndexOf("/") + 1));
    if (name.trim()) result.push({ name, relativePath });
  }
  return result;
}

function anchor(value: string) {
  return value
    .normalize("NFC")
    .toLowerCase()
    .trim()
    .replace(/[^\p{L}\p{M}\p{N}\s_-]/gu, "")
    .replace(/\s+/g, "-");
}

// Navigate to the current source line rather than a DOM id in a potentially
// stale preview. Handle ATX, Setext, duplicate headings and fenced examples.
export function documentHeading(text: string, heading: string) {
  const wanted = anchor(heading);
  if (!wanted) return;
  const tracker = createMarkdownFenceTracker();
  const used = new Set<string>();
  const suffixes = new Map<string, number>();
  let result: number | undefined;
  let number = 0;
  let prior = "";
  forEachMarkdownLine(text, (start, end) => {
    if (result) return;
    number++;
    if (tracker.consumeRange(text, start, end) || tracker.insideFence) {
      prior = "";
      return;
    }
    const line = text.slice(start, end);
    const atx = /^ {0,3}#{1,6}[ \t]+(.*)$/.exec(line);
    const setext = prior && /^ {0,3}(?:=+|-+)[ \t]*$/.test(line);
    const label = atx?.[1] ?? (setext ? prior : "");
    prior = !label && !/^(?: {4}|\t)/.test(line) ? line.trim() : "";
    if (!label) return;
    const title = anchor(label);
    let name = title;
    let numberForTitle = suffixes.get(title) ?? 1;
    while (used.has(name)) name = title + "-" + numberForTitle++;
    suffixes.set(title, numberForTitle);
    used.add(name);
    if (name === wanted) result = number - (setext ? 1 : 0);
  });
  return result;
}

type Source = Pick<EditorSymbols, "index" | "read" | "drafts">;
export function workspaceDocuments(source: Source, onOpen: (target: FileTarget) => void) {
  // Keep only the active owner's checkout-relative names. The listing is lazy
  // and can be reused across keystrokes. Never use this cache for navigation.
  let epoch = 0;
  let active = false;
  let pending: Promise<MarkdownDocument[]> | undefined;
  let timestamp = 0;
  let request = 0;
  function current(owner: number) {
    return active && owner === epoch;
  }
  return {
    mount() {
      active = true;
      epoch++;
      return () => {
        active = false;
        epoch++;
        pending = undefined;
      };
    },
    async suggest(partial: string) {
      if (!active) return [];
      const owner = epoch;
      try {
        if (!pending || Date.now() - timestamp > 10_000) {
          timestamp = Date.now();
          pending = source.index().then(catalog);
        }
        const docs = await pending;
        if (!current(owner)) return [];
        const index = getMarkdownDocumentIndex(docs);
        return getMarkdownDocCompletionMatches(docs, partial)
          .slice(0, 100)
          .flatMap(({ document }) => {
            const title = getMarkdownDocCompletionTarget(document, document.name);
            const short = resolveMarkdownDocLink(title, index);
            // Never insert a bare title that points at a different sibling.
            const target =
              short.status === "resolved" && short.document.relativePath === document.relativePath
                ? title
                : document.relativePath;
            const candidate = resolveMarkdownDocLink(target, index);
            if (
              candidate.status !== "resolved" ||
              candidate.document.relativePath !== document.relativePath
            )
              return [];
            return [{ label: document.name, detail: document.relativePath, target }];
          });
      } catch {
        if (current(owner)) pending = undefined;
        return [];
      }
    },
    async open(target: string) {
      if (!active) return;
      const owner = epoch;
      const sequence = ++request;
      const live = () => current(owner) && sequence === request;
      try {
        const docs = catalog(await source.index());
        if (!live()) return;
        const link = resolveMarkdownDocLink(target, getMarkdownDocumentIndex(docs));
        if (link.status !== "resolved") {
          notify({
            message:
              link.status === "ambiguous"
                ? "Several documents share this name. Use the full path from the workspace root."
                : "This document isn’t in the current workspace index.",
            tone: "error",
          });
          return;
        }
        const relative = link.document.relativePath;
        if (!link.heading) {
          onOpen({ relative });
          return;
        }
        const saved = await source.read(relative);
        if (!live()) return;
        const text = source.drafts().get(relative) ?? saved;
        const line = text === undefined ? undefined : documentHeading(text, link.heading);
        if (!line) {
          notify({ message: "Couldn’t find this heading in the linked document.", tone: "error" });
          return;
        }
        onOpen({ relative, line, column: 1 });
      } catch {
        if (live()) notify({ message: "Couldn’t read this workspace’s documents.", tone: "error" });
      }
    },
  };
}

export type WorkspaceDocuments = ReturnType<typeof workspaceDocuments>;
