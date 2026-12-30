import { create } from "zustand";
import {
  forgetLocalServerTerminal,
  reportLocalServers,
  type LocalServerEntry,
} from "@/features/browser";
import { useTerminalLive } from "./terminal_live";

export interface DetectedTerminalPort {
  origin: string;
  host: string;
  port: number;
  terminalId: string;
  label?: string;
  detectedAt: number;
}

interface TerminalPortsState {
  byTerminal: Record<string, DetectedTerminalPort[]>;
}

export const useTerminalPorts = create<TerminalPortsState>(() => ({
  byTerminal: {},
}));

// Strip CSI, OSC and single-character ANSI sequences so colored dev server banners parse cleanly.
const ANSI_ESCAPE =
  // eslint-disable-next-line no-control-regex
  /\x1b(?:\][^\x07\x1b]*(?:\x07|\x1b\\)|\[[0-9;?]*[ -/]*[@-~]|[@-Z\\-_])/g;

const LOCAL_ORIGIN_PATTERN =
  /\b(https?):\/\/(localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0):([1-9][0-9]{0,4})(?=[/?#\s"'`)\]>]|$)/gi;

const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]", "::1", "0.0.0.0"]);

export function stripAnsi(text: string): string {
  return text.replace(ANSI_ESCAPE, "");
}

/** Validates and normalizes an HTTP(S) loopback URL (mapping 0.0.0.0 to localhost). */
export function isLocalServerUrl(raw: string): string | null {
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password) return null;
    const hostname = parsed.hostname.toLowerCase();
    if (!LOCAL_HOSTS.has(hostname)) return null;
    if (hostname === "0.0.0.0") parsed.hostname = "localhost";
    return parsed.href;
  } catch {
    return null;
  }
}

export function parseLocalOrigin(
  raw: string,
): { origin: string; host: string; port: number } | null {
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password) return null;
    const rawHost = parsed.hostname.toLowerCase();
    if (!LOCAL_HOSTS.has(rawHost)) return null;
    const port = Number(parsed.port);
    if (!Number.isInteger(port) || port < 1024 || port > 65535) return null;
    const host = rawHost === "0.0.0.0" ? "localhost" : rawHost === "::1" ? "[::1]" : rawHost;
    return {
      origin: `${parsed.protocol}//${host}:${port}`,
      host,
      port,
    };
  } catch {
    return null;
  }
}

export function extractLocalOrigins(
  chunk: string,
): { origin: string; host: string; port: number }[] {
  const clean = stripAnsi(chunk);
  if (!clean.includes("://")) return [];
  const found = new Map<string, { origin: string; host: string; port: number }>();
  LOCAL_ORIGIN_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = LOCAL_ORIGIN_PATTERN.exec(clean)) !== null) {
    const scheme = match[1]!.toLowerCase();
    const rawHost = match[2]!.toLowerCase();
    const port = Number(match[3]);
    if (!Number.isInteger(port) || port < 1024 || port > 65535) continue;
    const host = rawHost === "0.0.0.0" ? "localhost" : rawHost;
    const origin = `${scheme}://${host}:${port}`;
    if (!found.has(origin)) found.set(origin, { origin, host, port });
  }
  return Array.from(found.values());
}

function terminalLabelOf(terminalId: string, fallback?: string): string | undefined {
  const live = useTerminalLive.getState().byId[terminalId];
  return live?.customLabel || live?.title || fallback || undefined;
}

function publishToBrowser(terminalId: string, list: readonly DetectedTerminalPort[]) {
  const entries: LocalServerEntry[] = list.map((item) => ({
    origin: item.origin,
    host: item.host,
    port: item.port,
    terminalId: item.terminalId,
    label: item.label,
    detectedAt: item.detectedAt,
  }));
  reportLocalServers(terminalId, entries);
}

/** Passively detects local development server origins from live terminal output. */
export function scanTerminalOutputForPorts(terminalId: string, chunk: string): void {
  const detected = extractLocalOrigins(chunk);
  if (!detected.length) return;
  const label = terminalLabelOf(terminalId);
  const now = Date.now();
  let updated: DetectedTerminalPort[] | null = null;
  useTerminalPorts.setState((state) => {
    const current = state.byTerminal[terminalId] ?? [];
    const byOrigin = new Map(current.map((entry) => [entry.origin, entry]));
    let changed = false;
    for (const item of detected) {
      const existing = byOrigin.get(item.origin);
      if (!existing) {
        byOrigin.set(item.origin, {
          ...item,
          terminalId,
          label,
          detectedAt: now,
        });
        changed = true;
      } else if (label && existing.label !== label) {
        byOrigin.set(item.origin, { ...existing, label });
        changed = true;
      }
    }
    if (!changed) return state;
    updated = Array.from(byOrigin.values()).sort((a, b) => a.port - b.port);
    return { byTerminal: { ...state.byTerminal, [terminalId]: updated } };
  });
  if (updated) publishToBrowser(terminalId, updated);
}

/** Reconciles ports reported by native `project_terminal_ports` for one terminal. */
export function syncTerminalPortsFromHost(
  terminalId: string,
  origins: readonly string[],
  fallbackLabel?: string,
): void {
  const label = terminalLabelOf(terminalId, fallbackLabel);
  const now = Date.now();
  let updated: DetectedTerminalPort[] | null = null;
  useTerminalPorts.setState((state) => {
    const existing = state.byTerminal[terminalId] ?? [];
    const byOrigin = new Map(existing.map((entry) => [entry.origin, entry]));
    let changed = false;
    for (const raw of origins) {
      const parsed = parseLocalOrigin(raw);
      if (!parsed) continue;
      const prev = byOrigin.get(parsed.origin);
      if (!prev) {
        byOrigin.set(parsed.origin, {
          ...parsed,
          terminalId,
          label,
          detectedAt: now,
        });
        changed = true;
      } else if (label && prev.label !== label) {
        byOrigin.set(parsed.origin, { ...prev, label });
        changed = true;
      }
    }
    if (!changed) return state;
    updated = Array.from(byOrigin.values()).sort((a, b) => a.port - b.port);
    return { byTerminal: { ...state.byTerminal, [terminalId]: updated } };
  });
  if (updated) publishToBrowser(terminalId, updated);
}

export function forgetTerminalPorts(terminalId: string): void {
  useTerminalPorts.setState((state) => {
    if (!(terminalId in state.byTerminal)) return state;
    const { [terminalId]: _gone, ...rest } = state.byTerminal;
    return { byTerminal: rest };
  });
  forgetLocalServerTerminal(terminalId);
}
