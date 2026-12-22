import {
  ChevronsDownUp,
  FolderOpen,
  History,
  MoreHorizontal,
  RefreshCw,
  Undo2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  notify,
  PaneLoading,
  SearchField,
  Spinner,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  ToolSuspense,
  TreeRow,
  lazyTool,
  useConfirmDelete,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { disk, FileNameIcon } from "@/features/files";
import {
  filesAPI,
  type DirEntry,
  type FileIndexEntry,
  type SearchHit,
} from "@/features/agents/context-panel/files/files_api";
import {
  createFilesStore,
  FilesStoreContext,
  useFilesStore,
  useFilesStoreApi,
} from "@/features/agents/context-panel/files/files_store";
import { isUnder, joinPath } from "@/features/agents/context-panel/files/paths";
import { chatActivityAPI } from "@/features/agents/context-panel/chat_activity_api";
import { nameOf, useFolderGrants } from "@/features/agents/context-panel/ChatActivity";
import { useChatDialog } from "@/features/agents/context-panel/side_panel_store";
import { useFolderRound } from "@/features/agents/context-panel/folder_synced";
import {
  formatSyncTooltip,
  hasThreadFolderSync,
  syncThreadById,
  useThreadFolderSyncState,
} from "@/features/agents/channel-threads/thread_folder_sync";
import { PaneFolder } from "./PaneFolder";

const EditorPane = lazyTool(() => import("@/features/agents/context-panel/editor/EditorPane"));

const MOST_FOUND = 200;

interface Root {
  path: string;
  label: string;
  lent: boolean;
}

type Listing = DirEntry[] | { error: string };

const failed = (cause: unknown, fallback: string) =>
  notify({ message: cause instanceof Error ? cause.message : fallback, tone: "error" });

function useListings(roots: Root[]) {
  const [listed, setListed] = useState<Record<string, Listing>>({});
  const load = useCallback((dir: string) => {
    void filesAPI.listDir(dir).then(
      (entries) => setListed((current) => ({ ...current, [dir]: entries })),
      (cause: unknown) =>
        setListed((current) => ({
          ...current,
          [dir]: { error: cause instanceof Error ? cause.message : "Couldn't read this folder." },
        })),
    );
  }, []);
  const key = roots.map((root) => root.path).join("\n");
  useEffect(() => {
    for (const dir of key ? key.split("\n") : []) load(dir);
  }, [key, load]);
  return { listed, load, reset: () => setListed({}) };
}

function useFound(roots: Root[], query: string) {
  const [index, setIndex] = useState<Record<string, FileIndexEntry[]>>({});
  const [hits, setHits] = useState<{ root: Root; hit: SearchHit }[] | null>(null);
  const text = query.startsWith("?") ? query.slice(1).trim() : "";
  const name = query.startsWith("?") ? "" : query.trim().toLowerCase();
  const key = roots.map((root) => root.path).join("\n");
  useEffect(() => {
    if (!name) return;
    for (const root of roots)
      if (!index[root.path])
        void filesAPI.fileIndex(root.path).then(
          (entries) => setIndex((current) => ({ ...current, [root.path]: entries })),
          () => setIndex((current) => ({ ...current, [root.path]: [] })),
        );
    // eslint-disable-next-line react-hooks/exhaustive-deps -- reads each root's index once
  }, [name, key]);
  useEffect(() => {
    setHits(null);
    if (!text) return;
    let live = true;
    const timer = window.setTimeout(() => {
      void Promise.all(
        roots.map((root) =>
          filesAPI.searchText(root.path, text).then(
            (found) => found.map((hit) => ({ root, hit })),
            () => [],
          ),
        ),
      ).then((found) => live && setHits(found.flat().slice(0, MOST_FOUND)));
    }, 250);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- searches again when the words or roots change
  }, [text, key]);
  const names = useMemo(() => {
    if (!name) return [];
    return roots
      .flatMap((root) =>
        (index[root.path] ?? [])
          .filter((entry) => !entry.isDir && entry.rel.toLowerCase().includes(name))
          .map((entry) => ({ root, rel: entry.rel })),
      )
      .slice(0, MOST_FOUND);
  }, [index, name, roots]);
  return { text, name, hits, names };
}

function FileMenu(props: { path: string; lent: boolean; onUndo(): void }) {
  return (
    <>
      <MenuItem
        icon={FolderOpen}
        label="Show in folder"
        onSelect={() =>
          void filesAPI.reveal(props.path).catch((cause) => failed(cause, "Couldn't show it."))
        }
      />
      {props.lent ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={History}
            label="Versions"
            onSelect={() => useChatDialog.getState().show({ kind: "versions", path: props.path })}
          />
          <MenuItem icon={Undo2} label="Undo the agent's change" onSelect={props.onUndo} />
        </>
      ) : null}
    </>
  );
}

