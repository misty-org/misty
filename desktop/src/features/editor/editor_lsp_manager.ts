import { listen } from "@tauri-apps/api/event";
import type { Extension } from "@codemirror/state";
import type { LSPClient } from "@codemirror/lsp-client";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { LspConnection } from "./editor_lsp_client";
import {
  CONNECTION_LOST,
  onDeviceLspEvent,
  sendDeviceLspInstall,
  sendDeviceLspMessages,
  sendDeviceLspStart,
  sendDeviceLspStatus,
  sendDeviceLspStop,
} from "./remote_project_transport";
import type { ProjectTarget } from "./project_access";
import { isProjectLspTrusted } from "./editor_lsp_trust";
import {
  clearLanguageDiagnostics,
  lspStatusKey,
  setLspServerStatus,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import {
  filePathToUri,
  projectTargetKey,
  type EditorLspPayload,
  type LspEvent,
  type LspInstallResult,
  type LspLanguage,
  type LspServerStatus,
} from "@misty/work/project/editor_lsp_types";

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
  // The computer with the project checks this too, and remembers it there.
  const allow = isProjectLspTrusted(projectTargetKey(target));
  const status =
    target.kind === "device"
      ? await sendDeviceLspStart(target.deviceId, target.root, language, allow)
      : await invoke<LspServerStatus>("editor_lsp_start", { target, language, allow });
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
  const allow = isProjectLspTrusted(projectTargetKey(target));
  if (target.kind === "device") {
    return sendDeviceLspInstall(target.deviceId, target.root, language, allow);
  }
  return invoke<LspInstallResult>("editor_lsp_install", { target, language, allow });
}

interface Connected extends LspConnection {
  target: ProjectTarget;
  language: LspLanguage;
  /** Whether the server knows this page. It has to be told again after it ended. */
  live: boolean;
}

const connections = new Map<string, Connected>();
const pending = new Map<string, Promise<LSPClient | null>>();
let listening: Promise<void> | null = null;

function begin(key: string, connection: Connected): void {
  connection.live = true;
  connection.connect();
  // A server that never got going leaves the button to start it again.
  connection.client.initializing.catch(() => {
    if (connections.get(key) !== connection || !connection.live) return;
    connection.live = false;
    const status = useEditorDiagnosticsStore.getState().statuses.get(key);
    if (status)
      setLspServerStatus(projectTargetKey(connection.target), { ...status, state: "crashed" });
  });
}

function onLspEvent(targetKey: string, event: LspEvent): void {
  const key = lspStatusKey(targetKey, event.language);
  const connection = connections.get(key);
  if (event.kind === "message") {
    connection?.receive(event.payload);
    return;
  }
  const { state, detail, language } = event;
  const previous = useEditorDiagnosticsStore.getState().statuses.get(key);
  setLspServerStatus(targetKey, {
    language,
    state,
    binary: previous?.binary ?? null,
    installHint: previous?.installHint ?? null,
    canInstall: previous?.canInstall ?? false,
    detail,
  });
  if (state === "crashed" || state === "restarting") clearLanguageDiagnostics(targetKey, language);
  if (!connection) return;
  // A server that rests or restarts keeps its open files, and goes on by itself.
  if (state === "crashed" || (state === "stopped" && detail === CONNECTION_LOST))
    connection.live = false;
  // Another window started it again.
  else if (state === "running" && !connection.live && !pending.has(key)) begin(key, connection);
}

function listenToServers(): Promise<void> {
  if (!hasTauriInternals()) return Promise.resolve();
  if (!listening) {
    onDeviceLspEvent(onLspEvent);
    window.addEventListener("pagehide", () => {
      for (const connection of connections.values()) if (connection.live) connection.leave();
    });
    listening = listen<EditorLspPayload>(EDITOR_LSP_EVENT, ({ payload }) => {
      onLspEvent(payload.targetKey, payload.event);
    })
      .then(() => undefined)
      .catch(() => {
        listening = null;
      });
  }
  return listening;
}

/** Messages to another computer go together, since each trip there takes a while. */
const DEVICE_WAIT_MS = 60;

async function connect(target: ProjectTarget, language: LspLanguage, key: string) {
  await listenToServers();
  const status = await lspStart(target, language);
  if (status.state === "missing" || status.state === "crashed") return null;
  let connection = connections.get(key);
  if (!connection) {
    // Only here: the client library stays out of what the app loads at the start.
    const { createLspConnection } = await import("./editor_lsp_client");
    connection = {
      target,
      language,
      live: false,
      ...createLspConnection({
        root: target.root,
        targetKey: projectTargetKey(target),
        waitMs: target.kind === "device" ? DEVICE_WAIT_MS : 0,
        deliver: async (messages) => {
          if (target.kind === "device")
            await sendDeviceLspMessages(target.deviceId, target.root, language, messages);
          else for (const message of messages) await lspSend(target, language, message);
        },
      }),
    };
    connections.set(key, connection);
  }
  begin(key, connection);
  return connection.client;
}

/** The client for a project's language server, which is started when it isn't running. */
export function acquireLspClient(
  target: ProjectTarget,
  language: LspLanguage,
): Promise<LSPClient | null> {
  if (!hasTauriInternals()) return Promise.resolve(null);
  const key = lspStatusKey(projectTargetKey(target), language);
  const existing = connections.get(key);
  if (existing?.live) return Promise.resolve(existing.client);
  const already = pending.get(key);
  if (already) return already;
  const task = connect(target, language, key)
    .catch(() => null)
    .finally(() => pending.delete(key));
  pending.set(key, task);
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
): Promise<LSPClient | null> {
  const key = lspStatusKey(projectTargetKey(target), language);
  await pending.get(key);
  await lspStop(target, language).catch(() => undefined);
  const connection = connections.get(key);
  if (connection) connection.live = false;
  return acquireLspClient(target, language);
}
