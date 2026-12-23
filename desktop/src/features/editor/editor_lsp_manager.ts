import { listen } from "@tauri-apps/api/event";
import type { ChangeSet, Extension, Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { LSPClient, Transport, Workspace, WorkspaceFile } from "@codemirror/lsp-client";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  pollDeviceLspEvents,
  sendDeviceLspInstall,
  sendDeviceLspMessages,
  sendDeviceLspStart,
  sendDeviceLspStatus,
  sendDeviceLspStop,
} from "./remote_project_transport";
import type { ProjectTarget } from "./project_access";
import {
  lspStatusKey,
  publishLspDiagnostics,
  setLspServerStatus,
  useEditorDiagnosticsStore,
} from "./editor_diagnostics_store";
import {
  filePathToUri,
  projectTargetKey,
  uriToRelativePath,
  type EditorLspPayload,
  type LspInstallResult,
  type LspLanguage,
  type LspServerStatus,
} from "./editor_lsp_types";

export const EDITOR_LSP_EVENT = "misty://editor-lsp";

export interface OpenFileTarget {
  relative: string;
  line?: number;
  column?: number;
}

export async function lspStatus(
  target: ProjectTarget,
  language: LspLanguage,
): Promise<LspServerStatus> {
  const status =
    target.kind === "device"
      ? await sendDeviceLspStatus(target.deviceId, target.root, language)
      : await invoke<LspServerStatus>("editor_lsp_status", { target, language });
  setLspServerStatus(projectTargetKey(target), status);
  return status;
}

export async function lspStart(
  target: ProjectTarget,
  language: LspLanguage,
): Promise<LspServerStatus> {
  const status =
    target.kind === "device"
      ? await sendDeviceLspStart(target.deviceId, target.root, language)
      : await invoke<LspServerStatus>("editor_lsp_start", { target, language });
  setLspServerStatus(projectTargetKey(target), status);
  return status;
}

export async function lspSend(
  target: ProjectTarget,
  language: LspLanguage,
  message: string,
): Promise<void> {
  if (target.kind === "device") {
    await sendDeviceLspMessages(target.deviceId, target.root, language, [message]);
    return;
  }
  await invoke<void>("editor_lsp_send", { target, language, message });
}

export async function lspStop(target: ProjectTarget, language: LspLanguage): Promise<void> {
  if (target.kind === "device") {
    await sendDeviceLspStop(target.deviceId, target.root, language);
    return;
  }
  await invoke<void>("editor_lsp_stop", { target, language });
}

export async function lspInstall(
  target: ProjectTarget,
  language: LspLanguage,
): Promise<LspInstallResult> {
  if (target.kind === "device") {
    return sendDeviceLspInstall(target.deviceId, target.root, language);
  }
  return invoke<LspInstallResult>("editor_lsp_install", { target, language });
}

interface ManagedClientEntry {
  target: ProjectTarget;
  targetKey: string;
  language: LspLanguage;
  client: LSPClient;
  handlers: Set<(payload: string) => void>;
  onOpenFile?: (target: OpenFileTarget) => void;
  stopPolling?: () => void;
}

const clients = new Map<string, ManagedClientEntry>();
const pendingClients = new Map<string, Promise<LSPClient | null>>();
let eventBridgePromise: Promise<void> | null = null;

function dispatchLspEvent(targetKey: string, inner: EditorLspPayload["event"]): void {
  const key = lspStatusKey(targetKey, inner.language);
  if (inner.kind === "message") {
    const entry = clients.get(key);
    if (!entry) return;
    for (const handler of entry.handlers) {
      try {
        handler(inner.payload);
      } catch {
        // Keep message routing resilient if one consumer throws.
      }
    }
    return;
  }
  const prev = useEditorDiagnosticsStore.getState().statuses.get(key);
  setLspServerStatus(targetKey, {
    language: inner.language,
    state: inner.state,
    binary: prev?.binary ?? null,
    installHint: prev?.installHint ?? null,
    canInstall: prev?.canInstall ?? false,
    detail: inner.detail,
  });
  if (inner.state === "crashed" || inner.state === "stopped") {
    const entry = clients.get(key);
    if (entry) {
      entry.stopPolling?.();
      try {
        entry.client.disconnect();
      } catch {}
      clients.delete(key);
    }
  }
}

