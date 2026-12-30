import {
  GitGraph,
  FolderOpen,
  ListTree,
  List,
  MoreHorizontal,
  Pencil,
  SquareArrowOutUpRight,
} from "lucide-react";
import { useDeferredValue, useMemo, useState } from "react";
import {
  Button,
  DiffFileHeader,
  DiffView,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  notify,
  PaneLoading,
  SearchField,
  Text,
  TreeRow,
  WorkspaceCheckoutScope,
  revertHunk,
  useConfirmDelete,
} from "@misty/ui";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { useCheckoutHistory } from "@/shared/lib/use_checkout_history";
import { repositoryForgeAPI } from "@/features/agents/context-panel/repository_forge_api";
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { ChangesCommits } from "./ChangesCommits";
import { ChangesImageDiff } from "./ChangesImageDiff";
import { ChangesPromptButtons } from "./ChangesPromptButtons";
import { ChatCommitControls } from "./ChatCommitControls";
import { DiffDisplayMenu } from "./DiffDisplayMenu";
import { useChatMessages } from "@/features/agents/conversations/state/chat_messages";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import {
  chatActivityAPI,
  chatChangesKey,
  useChatChanges,
  type ChatFileChange,
  type ChatPlaceChanges,
} from "@/features/agents/context-panel/chat_activity_api";
import { openInFilesPane, placeName } from "@/features/agents/context-panel/ChatActivity";
import { OpenInEditorSubmenu } from "@/features/agents/context-panel/editor/FavoriteEditor";
import { InlineDiffEditor } from "./InlineDiffEditor";
import { isImageFilePath } from "@/features/file-access";
import { refreshCachedResource } from "@/api/cache/cached_resource";
import { commentDraftPort } from "@/shared/lib/comment_draft_port";
import { wentOn } from "@misty/work/conversation/went_on";

type Shown = { place: ChatPlaceChanges; file: ChatFileChange; key: string };

function useTurnLabels() {
  const messages = useChatMessages();
  return useMemo(() => {
    const labels = new Map<string, string>();
    let asked = "";
    for (const message of messages) {
      if (message.role === "user")
        asked =
          message.source === "by_itself"
            ? wentOn(message.content).why
            : (message.content.trim().split("\n")[0] ?? "");
      else if (message.invocationId && asked) labels.set(message.invocationId, asked);
    }
    return labels;
  }, [messages]);
}

const folderOf = (relative: string) => {
  const at = relative.lastIndexOf("/");
  return at < 0 ? "" : relative.slice(0, at);
};

