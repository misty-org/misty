import { useEffect, useState } from "react";
import { create } from "zustand";
import { CaseSensitive, FileSearch, Regex, WholeWord } from "lucide-react";
import * as Y from "yjs";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  PaneLoading,
  Pressable,
  RowGroupSection,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import { pageFromState } from "@misty-ui/desktop/page";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { artifactKind } from "@/features/spaces/artifacts/artifactKinds";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/useSpaceArtifacts";
import { readPageFile } from "@/features/spaces/page/pageCodec";
import { libraryItemPath, roomOf } from "@/features/spaces/rooms/roomKinds";
import { titleOf } from "./libraryShelf";

interface DocMatchLine {
  lineNumber: number;
  text: string;
}

interface DocSearchResult {
  artifact: Artifact;
  matches: DocMatchLine[];
}

const useDocSearchStore = create<{
  open: boolean;
  spaceId: string;
  openDialog(spaceId: string): void;
  close(): void;
}>((set) => ({
  open: false,
  spaceId: "",
  openDialog: (spaceId) => set({ open: true, spaceId }),
  close: () => set({ open: false }),
}));

export function openDocumentSearchDialog(spaceId: string) {
  if (!spaceId) return;
  useDocSearchStore.getState().openDialog(spaceId);
}

const contentCache = new Map<string, string>();

function extractYjsText(doc: Y.Doc): string {
  const lines: string[] = [];
  const title = String(doc.getMap<unknown>("meta").get("title") ?? "").trim();
  if (title) lines.push(title);
  const frag = doc.getXmlFragment("page");
  const walk = (node: Y.XmlFragment | Y.XmlElement | Y.XmlText) => {
    if (node instanceof Y.XmlText) {
      const s = node.toString().trim();
      if (s) lines.push(s);
      return;
    }
    for (const child of node.toArray()) {
      if (child instanceof Y.XmlText) {
        const s = child.toString().trim();
        if (s) lines.push(s);
      } else if (child instanceof Y.XmlElement) {
        walk(child);
      }
    }
  };
  walk(frag);
  return lines.join("\n");
}

function isSearchableContent(artifact: Artifact): boolean {
  if (artifact.trashed_at || artifact.size > 2 * 1024 * 1024) return false;
  if (roomOf(artifact) === "page") return true;
  const kind = artifactKind(artifact);
  return kind === "text" || kind === "data";
}

async function readArtifactSearchText(artifact: Artifact): Promise<string> {
  const key = `${artifact.space_id}:${artifact.id}:${artifact.current_version}`;
  const cached = contentCache.get(key);
  if (cached !== undefined) return cached;
  const blob = await artifactsAPI.content(artifact.space_id, artifact.id, artifact.current_version);
  const raw = await blob.text();
  let text = raw;
  if (roomOf(artifact) === "page") {
    try {
      const state = readPageFile(raw);
      const doc = pageFromState(state);
      try {
        text = extractYjsText(doc);
      } finally {
        doc.destroy();
      }
    } catch {
      text = raw;
    }
  }
  if (contentCache.size > 200) {
    const firstKey = contentCache.keys().next().value;
    if (firstKey) contentCache.delete(firstKey);
  }
  contentCache.set(key, text);
  return text;
}

function buildMatcher(
  query: string,
  options: { caseSensitive: boolean; wholeWord: boolean; regex: boolean },
): { regex?: RegExp; error?: string } {
  if (!query) return {};
  try {
    const body = options.regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const wrapped = options.wholeWord ? `\\b(?:${body})\\b` : body;
    return { regex: new RegExp(wrapped, options.caseSensitive ? "g" : "gi") };
  } catch (cause) {
    return {
      error: cause instanceof Error ? cause.message : "Invalid regular expression.",
    };
  }
}

