import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Extension } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { LSPClient } from "@codemirror/lsp-client";
import { Braces } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuTrigger,
  RenameItemDialog,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { CodeHelpAction } from "./code_help_commands";
import { showFoundPlaces } from "@misty/work/project/code_places_store";
import type { CodeFileEdit } from "@misty/work/project/lsp_replies";
import type { ProjectTarget } from "./project_access";
import {
  lspStatusKey,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import {
  acquireLspClient,
  createLspFileExtension,
  lspInstall,
  lspStatus,
  restartLspClient,
  type OpenFileTarget,
} from "./editor_lsp_manager";
import { setProjectLspTrusted, useEditorLspTrust, useLspBannerDismissed } from "./editor_lsp_trust";
import {
  detectLspLanguage,
  lspLanguageDisplayName,
  lspLanguageId,
  projectTargetKey,
} from "@misty/work/project/editor_lsp_types";
import type * as CodeHelpCommands from "./code_help_commands";
import { CONNECTION_LOST, useRemoteTargetHealth } from "./remote_project_transport";

const TRY_AGAIN_MS = 5_000;

type Commands = typeof CodeHelpCommands;
type RenameTarget = Awaited<ReturnType<Commands["renameTarget"]>>;

const say = (error: unknown) =>
  notify({ tone: "error", message: error instanceof Error ? error.message : String(error) });

/**
 * Connects an open workspace file to Misty's language server manager when trusted, and renders a
 * quiet non-blocking banner when trust, installation, or restart is needed. Missing or crashed
 * servers never block editing.
 */
export function useEditorCodeLsp({
  target,
  relative,
  readOnly,
  view,
  viewKey,
  onOpenFile,
  onApplyEdits,
}: {
  target?: ProjectTarget;
  relative: string;
  readOnly: boolean;
  view: EditorView | null;
  /** The view that lists the places found. */
  viewKey: string;
  onOpenFile(file: OpenFileTarget): void;
  /** Makes a change across files, all of it or nothing. `name` is what it replaces. */
  onApplyEdits(files: CodeFileEdit[], name: string): Promise<{ unsaved: number }>;
}): {
  extensions: Extension[];
  banner: ReactNode;
  headerExtra: ReactNode;
  dialogs: ReactNode;
  /** Tell it that the open file was saved. */
  saved(): void;
} {
  const language = useMemo(
    () => (readOnly || !target ? null : detectLspLanguage(relative)),
    [readOnly, relative, target],
  );
  const targetKey = target ? projectTargetKey(target) : "";
  const statusKey = language && targetKey ? lspStatusKey(targetKey, language) : "";
  const status = useEditorDiagnosticsStore((s) =>
    statusKey ? s.statuses.get(statusKey) : undefined,
  );
  const trusted = useEditorLspTrust((s) => (targetKey ? s.value[targetKey] === true : false));
  const dismissed = useLspBannerDismissed((s) => (statusKey ? s.dismissed.has(statusKey) : false));

  const [client, setClient] = useState<LSPClient | null>(null);
  const [installing, setInstalling] = useState(false);

  // Probe server binary availability without starting any server process.
  useEffect(() => {
    if (!target || !language || !hasTauriInternals()) return;
    void lspStatus(target, language).catch(() => undefined);
  }, [language, target]);

  // Once trusted, acquire or reconnect the LSP client cleanly.
  useEffect(() => {
    if (!target || !language || !trusted || !hasTauriInternals()) {
      setClient(null);
      return;
    }
    let cancelled = false;
    void acquireLspClient(target, language).then((acquired) => {
      if (!cancelled) setClient(acquired);
    });
    return () => {
      cancelled = true;
    };
  }, [language, target, trusted]);

  // Code help ended with the connection to its computer, so it starts again once that is back.
  const { online } = useRemoteTargetHealth(target);
  const lost = status?.state === "stopped" && status.detail === CONNECTION_LOST;
  useEffect(() => {
    if (!lost || !online || !target || !language || !trusted) return;
    let timer: ReturnType<typeof setTimeout>;
    let stopped = false;
    const start = async () => {
      const acquired = await acquireLspClient(target, language);
      if (stopped) return;
      if (acquired) setClient(acquired);
      else timer = setTimeout(() => void start(), TRY_AGAIN_MS);
    };
    void start();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [language, lost, online, target, trusted]);

  const handleTrustProject = useCallback(() => {
    if (!targetKey) return;
    setProjectLspTrusted(targetKey, true);
    if (statusKey) useLspBannerDismissed.getState().reset(statusKey);
  }, [statusKey, targetKey]);

  const handleDismiss = useCallback(() => {
    if (!statusKey) return;
    useLspBannerDismissed.getState().dismiss(statusKey);
  }, [statusKey]);

  const handleInstall = useCallback(async () => {
    if (!target || !language) return;
    setInstalling(true);
    try {
      const result = await lspInstall(target, language);
      if (result.installed) {
        notify({ message: `Installed ${lspLanguageDisplayName(language)} language server.` });
        await lspStatus(target, language);
        const acquired = await acquireLspClient(target, language);
        setClient(acquired);
      } else {
        notify({ tone: "error", message: result.message });
      }
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setInstalling(false);
    }
  }, [language, target]);

  const handleRestart = useCallback(async () => {
    if (!target || !language) return;
    const acquired = await restartLspClient(target, language);
    setClient(acquired);
  }, [language, target]);

  const [commands, setCommands] = useState<Commands | null>(null);
  const [busy, setBusy] = useState(false);
  const [renaming, setRenaming] = useState<RenameTarget | null>(null);
  useEffect(() => {
    if (!client || commands) return;
    void import("./code_help_commands").then(setCommands);
  }, [client, commands]);
  const run = async (action: CodeHelpAction) => {
    if (!view || !target || !commands || busy) return;
    setBusy(true);
    try {
      if (action === "format") {
        if (!(await commands.formatFile(view))) notify({ message: "Already formatted." });
      } else if (action === "rename") setRenaming(await commands.renameTarget(view));
      else {
        const places = await commands.findPlaces(view, target.root, action);
        const [only] = places;
        if (!only)
          notify({
            message: action === "definition" ? "No definition found." : "No references found.",
          });
        else if (action === "references") showFoundPlaces(viewKey, { title: "References", places });
        else if (places.length > 1) showFoundPlaces(viewKey, { title: "Definitions", places });
        else if (only.relative)
          onOpenFile({ relative: only.relative, line: only.line, column: only.column });
        else notify({ message: "This is defined outside the project, so Misty can’t open it." });
      }
    } catch (error) {
      say(error);
    } finally {
      setBusy(false);
    }
  };
  // The keys stay the same while what they do follows the latest view and project.
  const runRef = useRef<(action: CodeHelpAction) => void>(() => undefined);
  useEffect(() => {
    runRef.current = (action) => void run(action);
  });

  const rename = async (name: string) => {
    if (!view || !target || !commands || !renaming || name === renaming.name) return;
    const files = await commands.renameEdits(view, target.root, renaming, name);
    const { unsaved } = await onApplyEdits(files, renaming.name);
    const count = files.length === 1 ? "1 file" : `${files.length} files`;
    notify({
      message: unsaved
        ? `Renamed in ${count}. Save the open ones to keep it.`
        : `Renamed in ${count}.`,
    });
  };

  const saved = useCallback(() => {
    if (view && client) commands?.fileSaved(view);
  }, [client, commands, view]);

  const extensions = useMemo<Extension[]>(() => {
    if (!client || !target || !language || readOnly) return [];
    return [
      createLspFileExtension(client, target.root, relative, lspLanguageId(relative)),
      ...(commands ? [commands.codeHelpKeymap((action) => runRef.current(action))] : []),
    ];
  }, [client, commands, language, readOnly, relative, target]);

  const banner = useMemo<ReactNode>(() => {
    if (!target || !language || !hasTauriInternals() || dismissed) return null;
    const langName = lspLanguageDisplayName(language);

    if (!trusted) {
      return (
        <Surface
          tone="card"
          edge="hairline"
          data-slot="editor-lsp-banner"
          className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
        >
          <Text size="meta" tone="muted" wrap>
            Start {langName} code help for this project? Language servers can run project code.
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" variant="quiet" onClick={handleDismiss}>
              Not now
            </Button>
            <Button size="sm" variant="primary" onClick={handleTrustProject}>
              Trust project
            </Button>
          </div>
        </Surface>
      );
    }

    if (status?.state === "missing") {
      return (
        <Surface
          tone="card"
          edge="hairline"
          data-slot="editor-lsp-banner"
          className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
        >
          <Text size="meta" tone="muted" wrap>
            {langName} language server isn’t installed
            {status.installHint ? ` (${status.installHint})` : ""}.
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" variant="quiet" disabled={installing} onClick={handleDismiss}>
              Dismiss
            </Button>
            {status.canInstall ? (
              <Button
                size="sm"
                variant="primary"
                disabled={installing}
                onClick={() => void handleInstall()}
              >
                Install server
              </Button>
            ) : null}
          </div>
        </Surface>
      );
    }

    if (status?.state === "crashed") {
      return (
        <Surface
          tone="card"
          edge="hairline"
          data-slot="editor-lsp-banner"
          className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
        >
          <Text size="meta" tone="muted" wrap>
            {langName} language server stopped unexpectedly. Editing still works normally.
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" variant="quiet" onClick={handleDismiss}>
              Dismiss
            </Button>
            <Button size="sm" variant="primary" onClick={() => void handleRestart()}>
              Restart server
            </Button>
          </div>
        </Surface>
      );
    }

    return null;
  }, [
    dismissed,
    handleDismiss,
    handleInstall,
    handleRestart,
    handleTrustProject,
    installing,
    language,
    status,
    target,
    trusted,
  ]);

  const headerExtra =
    client && commands && !readOnly ? (
      <DropdownMenu>
        <MenuTrigger iconOnly icon={Braces} label="Code help" disabled={busy} />
        <DropdownMenuContent align="end">
          <MenuItem
            label="Go to definition"
            shortcut="F12"
            onSelect={() => void run("definition")}
          />
          <MenuItem
            label="Find references"
            shortcut="⇧F12"
            onSelect={() => void run("references")}
          />
          <MenuItem label="Rename" shortcut="F2" onSelect={() => void run("rename")} />
          <MenuItem label="Format file" shortcut="⇧⌥F" onSelect={() => void run("format")} />
        </DropdownMenuContent>
      </DropdownMenu>
    ) : null;

  const dialogs = renaming ? (
    <RenameItemDialog
      title={`Rename ${renaming.name}`}
      initialName={renaming.name}
      confirmLabel="Rename"
      onConfirm={rename}
      onClose={() => setRenaming(null)}
    />
  ) : null;

  return { extensions, banner, headerExtra, dialogs, saved };
}