export default function ChangesPane({ conversationId }: { conversationId: string }) {
  const [turn, setTurn] = useState<number | undefined>();
  const whole = useChatChanges(conversationId);
  const scoped = useChatChanges(conversationId, turn);
  const changes = turn === undefined ? whole : scoped;
  const labels = useTurnLabels();
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [tree, setTree] = useState(false);
  const display = useDiffDisplay();
  const { layout, wrap, hideWhitespace } = display;
  const [showGraph, setShowGraph] = useState(false);
  const [graphSha, setGraphSha] = useState<string>();
  const [section, setSection] = useState<"diffs" | "commits">("diffs");
  const [folded, setFolded] = useState<Record<string, boolean>>({});
  const [foldedDirs, setFoldedDirs] = useState<Set<string>>(new Set());
  const [editingKey, setEditingKey] = useState<string | null>(null);
  const confirm = useConfirmDelete();
  const data = changes.data;
  // Do not infer a Git target from file order, a search filter or a narrower turn selection.
  const roots = useMemo(
    () => [
      ...new Set(
        [...(whole.data?.places ?? []), ...(data?.places ?? [])]
          .map((place) => place.root)
          .filter(Boolean),
      ),
    ],
    [whole.data, data],
  );
  const [selectedRoot, setSelectedRoot] = useState("");
  const repoRoot =
    roots.length === 1 ? roots[0]! : roots.includes(selectedRoot) ? selectedRoot : "";

  const history = useCheckoutHistory(
    section === "commits" ? repoRoot : "",
    repositoryForgeAPI.commits,
  );
  const graphSupported = Array.isArray(history.commits[0]?.parentIds);
  useCheckoutUpdates(roots, () => {
    void whole.reload();
    if (turn !== undefined) void scoped.reload();
  });
  const several = (data?.places.length ?? 0) > 1;
  const files: Shown[] = useMemo(() => {
    const q = deferredQuery.trim().toLowerCase();
    return (data?.places ?? [])
      .filter((place) => !repoRoot || place.root === repoRoot)
      .flatMap((place) =>
        place.files
          .filter((file) => {
            if (!q) return true;
            if (file.relative.toLowerCase().includes(q)) return true;
            if (file.before?.toLowerCase().includes(q)) return true;
            if (file.after?.toLowerCase().includes(q)) return true;
            return false;
          })
          .map((file) => ({ place, file, key: `${place.root}\n${file.relative}` })),
      );
  }, [data, deferredQuery, repoRoot]);
  const isOpen = (key: string) =>
    !(folded[key] ?? (display.filesCollapsed || Boolean(data?.large)));
  const setAll = (open: boolean) =>
    setFolded(Object.fromEntries(files.map((shown) => [shown.key, !open])));
  const turnName = (n: number, runId: string) => {
    const asked = labels.get(runId);
    return asked ? `Turn ${n}, ${asked}` : `Turn ${n}`;
  };
  const scopeName =
    turn === undefined
      ? "Whole chat"
      : turnName(turn, data?.turns.find((each) => each.n === turn)?.runId ?? "");

  const revert = async (shown: Shown, hunk: number) => {
    const { file } = shown;
    if (file.before === null || file.after === null) return;
    const ok = await confirm.confirm({
      title: "Revert this change?",
      what: `The agent's change to these lines of ${file.relative} goes back to how it was. The file as it is now is kept as a version.`,
      confirmLabel: "Revert",
    });
    if (!ok) return;
    try {
      await chatActivityAPI.revert(
        conversationId,
        file.path,
        revertHunk(file.relative, file.before, file.after, hunk, hideWhitespace),
      );
      checkoutChanged(shown.place.root);
      await Promise.all([
        refreshCachedResource(chatChangesKey(conversationId), () =>
          chatActivityAPI.changes(conversationId),
        ),
        turn === undefined ? undefined : scoped.reload(),
      ]);
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "That change couldn't be reverted.",
        tone: "error",
      });
    }
  };

  const fileRow = (shown: Shown) => {
    const { file, place, key } = shown;
    const open = isOpen(key);
    const editing = editingKey === key;
    const isImage = isImageFilePath(file.relative);
    const where = several ? `${placeName(place)}/${file.relative}` : file.relative;
    return (
      <div key={key} data-diff-color-scheme={display.colorScheme} className="min-w-0">
        <DiffFileHeader
          path={where}
          added={file.added}
          removed={file.removed}
          open={open}
          onToggle={() => setFolded((current) => ({ ...current, [key]: open }))}
          actions={
            <>
              {!file.binary && !file.deleted ? (
                <IconButton
                  label={editing ? "Close inline editor" : "Edit inline"}
                  aria-pressed={editing}
                  onClick={() => {
                    if (!open) setFolded((current) => ({ ...current, [key]: false }));
                    setEditingKey((cur) => (cur === key ? null : key));
                  }}
                >
                  <Pencil />
                </IconButton>
              ) : null}
              <IconButton
                label="Open in Files"
                disabled={file.deleted}
                onClick={() => openInFilesPane(file.path)}
              >
                <SquareArrowOutUpRight />
              </IconButton>
              <DropdownMenu>
                <MenuTrigger
                  iconOnly
                  icon={MoreHorizontal}
                  label={`Actions for ${file.relative}`}
                />
                <DropdownMenuContent align="end">
                  <OpenInEditorSubmenu path={file.path} disabled={file.deleted} />
                  <MenuItem
                    icon={FolderOpen}
                    label="Show in folder"
                    disabled={file.deleted}
                    onSelect={() =>
                      void filesAPI
                        .reveal(file.path)
                        .catch(() => notify({ message: "Couldn't show that file.", tone: "error" }))
                    }
                  />
                </DropdownMenuContent>
              </DropdownMenu>
            </>
          }
        />
        {open && editing ? (
          <InlineDiffEditor
            filePath={file.path}
            displayPath={where}
            rootPath={place.root}
            onSaved={() => {
              void whole.reload();
              if (turn !== undefined) void scoped.reload();
            }}
            onClose={() => setEditingKey(null)}
          />
        ) : null}
        {open ? (
          isImage ? (
            <ChangesImageDiff file={file} />
          ) : file.binary || file.large ? (
            <Text as="p" size="meta" tone="muted" className="m-0 px-4 py-3">
              {file.binary ? "A file that isn't text" : "Too large to show here"}
            </Text>
          ) : (
            <DiffView
              header={false}
              layout={layout}
              wrap={wrap}
              hideWhitespace={hideWhitespace}
              colorScheme={display.colorScheme}
              input={{ path: file.relative, before: file.before, after: file.after }}
              hunkActions={
                place.kind === "lent" && file.before !== null && file.after !== null
                  ? [{ label: "Revert", onSelect: (hunk) => void revert(shown, hunk) }]
                  : undefined
              }
            />
          )
        ) : null}
      </div>
    );
  };

  const body = () => {
    if (!data && changes.loading) return <PaneLoading label="Loading the changes" />;
    if (!data)
      return (
        <ErrorState
          title="Couldn't read the changes"
          line="Something went wrong on this device. Try again in a moment."
          action={{ label: "Try again", onClick: () => void changes.reload() }}
        />
      );
    if (!files.length)
      return <EmptyState title={query ? "No changed files match" : "Nothing changed yet"} />;
    if (!tree) return files.map(fileRow);
    const groups = new Map<string, Shown[]>();
    for (const shown of files) {
      const dir = `${several ? `${placeName(shown.place)}/` : ""}${folderOf(shown.file.relative)}`;
      groups.set(dir, [...(groups.get(dir) ?? []), shown]);
    }
    return [...groups.entries()].map(([dir, list]) => (
      <div key={dir} className="min-w-0">
        {dir ? (
          <TreeRow
            label={dir}
            chevron
            expanded={!foldedDirs.has(dir)}
            onOpen={() =>
              setFoldedDirs((current) => {
                const next = new Set(current);
                if (next.has(dir)) next.delete(dir);
                else next.add(dir);
                return next;
              })
            }
          />
        ) : null}
        {foldedDirs.has(dir) ? null : list.map(fileRow)}
      </div>
    ));
  };

  return (
    <section aria-label="Changes" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <div className="flex items-center gap-1.5">
            <div role="tablist" aria-label="Changes view" className="flex items-center gap-0.5">
              <Button
                role="tab"
                size="sm"
                variant={section === "diffs" ? "secondary" : "quiet"}
                aria-selected={section === "diffs"}
                onClick={() => setSection("diffs")}
              >
                Diffs
              </Button>
              <Button
                role="tab"
                size="sm"
                variant={section === "commits" ? "secondary" : "quiet"}
                aria-selected={section === "commits"}
                onClick={() => (section === "commits" ? history.reload() : setSection("commits"))}
              >
                Commits
              </Button>
            </div>
            {section === "diffs" ? (
              <DropdownMenu>
                <MenuTrigger label="Scope" value={scopeName} variant="quiet" />
                <DropdownMenuContent align="start">
                  <MenuRadioGroup
                    value={turn === undefined ? "all" : String(turn)}
                    onValueChange={(value) => setTurn(value === "all" ? undefined : Number(value))}
                  >
                    <MenuRadioItem value="all" label="Whole chat" />
                    {[...(whole.data?.turns ?? [])]
                      .filter((each) => each.files > 0)
                      .reverse()
                      .map((each) => (
                        <MenuRadioItem
                          key={each.n}
                          value={String(each.n)}
                          label={turnName(each.n, each.runId)}
                        />
                      ))}
                  </MenuRadioGroup>
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </div>
        }
      >
        {section === "diffs" ? (
          <>
            {data?.large ? (
              <Text size="meta" tone="muted">
                Large diff
              </Text>
            ) : null}
            <SearchField
              aria-label="Filter changed files"
              placeholder="Filter"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              containerClassName="w-36"
            />
            {files.length > 0 && commentDraftPort.maybe() ? (
              <ChangesPromptButtons
                conversationId={conversationId}
                paths={files.map((shown) => shown.file.relative)}
                folderPath={repoRoot || undefined}
              />
            ) : null}
            <IconButton
              label={tree ? "Show as a list" : "Show as a tree"}
              onClick={() => setTree((value) => !value)}
            >
              {tree ? <List /> : <ListTree />}
            </IconButton>
            <DiffDisplayMenu
              display={display}
              onFoldAll={(fold) => setAll(!fold)}
              onRefresh={() => void changes.reload()}
            />
          </>
        ) : graphSupported ? (
          <IconButton
            label={showGraph ? "Show commit list" : "Show commit graph"}
            onClick={() => setShowGraph((prev) => !prev)}
          >
            {showGraph ? <List /> : <GitGraph />}
          </IconButton>
        ) : null}
      </FramedBar>
      <WorkspaceCheckoutScope
        roots={roots}
        value={repoRoot}
        onChange={(root) => {
          setSelectedRoot(root);
          setGraphSha(undefined);
        }}
      />
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
        {roots.map((root) => (
          <ChatCommitControls
            key={JSON.stringify([conversationId, root])}
            scope={conversationId}
            repoRoot={root}
            visible={section === "diffs" && repoRoot === root}
            canWrite={repoRoot === root && files.some((item) => item.place.root === root)}
          />
        ))}
        {section === "diffs" ? (
          body()
        ) : (
          <ChangesCommits
            history={history}
            graph={showGraph && graphSupported}
            selectedSha={graphSha}
            onSelect={setGraphSha}
            emptyTitle={
              repoRoot
                ? "No commits found"
                : roots.length > 1
                  ? "Choose a folder to view commits"
                  : "No repository for this chat"
            }
          />
        )}
      </div>
      {confirm.dialog}
    </section>
  );
}
