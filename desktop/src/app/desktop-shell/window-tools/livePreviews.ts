import { invoke } from "@tauri-apps/api/core";
import { readResourceSessions } from "@features/agents";
import type { PreviewTarget } from "@features/agents/work/previewTarget";

/** A dev server that a terminal of the open workspace says it runs. */
export interface LivePreview {
  url: string;
  terminalId: string;
  terminal: string;
}

const LOCAL_ORIGIN = /^https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]):([1-9]\d{3,4})$/;

export function isLocalOrigin(origin: string): boolean {
  const port = Number(LOCAL_ORIGIN.exec(origin)?.[1]);
  return port >= 1024 && port <= 65535;
}

/** The dev servers running in the terminals of this workspace's folder. Misty opens a preview of no other. */
export async function livePreviews(target: PreviewTarget): Promise<LivePreview[]> {
  const terminals = (await readResourceSessions(target.scope)).filter(
    ({ id, folder }) => folder === target.root && !id.startsWith("mode-terminal-scratch-"),
  );
  if (!terminals.length) return [];
  const reports = await invoke<unknown>("project_terminal_ports", {
    modeScope: target.scope,
    device: false,
    terminalIds: terminals.map(({ id }) => id),
  });
  const rows = Array.isArray(reports) ? reports : [];
  return rows.flatMap((row: { terminalId?: unknown; origin?: unknown } | null) => {
    const terminal = terminals.find(({ id }) => id === row?.terminalId);
    const url = row?.origin;
    return terminal && typeof url === "string" && isLocalOrigin(url)
      ? [{ url, terminalId: terminal.id, terminal: terminal.label }]
      : [];
  });
}

/** The running server an address means. `localhost` and `127.0.0.1` on one port are the same server. */
export const previewAt = (previews: readonly LivePreview[], origin: string) =>
  previews.find((preview) => preview.url === origin) ??
  previews.find((preview) => new URL(preview.url).port === new URL(origin).port);
