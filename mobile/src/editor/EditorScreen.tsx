import { folderOf, nameOf } from "@misty/work/files/workspace_files";
import { documentPath, isUnsaved } from "@misty/work/project/open_documents";
import { ActionSheet, AreaBar, ConfirmSheet, EmptyState, IconButton, Notice, OpenTabs, PageHeader, PaneLoading, type TabItem } from "@misty/ui-native";
import { useIsFocused } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, FileCode, Files, GitBranch, History, MessagesSquare, Plus, Search, SquareTerminal, UserPen, X } from "lucide-react-native";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { useKeyboardState } from "react-native-keyboard-controller";
import { SafeAreaInsetsContext, useSafeAreaInsets } from "react-native-safe-area-context";
import { FileActions } from "@/files/FileActions";
import { FilePane, type FileControls } from "@/files/FilePane";
import { serverOf } from "@misty/work/project/remote_folder";
import { projectChanged, useProjectRead } from "@/git/project_reads";
import { SourceControl } from "@/git/SourceControl";
import { kindOf } from "@/library/kinds";
import { useAgents } from "@/model/agent_store";
import { workspaceGone } from "@/model/asked";
import { useWorkspace } from "@/repository/AskedPage";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { Terminals } from "@/terminal/TerminalScreen";
import { aboutCode, askAgent, AskAgentSheet } from "./ask_agent";
import { ChatArea, useEditorChat } from "./ChatArea";
import { documents, useAgentsIn, useDocuments } from "./documents";
import { FilesArea } from "./FilesArea";
import { closeTabs, openInEditor, putEditorTabs, useEditorTabs, type EditorArea } from "./open_tabs";
import { useProjectName, useWorkspaceFolder } from "./projects";
import { SearchArea } from "./SearchArea";
import { StatusRow } from "./StatusRow";

/** How many files keep their place, undo steps and selection while another one shows. */
const keptOpen = 3;

/** Where a project is, without the name that the title already says. */
const besides = (title: string, where: string) => (where.startsWith(`${title} · `) ? where.slice(title.length + 3) : where);

/**
 * A project in the Editor: its files, search, Git, terminal and chat on one page, an area at a time. What isn't saved is
 * shared with Work's own pages.
 */
export function EditorScreen({ route, navigation }: NativeStackScreenProps<Pages, "Editor">) {
  const { workspaceId, path, line } = route.params;
  const { workspace, where } = useWorkspace(workspaceId);
  const { folder, problem, reload } = useWorkspaceFolder(workspaceId);
  useEffect(() => {
    if (folder && path) openInEditor(folder, path, line);
  }, [folder, line, path]);
  if (workspace && folder) return <Opened key={folder} project={folder} workspaceId={workspaceId} navigation={navigation} />;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={workspace?.name ?? "Editor"} line={besides(workspace?.name ?? "", where)} onBack={navigation.goBack} />
      {workspace ? <PaneLoading label="Finding the project" problem={problem} onRetry={reload} /> : <EmptyState title={workspaceGone} />}
    </View>
  );
}

