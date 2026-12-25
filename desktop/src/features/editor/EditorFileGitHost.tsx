import type * as CodeMirrorView from "@codemirror/view";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { GitCommitHorizontal, History } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EditorBlameMarker,
  EmptyState,
  IconButton,
  ListRow,
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { relativeTime } from "@misty/work/git/forge_words";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { checkoutOf } from "@misty/work/project/git_actions";
import type {
  ProjectAccessClient,
  ProjectGitBlameLine,
  ProjectGitCommitSummary,
} from "./project_access";

type CodeMirrorViewModule = typeof CodeMirrorView;

let cachedCmView: CodeMirrorViewModule | null = null;

function formatBlameDate(epochSecs: number): string {
  if (!epochSecs) return "";
  return relativeTime(new Date(epochSecs * 1000).toISOString());
}

function buildBlameGutterExtension(
  cmView: CodeMirrorViewModule,
  byLine: ReadonlyMap<number, ProjectGitBlameLine>,
  onOpenCommit?: (sha: string) => void,
): Extension {
  class BlameGutterMarker extends cmView.GutterMarker {
    private readonly line: ProjectGitBlameLine;

    constructor(line: ProjectGitBlameLine) {
      super();
      this.line = line;
    }

    toDOM() {
      const el = document.createElement("span");
      el.className = "cursor-pointer select-none px-1.5 text-caption opacity-70 hover:opacity-100";
      const who = this.line.author.split(" ")[0] ?? this.line.author;
      const when = formatBlameDate(this.line.authorTime);
      el.textContent = `${who.slice(0, 10)} ${when}`.trim();
      el.dataset.blameSha = this.line.sha;
      if (onOpenCommit) {
        el.addEventListener("click", (event) => {
          event.preventDefault();
          event.stopPropagation();
          onOpenCommit(this.line.sha);
        });
      }
      return el;
    }
  }

  return cmView.gutter({
    class: "cm-misty-blame-gutter",
    lineMarker(editorView, line) {
      const lineNo = editorView.state.doc.lineAt(line.from).number;
      const entry = byLine.get(lineNo);
      return entry ? new BlameGutterMarker(entry) : null;
    },
  });
}

/**
 * Adds Git blame gutter markers (clicking a line opens that commit's Pierre diff) and File
 * History (`git log --follow`) to an open workspace file. Dynamically loads `@codemirror/view`
 * only when blame is enabled so the startup bundle stays lean.
 */