function Tree(props: { roots: Root[]; query: string; collapse: number }) {
  const { roots } = props;
  const { listed, load } = useListings(roots);
  const [open, setOpen] = useState<Set<string>>(() => new Set(roots.map((root) => root.path)));
  const filesStore = useFilesStoreApi();
  const active = useFilesStore((state) => state.activeFilePath);
  const found = useFound(roots, props.query);
  const confirm = useConfirmDelete();
  useEffect(() => {
    if (props.collapse) setOpen(new Set());
  }, [props.collapse]);
  const pick = (path: string) => void filesStore.getState().openFile(path);
  const undo = async (path: string) => {
    try {
      const versions = await disk.versions(path);
      const latest = versions.find((version) => version.who === "agent");
      if (!latest) return notify({ message: "The agent hasn't changed this file." });
      const ok = await confirm.confirm({
        title: `Undo the agent's change to ${nameOf(path)}?`,
        what: "The file goes back to how it was before the agent's last change. The file as it is now is kept as a version.",
        confirmLabel: "Undo",
      });
      if (!ok) return;
      await disk.restoreVersion(path, latest.id);
      notify({ message: `${nameOf(path)} is back as it was.` });
      void filesStore.getState().reloadFile(path);
    } catch (cause) {
      failed(cause, "The change couldn't be undone.");
    }
  };
  const toggle = (dir: string) => {
    const opening = !open.has(dir);
    if (opening && !listed[dir]) load(dir);
    setOpen((current) => {
      const next = new Set(current);
      if (opening) next.add(dir);
      else next.delete(dir);
      return next;
    });
  };
  const rows: ReactNode[] = [];
  const walk = (dir: string, depth: number, root: Root) => {
    const listing = listed[dir];
    if (!listing) {
      rows.push(<PaneLoading key={`${dir}:loading`} inline label="Loading the folder" />);
      return;
    }
    if (!Array.isArray(listing)) {
      rows.push(
        <Text key={`${dir}:error`} as="p" size="meta" tone="muted" wrap className="m-0 px-3 py-1">
          {listing.error}
        </Text>,
      );
      return;
    }
    for (const entry of listing) {
      const path = joinPath(dir, entry.name);
      const expanded = entry.isDir && open.has(path);
      rows.push(
        <TreeRow
          key={path}
          label={entry.name}
          full={path}
          depth={depth}
          chevron={entry.isDir}
          expanded={entry.isDir ? expanded : undefined}
          icon={
            <FileNameIcon
              name={entry.name}
              kind={entry.isDir ? "folder" : "file"}
              open={expanded}
            />
          }
          selected={!entry.isDir && active === path}
          dimmed={entry.ignored}
          onOpen={() => (entry.isDir ? toggle(path) : pick(path))}
          menu={
            entry.isDir ? undefined : (
              <FileMenu path={path} lent={root.lent} onUndo={() => void undo(path)} />
            )
          }
        />,
      );
      if (expanded) walk(path, depth + 1, root);
    }
  };
  if (found.name || found.text) {
    if (found.text && !found.hits) return <PaneLoading label="Searching" />;
    const list = found.text
      ? (found.hits ?? []).map(({ root, hit }) => (
          <TreeRow
            key={`${hit.path}:${hit.line}`}
            label={hit.text.trim() || nameOf(hit.path)}
            detail={`${nameOf(hit.path)}:${hit.line}`}
            full={hit.path}
            icon={<FileNameIcon name={nameOf(hit.path)} />}
            onOpen={() => pick(hit.path)}
            menu={<FileMenu path={hit.path} lent={root.lent} onUndo={() => void undo(hit.path)} />}
          />
        ))
      : found.names.map(({ root, rel }) => {
          const path = joinPath(root.path, rel);
          return (
            <TreeRow
              key={path}
              label={nameOf(rel)}
              detail={rel.includes("/") ? rel.slice(0, rel.lastIndexOf("/")) : root.label}
              full={path}
              icon={<FileNameIcon name={nameOf(rel)} />}
              selected={active === path}
              onOpen={() => pick(path)}
              menu={<FileMenu path={path} lent={root.lent} onUndo={() => void undo(path)} />}
            />
          );
        });
    return (
      <div role="tree" aria-label="Found files" className="grid content-start gap-px p-1.5">
        {list.length ? list : <EmptyState title="Nothing matches" />}
        {confirm.dialog}
      </div>
    );
  }
  for (const root of roots) {
    const expanded = open.has(root.path);
    rows.push(
      <TreeRow
        key={root.path}
        label={root.label}
        full={root.path}
        chevron
        expanded={expanded}
        icon={<FileNameIcon name={root.label} kind="folder" open={expanded} />}
        onOpen={() => toggle(root.path)}
      />,
    );
    if (expanded) walk(root.path, 1, root);
  }
  return (
    <div role="tree" aria-label="Files" className="grid content-start gap-px p-1.5">
      {rows}
      {confirm.dialog}
    </div>
  );
}

