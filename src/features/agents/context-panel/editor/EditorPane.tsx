// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { closeSearchPanel, openSearchPanel } from "@codemirror/search";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { EditorSelection, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import CodeMirror from "@uiw/react-codemirror";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { Button, PaneLoading, Text, WorkspaceHtmlPreview } from "@misty/ui";
import { errorText } from "@/features/agents/context-panel/project_api";
import type { FileContent } from "@/features/agents/context-panel/files/files_api";
import { fileName, useFilesStore } from "@/features/agents/context-panel/files/files_store";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { usePluginSyntax } from "@/shared/lib/editor_syntax";
import { useEditorReveal } from "./editor_reveal";
import { editorSyntax } from "./plugin_syntax";
import { editorBinding, useEditorScope, privateEditorKey, privateOrHandled } from "./editor_scope";
import { useEditorWordWrap } from "./editor_settings";
import { FilePreviewPane } from "./FilePreviewPane";
import {
  EditorSearchPanel,
  type EditorSearchDirection,
  type EditorSearchFocusRequest,
} from "./EditorSearchPanel";
import {
  clearEditorSearchQuery,
  createEditorSearchExtensions,
  type EditorSearchKeymapActions,
} from "./editor_search";
import {
  canPreviewFile,
  isHtmlFile,
  isMarkdownFile,
  opensInPreview,
  type EditorViewMode,
} from "./editor_view_mode";
import { useEditorNavigation, type WorkspaceEditorBinding } from "./workspace_editor_navigation";
import { WorkspaceEditorCommands } from "./WorkspaceEditorCommands";
import {
  BASIC_SETUP,
  editorFrameClass,
  IS_MAC,
  LINE_SELECTION,
  PANEL_THEME,
} from "./editor_pane_setup";
import { FileEditorHeader } from "./FileEditorHeader";
import { HtmlPreview } from "./HtmlPreview";
import { MarkdownPreview } from "./MarkdownPreview";

function observeDocumentTheme(changed: () => void) {
  if (typeof document === "undefined") return () => {};
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}

function readDocumentTheme(): "light" | "dark" {
  if (typeof document === "undefined") return "dark";
  return document.documentElement.dataset.theme === "light" ? "light" : "dark";
}

export default function EditorPane({ path }: { path: string }) {
  const entry = useFilesStore((state) => state.fileStates[path]);
  const reloadFile = useFilesStore((state) => state.reloadFile);
  const wordWrap = useEditorWordWrap((state) => state.value);
  const setWordWrap = useEditorWordWrap((state) => state.set);
  if (entry?.error) {
    return (
      <Text
        bare
        as="div"
        size="meta"
        tone="muted"
        className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center break-all"
      >
        <p>{entry.error}</p>
        <Button size="sm" variant="secondary" onClick={() => void reloadFile(path)}>
          Try again
        </Button>
      </Text>
    );
  }
  if (!entry?.content) return <PaneLoading label={`Loading ${fileName(path)}`} />;
  return (
    <FileEditor
      key={`${path}:${entry.loadNonce}`}
      path={path}
      content={entry.content}
      wordWrap={wordWrap}
      onToggleWordWrap={() => setWordWrap((wrap) => !wrap)}
    />
  );
}

export type { WorkspaceEditorBinding } from "./workspace_editor_navigation";

