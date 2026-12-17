// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  TERMINAL_CLOSED_EVENT,
  TERMINAL_OUTPUT_EVENT,
  TERMINAL_STATE_EVENT,
  type TerminalOutputChunk,
  type TerminalState,
} from "./terminal_api";
import { forgetTerminalState, receiveTerminalState } from "./terminal_live";

const MAX_BUFFER_CHARS = 200_000;

const buffers = new Map<string, string>();
type Writer = (data: string, reset: boolean) => void;
const writers = new Map<string, Set<Writer>>();
const openSessions = new Set<string>();
const closedListeners = new Set<(id: string) => void>();
let listening: Promise<void> | undefined;

export function receiveTerminalOutput(chunks: TerminalOutputChunk[]): void {
  for (const { id, data, reset = false } of chunks) {
    // Herdr and mode shells always replay a fresh, owner-checked frame from
    // the host. Only legacy terminal views use a local replay buffer.
    if (!id.startsWith("tui-") && !id.startsWith("mode-terminal-")) {
      const next = (reset ? "" : (buffers.get(id) ?? "")) + data;
      buffers.set(
        id,
        next.length > MAX_BUFFER_CHARS ? next.slice(next.length - MAX_BUFFER_CHARS) : next,
      );
    }
    writers.get(id)?.forEach((write) => write(data, reset));
  }
}

export function onTerminalClosed(listener: (id: string) => void) {
  closedListeners.add(listener);
  return () => {
    closedListeners.delete(listener);
  };
}

export function receiveTerminalClosed(id: string): void {
  for (const listener of closedListeners) listener(id);
  if (id.startsWith("tui-")) {
    clearTerminalSessionState(id);
    return;
  }
  if (id.startsWith("mode-terminal-")) forgetTerminalState(id);
  if (!openSessions.has(id)) return;
  openSessions.delete(id);
  receiveTerminalOutput([{ id, data: "\r\n[The shell ended]\r\n" }]);
}

async function installListeners() {
  const webview = getCurrentWebview();
  const results = await Promise.allSettled([
    webview.listen<TerminalOutputChunk[]>(TERMINAL_OUTPUT_EVENT, ({ payload }) =>
      receiveTerminalOutput(payload),
    ),
    webview.listen<{ id: string }>(TERMINAL_CLOSED_EVENT, ({ payload }) =>
      receiveTerminalClosed(payload.id),
    ),
    webview.listen<TerminalState>(TERMINAL_STATE_EVENT, ({ payload }) =>
      receiveTerminalState(payload),
    ),
  ]);
  const failed = results.find((entry) => entry.status === "rejected");
  if (!failed) return;
  for (const entry of results) if (entry.status === "fulfilled") entry.value();
  throw failed.reason;
}

// An attach emits its initial frame before resolving. All concurrent viewers
// must wait for Tauri to acknowledge the listeners before asking for replay.
export function ensureTerminalOutputListener(): Promise<void> {
  return (listening ??= installListeners().catch((reason: unknown) => {
    listening = undefined;
    throw reason;
  }));
}

export function terminalBacklog(id: string): string {
  return buffers.get(id) ?? "";
}

export function clearTerminalSessionState(id: string): void {
  buffers.delete(id);
  writers.delete(id);
  openSessions.delete(id);
  forgetTerminalState(id);
}

export function subscribeTerminalOutput(id: string, writer: Writer) {
  const group = writers.get(id) ?? new Set<Writer>();
  group.add(writer);
  writers.set(id, group);
  return () => {
    group.delete(writer);
    if (!group.size && group === writers.get(id)) {
      writers.delete(id);
      if (id.startsWith("tui-")) markTerminalClosed(id);
    }
  };
}

export function markTerminalOpened(id: string): void {
  openSessions.add(id);
}

export function markTerminalClosed(id: string): void {
  openSessions.delete(id);
}

export function hasTerminalSession(id: string): boolean {
  return openSessions.has(id);
}
