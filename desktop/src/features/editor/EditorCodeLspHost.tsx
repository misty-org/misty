import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type { Extension } from "@codemirror/state";
import type { LSPClient } from "@codemirror/lsp-client";
import { Button, Surface, Text, notify } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { ProjectTarget } from "./project_access";
import { lspStatusKey, useEditorDiagnosticsStore } from "./editor_diagnostics_store";
import {
  acquireLspClient,
  createLspFileExtension,
  lspInstall,
  lspStatus,
  restartLspClient,
  type OpenFileTarget,
} from "./editor_lsp_manager";
import {
  setProjectLspTrusted,
  useEditorLspTrust,
  useLspBannerDismissed,
} from "./editor_lsp_trust";
import {
  detectLspLanguage,
  lspLanguageDisplayName,
  lspLanguageId,
  projectTargetKey,
} from "./editor_lsp_types";
import { CONNECTION_LOST, useRemoteTargetHealth } from "./remote_project_transport";

const TRY_AGAIN_MS = 5_000;

/**
 * Connects an open workspace file to Misty's language server manager when trusted, and renders a
 * quiet non-blocking banner when trust, installation, or restart is needed. Missing or crashed
 * servers never block editing.
 */
export function useEditorCodeLsp({
  target,
  relative,
  readOnly,
  onOpenFile,
}: {
  target?: ProjectTarget;
  relative: string;
  readOnly: boolean;
  onOpenFile?(file: OpenFileTarget): void;
}): { extensions: Extension[]; banner: ReactNode } {
  const language = useMemo(
    () => (readOnly || !target ? null : detectLspLanguage(relative)),
    [readOnly, relative, target],
  );
  const targetKey = target ? projectTargetKey(target) : "";
  const statusKey = language && targetKey ? lspStatusKey(targetKey, language) : "";
  const status = useEditorDiagnosticsStore((s) => (statusKey ? s.statuses.get(statusKey) : undefined));
  const trusted = useEditorLspTrust((s) => (targetKey ? s.value[targetKey] === true : false));
  const dismissed = useLspBannerDismissed((s) =>
    statusKey ? s.dismissed.has(statusKey) : false,
  );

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
    void acquireLspClient(target, language, onOpenFile).then((acquired) => {
      if (!cancelled) setClient(acquired);
    });
    return () => {
      cancelled = true;
    };
  }, [language, onOpenFile, target, trusted]);

  // Code help ended with the connection to its computer, so it starts again once that is back.
  const { online } = useRemoteTargetHealth(target);
  const lost = status?.state === "stopped" && status.detail === CONNECTION_LOST;
  useEffect(() => {
    if (!lost || !online || !target || !language || !trusted) return;
    let timer: ReturnType<typeof setTimeout>;
    let stopped = false;
    const start = async () => {
      const acquired = await acquireLspClient(target, language, onOpenFile);
      if (stopped) return;
      if (acquired) setClient(acquired);
      else timer = setTimeout(() => void start(), TRY_AGAIN_MS);
    };
    void start();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [language, lost, onOpenFile, online, target, trusted]);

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
        const acquired = await acquireLspClient(target, language, onOpenFile);
        setClient(acquired);
      } else {
        notify({ tone: "error", message: result.message });
      }
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setInstalling(false);
    }
  }, [language, onOpenFile, target]);

  const handleRestart = useCallback(async () => {
    if (!target || !language) return;
    const acquired = await restartLspClient(target, language, onOpenFile);
    setClient(acquired);
  }, [language, onOpenFile, target]);

  const extensions = useMemo<Extension[]>(() => {
    if (!client || !target || !language || readOnly) return [];
    return [createLspFileExtension(client, target.root, relative, lspLanguageId(relative))];
  }, [client, language, readOnly, relative, target]);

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

  return { extensions, banner };
}