export function FileEditor({
  workspace: input,
  path: filePath,
  content,
  wordWrap,
  onToggleWordWrap,
}: {
  workspace?: WorkspaceEditorBinding;
  path: string;
  content: FileContent;
  wordWrap: boolean;
  onToggleWordWrap(): void;
}) {
  const workspace = editorBinding(input);
  const documentTheme = useSyncExternalStore<"light" | "dark">(
    observeDocumentTheme,
    readDocumentTheme,
    () => "dark",
  );
  const privateBuffer = !!workspace?.privateBuffer;
  const path = privateBuffer ? fileName(filePath) : filePath;
  const setFileDirty = useFilesStore((state) => state.setFileDirty);
  const saveFile = useFilesStore((state) => state.saveFile);
  const focused = useWorkspaceViewFocused();
  const activeFile = useFilesStore((state) => state.activeFilePath === path);
  const isActiveTab = workspace ? focused : activeFile;
  const editorRef = useRef<EditorView | null>(null);

  const name = fileName(path);
  const syntax = usePluginSyntax(privateBuffer ? "" : name);
  const pluginLanguage = useMemo(
    () =>
      !privateBuffer && syntax && !LanguageDescription.matchFilename(languages, name)
        ? editorSyntax(syntax)
        : [],
    [name, syntax, privateBuffer],
  );
  const isMarkdown = isMarkdownFile(name);
  const isHtml = isHtmlFile(name);
  // Workspace HTML always uses the current local buffer, never chat file transport.
  const markdown = isMarkdown ? workspace?.markdown : undefined;
  const html = isHtml && !content.truncated ? workspace?.html : undefined;
  const preview = markdown ?? html;
  const canPreview = workspace ? !!preview : canPreviewFile(name);

  const startText = content.text ?? "";
  const [chatDraft, setDraft] = useState(startText);
  const [chatSaved, setSavedText] = useState(startText);
  const [chatSaving, setSaving] = useState(false);
  const [chatError, setSaveError] = useState<string | null>(null);
  const draft = workspace?.text ?? chatDraft;
  const savedText = workspace?.saved ?? chatSaved;
  const saving = workspace?.saving ?? chatSaving;
  const saveError = workspace?.error ?? chatError;
  const [chatViewMode, setViewMode] = useState<EditorViewMode>(
    canPreview &&
      opensInPreview(name) &&
      (workspace || useEditorReveal.getState().target?.path !== path)
      ? "preview"
      : "edit",
  );
  const viewMode = workspace ? (preview?.shown ? "preview" : "edit") : chatViewMode;
  const [previewReloadKey, setPreviewReloadKey] = useState(0);
  const [previewSearchOpen, setPreviewSearchOpen] = useState(false);
  const [languageExtension, setLanguageExtension] = useState<Extension[]>([]);
  const readOnly = content.truncated;

  const [editorView, setEditorView] = useState<EditorView | null>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchReplace, setSearchReplace] = useState(false);
  const [searchFocus, setSearchFocus] = useState<EditorSearchFocusRequest>({
    target: "find",
    token: 0,
  });
  const searchOpenRef = useRef(false);
  const navigateRef = useRef<((direction: EditorSearchDirection) => void) | null>(null);
  useEditorNavigation(
    viewMode === "edit" ? editorView : null,
    path,
    focused && isActiveTab,
    workspace,
  );
  const readOnlyRef = useRef(readOnly);
  useEffect(() => {
    readOnlyRef.current = readOnly;
  });

  const openEditorSearch = useCallback((view: EditorView, replace: boolean) => {
    if (replace && readOnlyRef.current) return;
    openSearchPanel(view);
    searchOpenRef.current = true;
    setSearchOpen(true);
    setSearchReplace(replace);
    setSearchFocus((current) => ({
      target: replace ? "replace" : "find",
      token: current.token + 1,
    }));
  }, []);

  const closeEditorSearchInternal = useCallback((focusEditor: boolean) => {
    if (!searchOpenRef.current) return false;
    searchOpenRef.current = false;
    setSearchOpen(false);
    setSearchReplace(false);
    const view = editorRef.current;
    if (view?.dom.isConnected) {
      closeSearchPanel(view);
      clearEditorSearchQuery(view);
      const { selection } = view.state;
      if (selection.ranges.length === 1) {
        view.dispatch({ selection: EditorSelection.single(selection.main.head) });
      }
      if (focusEditor) view.focus();
    }
    return true;
  }, []);
  const closeEditorSearch = useCallback(
    () => closeEditorSearchInternal(true),
    [closeEditorSearchInternal],
  );

  useLayoutEffect(() => {
    if (isActiveTab) return;
    closeEditorSearchInternal(false);
    setPreviewSearchOpen(false);
  }, [isActiveTab, closeEditorSearchInternal]);

  const stepEditorSearch = useCallback(
    (view: EditorView, direction: EditorSearchDirection) => {
      if (!searchOpenRef.current) {
        openEditorSearch(view, false);
        return true;
      }
      navigateRef.current?.(direction);
      return true;
    },
    [openEditorSearch],
  );

  const searchActionsRef = useRef<EditorSearchKeymapActions>({
    openFind: (view) => {
      openEditorSearch(view, false);
      return true;
    },
    openReplace: (view) => {
      if (readOnlyRef.current) return true;
      openEditorSearch(view, true);
      return true;
    },
    findNext: (view) => stepEditorSearch(view, "next"),
    findPrevious: (view) => stepEditorSearch(view, "prev"),
    close: () => closeEditorSearch(),
  });

  const dirty = !readOnly && draft !== savedText;
  const [line, setLine] = useState(1);
  const [column, setColumn] = useState(1);
  const editorScope = useEditorScope(
    path,
    line,
    dirty,
    focused && isActiveTab && !!editorView && !readOnly && viewMode === "edit",
    privateBuffer,
  );
  const save = useCallback(async () => {
    if (workspace) return workspace.onSave();
    setSaving(true);
    setSaveError(null);
    try {
      const committed = await saveFile(path, draft);
      setSavedText(committed);
    } catch (error) {
      setSaveError(errorText(error));
    } finally {
      setSaving(false);
    }
  }, [path, draft, saveFile, workspace]);
  const saveRef = useRef(save);
  const dirtyRef = useRef(dirty);
  const savingRef = useRef(saving);
  useEffect(() => {
    saveRef.current = save;
    dirtyRef.current = dirty;
    savingRef.current = saving;
  });

  const searchExtensions = useMemo(
    () => createEditorSearchExtensions(searchActionsRef, IS_MAC),
    [],
  );
  const saveKeymap = useMemo(
    () =>
      keymap.of([
        {
          key: "Mod-s",
          preventDefault: true,
          run: () => {
            if (dirtyRef.current && !savingRef.current) void saveRef.current();
            return true;
          },
        },
      ]),
    [],
  );
  const links = markdown?.documents?.extension;
  const extensions = useMemo(
    () => [
      PANEL_THEME,
      LINE_SELECTION,
      saveKeymap,
      ...languageExtension,
      pluginLanguage,
      links ?? [],
      ...searchExtensions,
      ...(wordWrap ? [EditorView.lineWrapping] : []),
    ],
    [languageExtension, pluginLanguage, links, wordWrap, searchExtensions, saveKeymap],
  );

  const scoped = !!workspace;
  useEffect(() => {
    if (scoped) return;
    setFileDirty(path, dirty);
    return () => setFileDirty(path, false);
  }, [dirty, path, setFileDirty, scoped]);

  useEffect(() => {
    if (privateBuffer || readOnly || !isActiveTab) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (privateOrHandled(event)) return;
      const mod = IS_MAC ? event.metaKey : event.ctrlKey;
      if (!mod || event.altKey || event.shiftKey || event.key.toLowerCase() !== "s") return;
      if (editorRef.current?.hasFocus) return;
      event.preventDefault();
      if (dirtyRef.current && !savingRef.current) void saveRef.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [privateBuffer, readOnly, isActiveTab]);

  useEffect(() => {
    if (!isActiveTab || !isMarkdown || viewMode !== "preview") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (privateOrHandled(event)) return;
      const mod = IS_MAC ? event.metaKey : event.ctrlKey;
      if (!mod || event.altKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      setPreviewSearchOpen((open) => !open);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isActiveTab, isMarkdown, viewMode]);

  const changeViewMode = useCallback(
    (mode: EditorViewMode) => {
      setPreviewSearchOpen(false);
      closeEditorSearch();
      if (preview) preview.onShow(mode === "preview");
      else setViewMode(mode);
    },
    [closeEditorSearch, preview],
  );

  useEffect(() => {
    let cancelled = false;
    setLanguageExtension([]);
    const described = LanguageDescription.matchFilename(languages, name);
    if (!described) return;
    void described
      .load()
      .then((support) => !cancelled && setLanguageExtension([support]))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [name]);

  useEffect(
    () => () => {
      editorRef.current = null;
    },
    [],
  );

  if (content.kind !== "text") {
    if (privateBuffer) return <Text wrap>Only plain text is available in this editor.</Text>;
    return <FilePreviewPane path={path} name={name} modifiedMs={content.mtimeMs} />;
  }

  return (
    <div
      ref={editorScope}
      data-private-editor={privateBuffer || undefined}
      onKeyDown={privateBuffer ? privateEditorKey : undefined}
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-clip"
    >
      <FileEditorHeader
        actions={
          workspace &&
          !privateBuffer &&
          editorView &&
          viewMode === "edit" && (
            <WorkspaceEditorCommands
              view={editorView}
              line={line}
              column={column}
              finding={searchOpen}
              onFind={openEditorSearch}
              binding={workspace}
              focused={focused}
              onToggleWordWrap={onToggleWordWrap}
              onPreview={preview ? () => changeViewMode("preview") : undefined}
            />
          )
        }
        workspaceShortcuts={!!workspace && !privateBuffer}
        path={path}
        name={name}
        dirty={dirty}
        readOnly={readOnly}
        canPreview={canPreview}
        isMarkdown={isMarkdown}
        isHtml={isHtml}
        viewMode={viewMode}
        onViewModeChange={changeViewMode}
        onReloadPreview={() => setPreviewReloadKey((key) => key + 1)}
        saving={saving}
        onSave={() => void save()}
        searchOpen={previewSearchOpen}
        onToggleSearch={() => setPreviewSearchOpen((open) => !open)}
        wordWrap={wordWrap}
        onToggleWordWrap={onToggleWordWrap}
      />
      {saveError ? (
        <Text
          wrap
          size="caption"
          tone="removed"
          className="border-b px-3 py-2 break-all"
          role="alert"
        >
          {saveError}
        </Text>
      ) : null}
      {canPreview && viewMode === "preview" ? (
        isMarkdown ? (
          <MarkdownPreview
            renderWorkspace={markdown?.render}
            path={path}
            draft={draft}
            active={isActiveTab}
            searchOpen={previewSearchOpen}
            onSearchOpenChange={setPreviewSearchOpen}
          />
        ) : workspace ? (
          isActiveTab &&
          html?.active && (
            <WorkspaceHtmlPreview
              key={path}
              name={name}
              text={draft}
              reloadKey={previewReloadKey}
            />
          )
        ) : (
          <HtmlPreview path={path} name={name} reloadKey={previewReloadKey} active={isActiveTab} />
        )
      ) : (
        <>
          <EditorSearchPanel
            view={editorView}
            open={searchOpen}
            showReplace={searchReplace}
            readOnly={readOnly}
            isMac={IS_MAC}
            focusRequest={searchFocus}
            documentText={draft}
            onShowReplaceChange={setSearchReplace}
            onClose={closeEditorSearch}
            navigateRef={navigateRef}
          />
          <div className={editorFrameClass}>
            <CodeMirror
              className="min-h-0 flex-1 overflow-hidden"
              height="100%"
              value={draft}
              theme={workspace?.theme ?? documentTheme}
              onCreateEditor={(view) => {
                editorRef.current = view;
                setEditorView(view);
              }}
              onUpdate={({ state, selectionSet, docChanged, transactions }) => {
                if (!selectionSet && !docChanged) return;
                const head = state.selection.main.head;
                const row = state.doc.lineAt(head);
                setLine(row.number);
                if (workspace) {
                  const col = head - row.from + 1;
                  setColumn(col);
                  const restoring = transactions.some((t) =>
                    t.isUserEvent("select.workspace-restore"),
                  );
                  workspace.navigation?.onCursor(
                    row.number,
                    col,
                    restoring ? "restore" : undefined,
                  );
                }
              }}
              onChange={workspace?.onChange ?? setDraft}
              extensions={extensions}
              readOnly={readOnly}
              basicSetup={BASIC_SETUP}
            />
          </div>
        </>
      )}
    </div>
  );
}