function Opened({ project, workspaceId, navigation }: { project: string; workspaceId: string; navigation: PagesNavigation }) {
  const { workspace, computer } = useWorkspace(workspaceId);
  const { where } = useProjectName(project);
  const { files, shown, place, area } = useEditorTabs(project);
  const insets = useSafeAreaInsets();
  const typing = useKeyboardState((state) => state.isVisible);
  const focused = useIsFocused();
  const open = useDocuments((state) => state.documents);
  const { shown: chat } = useEditorChat(project, workspaceId);
  const [making, setMaking] = useState(false);
  const [menu, setMenu] = useState<string>();
  const [heldMenu, setHeldMenu] = useState("");
  if (menu && menu !== heldMenu) setHeldMenu(menu);
  /** Tabs that wait for what happens to their unsaved edits. */
  const [closing, setClosing] = useState<string[]>();
  const [heldClosing, setHeldClosing] = useState<string[]>([]);
  if (closing && closing !== heldClosing) setHeldClosing(closing);
  // An area starts when it is first opened, and goes on while another one shows.
  const [started, setStarted] = useState<EditorArea[]>([area]);
  if (!started.includes(area)) setStarted([...started, area]);
  const [recent, setRecent] = useState<string[]>(shown ? [shown] : []);
  if (shown && recent[0] !== shown) setRecent([shown, ...recent.filter((file) => file !== shown)].slice(0, keptOpen));
  const changes = useProjectRead(project, "changed count", async (access) => (await access.gitStatus()).entries.length);
  // Areas stay as they were while hidden, and other programs may have changed the project meanwhile.
  useEffect(() => {
    if (area === "git" || area === "files") projectChanged(project);
  }, [area, project]);
  const name = computer?.name ?? "The computer";
  // While the computer is there, what is out of reach is the server the project is on.
  const owner = (computer?.online && serverOf(project)) || name;
  useAgentsIn(project);
  // Dragging a selection or scrolling a shell sideways must not swipe the page away. The screen's edge still does.
  const dragged = area === "code" || area === "terminal";
  useEffect(() => navigation.setOptions({ fullScreenGestureEnabled: !dragged }), [dragged, navigation]);

  const documentOf = (relative: string) => open.get(documentPath(project, relative));
  const unsaved = (relative: string) => {
    const document = documentOf(relative);
    return document ? isUnsaved(document) : false;
  };
  const forget = (gone: string[]) => {
    for (const relative of gone) documents.close(documentPath(project, relative));
    closeTabs(project, gone);
  };
  const close = (gone: string[]) => (gone.some(unsaved) ? setClosing(gone) : forget(gone));
  const waiting = heldClosing.filter(unsaved);
  const tabs = useMemo(() => {
    const names = files.map(nameOf);
    return files.map((file, at) => {
      const document = open.get(documentPath(project, file));
      const label = names[at] ?? file;
      const twin = names.some((other, index) => index !== at && other === label);
      return { id: file, label, kind: kindOf(file), folder: twin ? nameOf(folderOf(file)) || undefined : undefined, unsaved: document ? isUnsaved(document) : false };
    });
  }, [files, open, project]);
  const items: TabItem<EditorArea>[] = [
    { value: "code", label: "Open files", icon: FileCode },
    { value: "files", label: "Files", icon: Files },
    { value: "search", label: "Search", icon: Search },
    { value: "git", label: "Git", icon: GitBranch, count: changes.answer || undefined },
    { value: "terminal", label: "Terminal", icon: SquareTerminal },
    { value: "chat", label: "Chat", icon: MessagesSquare },
  ];
  const header = (title: string, actions?: ReactNode, line = where, onPress?: () => void) => <PageHeader title={title} line={besides(title, line)} onBack={navigation.goBack} onPress={onPress} actions={actions} />;
  const strip = tabs.length ? <OpenTabs tabs={tabs} value={shown} onChange={(file) => openInEditor(project, file)} onClose={(file) => close([file])} onLongPress={setMenu} /> : null;
  const status = <StatusRow project={project} computer={serverOf(project) ?? name} />;
  const fileHeader = (relative: string) => (controls: FileControls) => (
    <>
      {header(`${controls.dirty ? "• " : ""}${nameOf(relative)}`, <FileActions relative={relative} controls={controls} />, folderOf(relative) || where)}
      {strip}
      {status}
    </>
  );
  const ask = (relative: string, selection: Parameters<typeof aboutCode>[1], instruction?: string) => {
    const about = aboutCode(relative, selection, unsaved(relative), instruction);
    if (!chat) return askAgent(workspaceId, about);
    const { drafts, write } = useAgents.getState();
    write(chat.id, [drafts[chat.id], about].filter(Boolean).join("\n\n"));
    putEditorTabs(project, { area: "chat", chat: chat.id });
  };
  const areaView = (of: EditorArea, content: ReactNode) =>
    started.includes(of) ? (
      <View key={of} className={area === of ? "flex-1" : "hidden"} accessibilityElementsHidden={area !== of} importantForAccessibility={area === of ? "auto" : "no-hide-descendants"}>
        {content}
      </View>
    ) : null;

  return (
    <View className="flex-1 bg-charcoal-bg">
      {/* The bar under the areas already clears the bottom of the screen. */}
      <SafeAreaInsetsContext.Provider value={typing ? insets : { ...insets, bottom: 0 }}>
        {areaView(
          "code",
          shown ? (
            files.filter((file) => recent.includes(file)).map((file) => (
              <View key={file} className={file === shown ? "flex-1" : "hidden"}>
                <FilePane
                  project={project}
                  relative={file}
                  line={file === shown ? place?.line : undefined}
                  goes={file === shown ? place?.turn : undefined}
                  computer={name}
                  header={fileHeader(file)}
                  onOpen={(to) => openInEditor(project, to.relative, to.line)}
                  onAsk={(selection, instruction) => ask(file, selection, instruction)}
                  onOther={(to) => putEditorTabs(project, { area: to === "open" ? "files" : "search" })}
                />
              </View>
            ))
          ) : (
            <>
              {header(workspace?.name ?? "Editor")}
              {status}
              <EmptyState title="No files are open" action={{ label: "Show files", onPress: () => putEditorTabs(project, { area: "files" }) }} />
            </>
          ),
        )}
        {areaView(
          "files",
          <>
            {header(workspace?.name ?? "Files", <IconButton label="New file or folder" icon={Plus} onPress={() => setMaking(true)} />)}
            {status}
            <FilesArea project={project} making={making} onNew={setMaking} />
          </>,
        )}
        {areaView("search", <>{header("Search")}<SearchArea project={project} /></>)}
        {areaView("git", <>{header("Git")}<SourceControl project={project} onOpenFile={(relative) => openInEditor(project, relative)} /></>)}
        {areaView("terminal", <Terminals visible={area === "terminal"} workspaceId={workspaceId} header={(line, actions) => header("Terminal", actions, line)} />)}
        {areaView("chat", <ChatArea project={project} workspaceId={workspaceId} header={(title, actions, onPress) => header(title, actions, where, onPress)} />)}
      </SafeAreaInsetsContext.Provider>
      {typing && focused ? null : <AreaBar items={items} value={area} onChange={(next) => putEditorTabs(project, { area: next })} />}
      <AskAgentSheet onStarted={(id) => putEditorTabs(project, { area: "chat", chat: id })} />
      <ActionSheet
        open={Boolean(menu)}
        onClose={() => setMenu(undefined)}
        label={heldMenu}
        rows={[
          { label: "History", icon: History, onPress: () => navigation.navigate("FileHistory", { project, relative: heldMenu }) },
          { label: "Who changed what", icon: UserPen, onPress: () => navigation.navigate("Blame", { project, relative: heldMenu }) },
          { label: "Copy path", icon: Copy, onPress: () => void Clipboard.setStringAsync(heldMenu) },
          { label: "Close", icon: X, onPress: () => close([heldMenu]) },
          ...(files.length > 1 ? [{ label: "Close the others", icon: X, onPress: () => close(files.filter((file) => file !== heldMenu)) }, { label: "Close all", icon: X, onPress: () => close(files) }] : []),
        ]}
      />
      <ConfirmSheet
        open={Boolean(closing)}
        onClose={() => setClosing(undefined)}
        title={waiting.length === 1 ? `Save ${nameOf(waiting[0] ?? "")}?` : `Save ${waiting.length} files?`}
        body={`Your edits aren’t on ${owner} yet.`}
        confirm="Save and close"
        onConfirm={async () => {
          for (const relative of waiting) {
            const at = documentPath(project, relative);
            if (!(await documents.save(at))) throw new Error(documents.get(at)?.waiting ? `${owner} is asleep or offline, so ${nameOf(relative)} stays open. It is saved when it’s back.` : `${nameOf(relative)} couldn’t be saved, so it stays open.`);
          }
          forget(heldClosing);
        }}
      >
        <Notice message="Without saving, your edits are gone." action={{ label: "Close without saving", onPress: () => { setClosing(undefined); forget(heldClosing); } }} className="mx-3" />
      </ConfirmSheet>
    </View>
  );
}