function Files(props: { conversationId: string; agent: AgentProfile; folder: string }) {
  const grants = useFolderGrants(props.agent.id);
  const roots = useMemo<Root[]>(
    () => [
      { path: props.folder, label: "Working folder", lent: false },
      ...(grants.data ?? []).map((grant) => ({
        path: grant.root,
        label: nameOf(grant.root),
        lent: true,
      })),
    ],
    [props.folder, grants.data],
  );
  const filesStore = useFilesStoreApi();
  const active = useFilesStore((state) => state.activeFilePath);
  const [query, setQuery] = useState("");
  const [collapse, setCollapse] = useState(0);
  const [round, setRound] = useState(0);
  const synced = useFolderRound(props.conversationId);
  const folderSync = useThreadFolderSyncState(props.conversationId);
  const canSyncFolder = hasThreadFolderSync(props.conversationId);
  const syncing = folderSync?.phase === "syncing";
  const refresh = () => {
    if (canSyncFolder) void syncThreadById(props.conversationId);
    setRound((n) => n + 1);
  };
  useEffect(() => {
    if (!synced) return;
    const files = filesStore.getState();
    for (const path of files.openFiles)
      if (!files.dirtyPaths[path] && isUnder(path, props.folder)) void files.reloadFile(path);
  }, [synced, props.folder, filesStore]);
  return (
    <SplitPanes direction="horizontal" autoSaveId="chat-files" className="min-h-0 min-w-0 flex-1">
      {active ? (
        <>
          <SplitPane id="editor" order={1} defaultSize={60} minSize={30} className="flex flex-col">
            <ToolSuspense label="Loading the editor" what="the editor">
              <EditorPane key={active} path={active} />
            </ToolSuspense>
          </SplitPane>
          <SplitHandle direction="horizontal" label="Resize the file list" seam />
        </>
      ) : null}
      <SplitPane id="tree" order={2} defaultSize={40} minSize={30} className="flex flex-col">
        <FramedBar
          size="tools"
          start={
            <SearchField
              aria-label="Filter files"
              placeholder="Filter, or ? to search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              containerClassName="min-w-0 flex-1"
            />
          }
        >
          {canSyncFolder ? (
            syncing ? (
              <span aria-label="Syncing folder" className="flex size-8 items-center justify-center">
                <Spinner />
              </span>
            ) : (
              <IconButton label={formatSyncTooltip(folderSync)} onClick={refresh}>
                <RefreshCw />
              </IconButton>
            )
          ) : null}
          <DropdownMenu>
            <MenuTrigger iconOnly icon={MoreHorizontal} label="More file actions" />
            <DropdownMenuContent align="end">
              <MenuItem
                icon={FolderOpen}
                label="Show working folder"
                onSelect={() =>
                  void chatActivityAPI
                    .showFolder(props.conversationId)
                    .catch((cause: unknown) => failed(cause, "Couldn't show the folder."))
                }
              />
              <MenuItem icon={RefreshCw} label="Refresh" onSelect={refresh} />
              <MenuItem
                icon={ChevronsDownUp}
                label="Collapse all"
                onSelect={() => setCollapse((value) => value + 1)}
              />
            </DropdownMenuContent>
          </DropdownMenu>
        </FramedBar>
        <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
          <Tree key={`${round}:${synced}`} roots={roots} query={query} collapse={collapse} />
        </div>
      </SplitPane>
    </SplitPanes>
  );
}

export default function FilesPane(props: {
  conversationId: string;
  agent: AgentProfile;
  tabId?: string;
}) {
  const inherited = useFilesStoreApi();
  const [isolated] = useState(() =>
    props.tabId && props.tabId !== "files" ? createFilesStore() : inherited,
  );
  return (
    <FilesStoreContext value={isolated}>
      <PaneFolder conversationId={props.conversationId}>
        {(folder) => <Files {...props} folder={folder} />}
      </PaneFolder>
    </FilesStoreContext>
  );
}