export function DocumentSearchDialog() {
  const open = useDocSearchStore((state) => state.open);
  const spaceId = useDocSearchStore((state) => state.spaceId);
  const close = useDocSearchStore((state) => state.close);
  const { artifacts } = useSpaceArtifacts(open ? spaceId : "");

  const [query, setQuery] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [regex, setRegex] = useState(false);
  const [results, setResults] = useState<DocSearchResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open || !spaceId) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setResults([]);
      setError("");
      setSearching(false);
      return;
    }
    const built = buildMatcher(trimmed, { caseSensitive, wholeWord, regex });
    if (built.error || !built.regex) {
      setError(built.error ?? "");
      setResults([]);
      setSearching(false);
      return;
    }
    const pattern = built.regex;
    let live = true;
    const timer = window.setTimeout(() => {
      setSearching(true);
      setError("");
      const candidates = artifacts.filter(isSearchableContent).slice(0, 120);
      void (async () => {
        const found: DocSearchResult[] = [];
        for (const artifact of candidates) {
          if (!live) return;
          try {
            const text = await readArtifactSearchText(artifact);
            const lines = text.split(/\r?\n/);
            const matches: DocMatchLine[] = [];
            for (let i = 0; i < lines.length; i++) {
              pattern.lastIndex = 0;
              if (pattern.test(lines[i]!)) {
                matches.push({ lineNumber: i + 1, text: lines[i]!.trim().slice(0, 180) });
                if (matches.length >= 6) break;
              }
            }
            if (matches.length > 0) found.push({ artifact, matches });
          } catch {
            // skip unreadable artifact
          }
        }
        if (live) {
          setResults(found);
          setSearching(false);
        }
      })();
    }, 220);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [artifacts, caseSensitive, open, query, regex, spaceId, wholeWord]);

  const openResult = (artifact: Artifact) => {
    requestOpenRoute(libraryItemPath(artifact));
    close();
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <FileSearch className="size-(--ui-icon)" />
            Search inside documents
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex items-center gap-1.5">
            <SearchField
              wide
              autoFocus
              aria-label="Search text inside Space documents"
              placeholder="Search inside pages, specs, markdown, and HTML…"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              containerClassName="flex-1"
            />
            <IconButton
              label="Match case"
              aria-pressed={caseSensitive}
              onClick={() => setCaseSensitive((v) => !v)}
            >
              <CaseSensitive />
            </IconButton>
            <IconButton
              label="Match whole word"
              aria-pressed={wholeWord}
              onClick={() => setWholeWord((v) => !v)}
            >
              <WholeWord />
            </IconButton>
            <IconButton
              label="Use regular expression"
              aria-pressed={regex}
              onClick={() => setRegex((v) => !v)}
            >
              <Regex />
            </IconButton>
          </div>
          {error ? (
            <Text size="meta" tone="danger" wrap>
              {error}
            </Text>
          ) : null}
          <div className="misty-scrollbar max-h-[56vh] overflow-y-auto">
            {searching ? (
              <PaneLoading inline label="Searching document contents" />
            ) : !query.trim() ? (
              <EmptyState
                inline
                title="Full-text search across Space documents"
                line="Supports match case, whole word, and regular expressions across Library pages and text artifacts."
              />
            ) : results.length === 0 ? (
              <EmptyState
                inline
                title="No matches inside documents"
                line="Try relaxing your filters or query."
              />
            ) : (
              <div className="flex flex-col gap-2">
                {results.map((entry) => (
                  <RowGroupSection key={entry.artifact.id}>
                    <Pressable
                      wash="row"
                      className="flex w-full items-center justify-between gap-2 rounded px-1.5 py-1"
                      onClick={() => openResult(entry.artifact)}
                    >
                      <Text size="meta" weight="semibold">
                        {titleOf(entry.artifact)}
                      </Text>
                      <Text size="caption" tone="muted" className="shrink-0">
                        {entry.matches.length} match{entry.matches.length === 1 ? "" : "es"}
                      </Text>
                    </Pressable>
                    {entry.matches.map((m) => (
                      <Pressable
                        key={m.lineNumber}
                        wash="row"
                        className="flex w-full items-baseline gap-2 rounded px-1.5 py-0.5"
                        onClick={() => openResult(entry.artifact)}
                      >
                        <Text
                          size="caption"
                          tone="muted"
                          className="w-8 shrink-0 text-right opacity-60"
                        >
                          {m.lineNumber}
                        </Text>
                        <Text size="caption" tone="muted" className="flex-1">
                          {m.text}
                        </Text>
                      </Pressable>
                    ))}
                  </RowGroupSection>
                ))}
              </div>
            )}
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
