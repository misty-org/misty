import { FolderOpen, ListTree, List, MoreHorizontal, SquareArrowOutUpRight } from "lucide-react";
import { useMemo, useState } from "react";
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
  Input,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  notify,
  PaneLoading,
  SearchField,
  Text,
  TreeRow,
  revertHunk,
  useConfirmDelete,
} from "@misty/ui";
import {
  repositoryForgeAPI,
  type GitCommitItem,
} from "@/features/agents/context-panel/repository_forge_api";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import {
  chatActivityAPI,
  chatChangesKey,
  useChatChanges,
  type ChatFileChange,
  type ChatPlaceChanges,
} from "@/features/agents/context-panel/chat_activity_api";
import { openInFilesPane, placeName } from "@/features/agents/context-panel/ChatActivity";
import { refreshCachedResource } from "@/api/cache/cached_resource";

type Shown = { place: ChatPlaceChanges; file: ChatFileChange; key: string };

function useTurnLabels(conversationId: string) {
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === conversationId)?.messages,
  );
  return useMemo(() => {
    const labels = new Map<string, string>();
    let asked = "";
    for (const message of messages ?? []) {
      if (message.role === "user") asked = message.content.trim().split("\n")[0] ?? "";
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
  const labels = useTurnLabels(conversationId);
  const [query, setQuery] = useState("");
  const [tree, setTree] = useState(false);
  const [layout, setLayout] = useState<"auto" | "unified" | "split">("auto");
  const [wrap, setWrap] = useState(false);
  const [hideWhitespace, setHideWhitespace] = useState(false);
  const [section, setSection] = useState<"diffs" | "commits">("diffs");
  const [commitMessage, setCommitMessage] = useState("");
  const [committing, setCommitting] = useState(false);
  const [commits, setCommits] = useState<GitCommitItem[]>([]);
  const [forgeLoading, setForgeLoading] = useState(false);
  const [forgeError, setForgeError] = useState<string | null>(null);
  const [folded, setFolded] = useState<Record<string, boolean>>({});
  const [foldedDirs, setFoldedDirs] = useState<Set<string>>(new Set());
  const confirm = useConfirmDelete();
  const data = changes.data;
  const repoRoot = data?.places[0]?.root ?? "";

  const loadSection = async (next: "diffs" | "commits") => {
    setSection(next);
    if (next === "diffs" || !repoRoot) return;
    setForgeLoading(true);
    setForgeError(null);
    try {
      setCommits(await repositoryForgeAPI.commits(repoRoot, 100));
    } catch (cause) {
      setForgeError(cause instanceof Error ? cause.message : "Could not load commits.");
    } finally {
      setForgeLoading(false);
    }
  };

  const handleCommit = async (push: boolean) => {
    if (!repoRoot || !commitMessage.trim()) return;
    setCommitting(true);
    try {
      await repositoryForgeAPI.commitAndPush(repoRoot, commitMessage, push);
      setCommitMessage("");
      notify({ message: push ? "Committed and pushed." : "Committed changes." });
      await changes.reload();
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Commit failed.",
        tone: "error",
      });
    } finally {
      setCommitting(false);
    }
  };
  const several = (data?.places.length ?? 0) > 1;
  const files: Shown[] = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.places ?? []).flatMap((place) =>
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
  }, [data, query]);
  const isOpen = (key: string) => !(folded[key] ?? Boolean(data?.large));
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
        revertHunk(file.relative, file.before, file.after, hunk),
      );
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
    const where = several ? `${placeName(place)}/${file.relative}` : file.relative;
    return (
      <div key={key} className="min-w-0">
        <DiffFileHeader
          path={where}
          added={file.added}
          removed={file.removed}
          open={open}
          onToggle={() => setFolded((current) => ({ ...current, [key]: open }))}
          actions={
            <>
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
        {open ? (
          file.binary || file.large ? (
            <Text as="p" size="meta" tone="muted" className="m-0 px-4 py-3">
              {file.binary ? "A file that isn't text" : "Too large to show here"}
            </Text>
          ) : (
            <DiffView
              header={false}
              layout={layout}
              wrap={wrap}
              input={{
                path: file.relative,
                before:
                  hideWhitespace && file.before !== null
                    ? file.before.replace(/[ \t]+/g, " ")
                    : file.before,
                after:
                  hideWhitespace && file.after !== null
                    ? file.after.replace(/[ \t]+/g, " ")
                    : file.after,
              }}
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
          line="Something went wrong on this computer. Try again in a moment."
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
                onClick={() => void loadSection("diffs")}
              >
                Diffs
              </Button>
              <Button
                role="tab"
                size="sm"
                variant={section === "commits" ? "secondary" : "quiet"}
                aria-selected={section === "commits"}
                onClick={() => void loadSection("commits")}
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
            <IconButton
              label={tree ? "Show as a list" : "Show as a tree"}
              onClick={() => setTree((value) => !value)}
            >
              {tree ? <List /> : <ListTree />}
            </IconButton>
            <DropdownMenu>
              <MenuTrigger iconOnly icon={MoreHorizontal} label="Diff display options" />
              <DropdownMenuContent align="end">
                <MenuRadioGroup
                  value={layout}
                  onValueChange={(value) => setLayout(value as "auto" | "unified" | "split")}
                >
                  <MenuRadioItem value="auto" label="Auto layout" />
                  <MenuRadioItem value="unified" label="Unified diff" />
                  <MenuRadioItem value="split" label="Split diff" />
                </MenuRadioGroup>
                <MenuSeparator />
                <MenuItem
                  label={wrap ? "Disable word wrap" : "Word wrap"}
                  onSelect={() => setWrap((v) => !v)}
                />
                <MenuItem
                  label={hideWhitespace ? "Show whitespace" : "Hide whitespace"}
                  onSelect={() => setHideWhitespace((v) => !v)}
                />
                <MenuSeparator />
                <MenuItem label="Unfold all" onSelect={() => setAll(true)} />
                <MenuItem label="Fold all" onSelect={() => setAll(false)} />
                <MenuSeparator />
                <MenuItem label="Refresh" onSelect={() => void changes.reload()} />
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        ) : null}
      </FramedBar>
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
        {section === "diffs" ? (
          <>
            {repoRoot && files.length > 0 ? (
              <form
                onSubmit={(event) => {
                  event.preventDefault();
                  void handleCommit(false);
                }}
                className="flex items-center gap-2 border-b border-edge px-3 py-2"
              >
                <Input
                  value={commitMessage}
                  onChange={(event) => setCommitMessage(event.target.value)}
                  placeholder="Commit message…"
                  aria-label="Commit message"
                  className="flex-1"
                />
                <Button type="submit" size="sm" disabled={committing || !commitMessage.trim()}>
                  Commit
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  disabled={committing || !commitMessage.trim()}
                  onClick={() => void handleCommit(true)}
                >
                  Commit &amp; push
                </Button>
              </form>
            ) : null}
            {body()}
          </>
        ) : forgeLoading ? (
          <PaneLoading label="Loading commits" />
        ) : forgeError ? (
          <ErrorState
            title="Could not load commits"
            line={forgeError}
            action={{ label: "Try again", onClick: () => void loadSection("commits") }}
          />
        ) : commits.length === 0 ? (
          <EmptyState title={repoRoot ? "No commits found" : "No repository for this chat"} />
        ) : (
          <div className="divide-y divide-edge">
            {commits.map((commit) => (
              <div key={commit.sha} className="flex items-center justify-between gap-3 px-3 py-2">
                <div className="min-w-0">
                  <Text as="p" bare size="control" className="truncate">
                    {commit.subject}
                  </Text>
                  <Text as="p" bare size="meta" tone="muted">
                    {commit.shortSha} · {commit.author}
                  </Text>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
      {confirm.dialog}
    </section>
  );
}