export function useEditorFileGit({
  access,
  relative,
  readOnly,
  view,
  onOpenCommit,
}: {
  access?: ProjectAccessClient;
  relative: string;
  readOnly: boolean;
  view: EditorView | null;
  onOpenCommit?(sha: string): void;
}): {
  extensions: Extension[];
  headerExtra: ReactNode;
  topSlot: ReactNode;
  dialogs: ReactNode;
} {
  const [blameOn, setBlameOn] = useState(false);
  const [blameLines, setBlameLines] = useState<ProjectGitBlameLine[]>([]);
  const [cmView, setCmView] = useState<CodeMirrorViewModule | null>(() => cachedCmView);
  const [activeLine, setActiveLine] = useState(1);
  const [reloadKey, setReloadKey] = useState(0);
  useCheckoutUpdates(
    access ? checkoutOf(access) : "",
    useCallback(() => setReloadKey((value) => value + 1), []),
  );

  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyCommits, setHistoryCommits] = useState<ProjectGitCommitSummary[]>([]);

  useEffect(() => {
    setBlameLines([]);
  }, [relative]);

  useEffect(() => {
    if (!blameOn || !access || readOnly) return;
    let cancelled = false;
    if (!cmView) {
      void import("@codemirror/view").then((mod) => {
        cachedCmView = mod;
        if (!cancelled) setCmView(mod);
      });
    }
    void access
      .gitFileBlame(relative)
      .then((lines) => {
        if (!cancelled) setBlameLines(lines);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setBlameOn(false);
          notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [access, blameOn, cmView, readOnly, relative, reloadKey]);

  useEffect(() => {
    if (!view || !blameOn) return;
    const updateLine = () => {
      const head = view.state.selection.main.head;
      setActiveLine(view.state.doc.lineAt(head).number);
    };
    updateLine();
    const dom = view.dom;
    dom.addEventListener("keyup", updateLine);
    dom.addEventListener("mouseup", updateLine);
    return () => {
      dom.removeEventListener("keyup", updateLine);
      dom.removeEventListener("mouseup", updateLine);
    };
  }, [blameOn, view]);

  const openHistory = useCallback(async () => {
    if (!access) return;
    setHistoryOpen(true);
    setHistoryLoading(true);
    try {
      setHistoryCommits(await access.gitFileHistory(relative, 100));
    } catch (err) {
      setHistoryCommits([]);
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setHistoryLoading(false);
    }
  }, [access, relative]);

  const byLine = useMemo(() => {
    const map = new Map<number, ProjectGitBlameLine>();
    for (const item of blameLines) map.set(item.line, item);
    return map;
  }, [blameLines]);

  const extensions = useMemo<Extension[]>(() => {
    if (!blameOn || !cmView || byLine.size === 0) return [];
    return [buildBlameGutterExtension(cmView, byLine, onOpenCommit)];
  }, [blameOn, byLine, cmView, onOpenCommit]);

  const currentBlame = blameOn ? byLine.get(activeLine) : undefined;

  const topSlot = currentBlame ? (
    <Surface
      tone="card"
      edge="hairline"
      data-slot="editor-blame-strip"
      className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1"
    >
      <div className="flex min-w-0 items-center gap-2">
        <EditorBlameMarker
          author={currentBlame.author}
          date={formatBlameDate(currentBlame.authorTime)}
          shortSha={currentBlame.shortSha}
          summary={currentBlame.summary}
          onSelect={onOpenCommit ? () => onOpenCommit(currentBlame.sha) : undefined}
        />
        <Text size="caption" tone="muted" className="min-w-0 flex-1">
          {currentBlame.summary}
        </Text>
      </div>
      <Button size="sm" variant="quiet" onClick={() => setBlameOn(false)}>
        Hide blame
      </Button>
    </Surface>
  ) : null;

  const headerExtra =
    access && !readOnly ? (
      <div className="flex items-center gap-0.5">
        <IconButton
          label={blameOn ? "Hide Git blame" : "Show Git blame"}
          aria-pressed={blameOn}
          onClick={() => setBlameOn((v) => !v)}
        >
          <GitCommitHorizontal />
        </IconButton>
        <IconButton label="File Git history" onClick={() => void openHistory()}>
          <History />
        </IconButton>
      </div>
    ) : null;

  const dialogs = historyOpen ? (
    <Dialog open={historyOpen} onOpenChange={(next) => !next && setHistoryOpen(false)}>
      <DialogContent size="lg" className="max-w-xl">
        <DialogHeader>
          <DialogTitle>File history: {relative.split("/").pop()}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {historyLoading ? (
            <PaneLoading inline label="Read file history" />
          ) : historyCommits.length === 0 ? (
            <EmptyState icon={History} title="No Git history for this file yet" />
          ) : (
            <div className="misty-scrollbar flex max-h-96 flex-col gap-1 overflow-y-auto pr-1">
              {historyCommits.map((commit) => (
                <ListRow
                  key={commit.sha}
                  leading={GitCommitHorizontal}
                  label={commit.subject}
                  description={`${commit.shortSha} (${commit.author}, ${relativeTime(commit.dateIso)})`}
                  onOpen={() => {
                    setHistoryOpen(false);
                    onOpenCommit?.(commit.sha);
                  }}
                />
              ))}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={() => setHistoryOpen(false)}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  ) : null;

  return { extensions, headerExtra, topSlot, dialogs };
}