function ensureLspEventBridge(): Promise<void> {
  if (!hasTauriInternals()) return Promise.resolve();
  if (!eventBridgePromise) {
    eventBridgePromise = listen<EditorLspPayload>(EDITOR_LSP_EVENT, (event) => {
      dispatchLspEvent(event.payload.targetKey, event.payload.event);
    })
      .then(() => undefined)
      .catch(() => {
        eventBridgePromise = null;
      });
  }
  return eventBridgePromise;
}

/**
 * Acquires (starting if needed) a shared `@codemirror/lsp-client` instance for `(target, language)`.
 * Uses dynamic import so `@codemirror/lsp-client` stays outside the initial startup bundle.
 */
export async function acquireLspClient(
  target: ProjectTarget,
  language: LspLanguage,
  onOpenFile?: (file: OpenFileTarget) => void,
): Promise<LSPClient | null> {
  if (!hasTauriInternals()) return null;
  const targetKey = projectTargetKey(target);
  const key = lspStatusKey(targetKey, language);

  const existing = clients.get(key);
  if (existing && existing.client.connected) {
    if (onOpenFile) existing.onOpenFile = onOpenFile;
    return existing.client;
  }

  const inflight = pendingClients.get(key);
  if (inflight) return inflight;

  const task = (async (): Promise<LSPClient | null> => {
    try {
      await ensureLspEventBridge();
      const status = await lspStart(target, language);
      if (status.state === "missing" || status.state === "crashed") return null;

      const lsp = await import("@codemirror/lsp-client");
      const handlers = new Set<(value: string) => void>();

      // Coalesce rapid didChange notifications for remote Misty device relay to respect rate limits.
      let sendChain: Promise<void> = Promise.resolve();
      const deviceOutbox: string[] = [];
      let flushTimer: ReturnType<typeof setTimeout> | null = null;

      const flushDeviceOutbox = () => {
        flushTimer = null;
        if (target.kind !== "device" || deviceOutbox.length === 0) return;
        const batch = deviceOutbox.splice(0, deviceOutbox.length);
        sendChain = sendChain
          .then(() => sendDeviceLspMessages(target.deviceId, target.root, language, batch))
          .catch(() => undefined);
      };

      const transport: Transport = {
        send(message: string) {
          if (target.kind === "device") {
            deviceOutbox.push(message);
            if (!flushTimer) flushTimer = setTimeout(flushDeviceOutbox, 120);
            return;
          }
          sendChain = sendChain
            .then(() => lspSend(target, language, message))
            .catch(() => undefined);
        },
        subscribe(handler) {
          handlers.add(handler);
        },
        unsubscribe(handler) {
          handlers.delete(handler);
        },
      };

      const entryRef: { current?: ManagedClientEntry } = {};

      class MistyLspWorkspace extends lsp.Workspace {
        files: WorkspaceFile[] = [];
        private views = new Map<string, Set<EditorView>>();

        openFile(uri: string, languageId: string, view: EditorView): void {
          let set = this.views.get(uri);
          if (!set) {
            set = new Set();
            this.views.set(uri, set);
          }
          set.add(view);
          if (!this.getFile(uri)) {
            const file: WorkspaceFile = {
              uri,
              languageId,
              version: 0,
              doc: view.state.doc,
              getView: (main?: EditorView) => {
                const active = this.views.get(uri);
                if (!active || active.size === 0) return null;
                if (main && active.has(main)) return main;
                return active.values().next().value ?? null;
              },
            };
            this.files.push(file);
            this.client.didOpen(file);
          }
        }

        closeFile(uri: string, view: EditorView): void {
          const set = this.views.get(uri);
          if (set) {
            set.delete(view);
            if (set.size > 0) return;
            this.views.delete(uri);
          }
          const idx = this.files.findIndex((f) => f.uri === uri);
          if (idx >= 0) {
            this.files.splice(idx, 1);
            this.client.didClose(uri);
          }
        }

        syncFiles() {
          const updates: { file: WorkspaceFile; prevDoc: Text; changes: ChangeSet }[] = [];
          for (const file of this.files) {
            const view = file.getView();
            const plugin = view ? lsp.LSPPlugin.get(view) : null;
            if (plugin && !plugin.unsyncedChanges.empty) {
              updates.push({
                file,
                prevDoc: file.doc,
                changes: plugin.unsyncedChanges,
              });
              file.doc = view!.state.doc;
              file.version += 1;
              plugin.clear();
            }
          }
          return updates;
        }

        async displayFile(uri: string): Promise<EditorView | null> {
          const existingFile = this.getFile(uri);
          const existingView = existingFile?.getView();
          const relative = uriToRelativePath(target.root, uri);
          if (relative && entryRef.current?.onOpenFile) {
            entryRef.current.onOpenFile({ relative });
          }
          return existingView ?? null;
        }
      }

      const client = new lsp.LSPClient({
        rootUri: filePathToUri(target.root, ""),
        timeout: target.kind === "local" ? 5000 : 12000,
        workspace: (c) => new MistyLspWorkspace(c),
        extensions: lsp.languageServerExtensions(),
        notificationHandlers: {
          "textDocument/publishDiagnostics": (_client, params) => {
            if (params && typeof params.uri === "string" && Array.isArray(params.diagnostics)) {
              publishLspDiagnostics(targetKey, target.root, params.uri, params.diagnostics);
            }
            // Return false so @codemirror/lsp-client's built-in serverDiagnostics() still renders inline marks.
            return false;
          },
        },
      });

      let stopPolling: (() => void) | undefined;
      if (target.kind === "device") {
        let active = true;
        let timer: ReturnType<typeof setTimeout> | null = null;
        const pollLoop = async () => {
          if (!active) return;
          try {
            const events = await pollDeviceLspEvents(target.deviceId, target.root, language, 32);
            for (const ev of events) dispatchLspEvent(targetKey, ev);
            timer = setTimeout(pollLoop, events.length > 0 ? 150 : 450);
          } catch {
            timer = setTimeout(pollLoop, 1500);
          }
        };
        timer = setTimeout(pollLoop, 200);
        stopPolling = () => {
          active = false;
          if (timer) clearTimeout(timer);
          if (flushTimer) clearTimeout(flushTimer);
        };
      }

      const entry: ManagedClientEntry = {
        target,
        targetKey,
        language,
        client,
        handlers,
        onOpenFile,
        stopPolling,
      };
      entryRef.current = entry;
      clients.set(key, entry);
      client.connect(transport);
      return client;
    } catch {
      return null;
    } finally {
      pendingClients.delete(key);
    }
  })();

  pendingClients.set(key, task);
  return task;
}

export function createLspFileExtension(
  client: LSPClient,
  root: string,
  relative: string,
  languageId: string,
): Extension {
  return client.plugin(filePathToUri(root, relative), languageId);
}

export async function restartLspClient(
  target: ProjectTarget,
  language: LspLanguage,
  onOpenFile?: (file: OpenFileTarget) => void,
): Promise<LSPClient | null> {
  const key = lspStatusKey(projectTargetKey(target), language);
  const existing = clients.get(key);
  if (existing) {
    existing.stopPolling?.();
    try {
      existing.client.disconnect();
    } catch {}
    clients.delete(key);
  }
  await lspStop(target, language).catch(() => undefined);
  return acquireLspClient(target, language, onOpenFile);
}
