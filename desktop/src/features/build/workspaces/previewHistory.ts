import { useCallback, useReducer, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { WorkspaceEntry } from "@misty-ui/desktop";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { readResourceSessions } from "@features/agents";
import { readInspectorInventory, validTerminalOrigin } from "./inspectorPorts";
import { sessionIds, sessionKey } from "./workspaceSessions";
import { digest, scopeKeys } from "./workspaceRecoveryHelpers";

interface Tab {
  owner: string;
  modeScope: string;
  folder: string;
  origin: string;
  id: string;
}
export interface Preview extends Tab {
  terminalId: string;
  restoreSession?: string;
  paused?: false;
}
export interface PausedPreview extends Tab {
  paused: true;
  terminalHash: string;
}
export interface PreviewTabs {
  owner: string;
  active: string;
  pages: (Preview | PausedPreview)[];
}

type SavedPage = { origin: string; terminalHash: string };
type SavedTabs = { active: number; pages: SavedPage[] };
const TAB_LIMIT = 16;
function validTerminal(id: string) {
  return /^mode-terminal-(?!scratch-)[a-zA-Z0-9_-]{1,146}$/.test(id);
}

export function normalizePreviewHistory(value: unknown): SavedTabs | undefined {
  if (!value || typeof value !== "object") return;
  const { pages, active } = value as Partial<SavedTabs>;
  if (!Array.isArray(pages)) return;
  const normalized: SavedPage[] = [];
  let selected = 0;
  for (const [i, item] of pages.slice(0, TAB_LIMIT).entries()) {
    if (
      !item ||
      !validTerminalOrigin(item.origin) ||
      typeof item.terminalHash !== "string" ||
      !/^[a-f0-9]{64}$/.test(item.terminalHash)
    )
      continue;
    if (
      normalized.some(
        (page) => page.origin === item.origin && page.terminalHash === item.terminalHash,
      )
    )
      continue;
    if (i === active) selected = normalized.length;
    normalized.push({ origin: item.origin, terminalHash: item.terminalHash });
  }
  if (normalized.length) return { active: selected, pages: normalized };
}

const history = createDeviceSettingMap<SavedTabs>({
  scope: "shell.preview-tabs.v1",
  limit: 64,
  normalize: normalizePreviewHistory,
});
const terminalKey = (key: string, id: string) => digest(JSON.stringify([key, id]));
// A close or selection change can overtake asynchronous hashing. Only the
// newest write for that view may commit, including after it leaves the screen.
const pending = new Map<string, symbol>();
function save(key: string, tabs?: PreviewTabs) {
  const ticket = Symbol();
  pending.set(key, ticket);
  if (!tabs) {
    pending.delete(key);
    history.set(key, undefined);
    return;
  }
  const pages = tabs.pages.filter(
    (page) => validTerminalOrigin(page.origin) && (page.paused || validTerminal(page.terminalId)),
  );
  const active = pages.find((page) => page.id === tabs.active);
  const saved = pages.slice(0, TAB_LIMIT);
  if (active && !saved.includes(active)) saved[TAB_LIMIT - 1] = active;
  // Keep only the loopback origin and a view-bound identity. Native ids,
  // URLs with paths, all navigation history, loading, credentials and form
  // state are deliberately excluded from browser recovery.
  void Promise.all(
    saved.map(async (page) => ({
      origin: page.origin,
      terminalHash: page.paused ? page.terminalHash : await terminalKey(key, page.terminalId),
    })),
  )
    .then((result) => {
      if (pending.get(key) !== ticket) return;
      history.set(
        key,
        normalizePreviewHistory({
          active: saved.findIndex((page) => page.id === active?.id),
          pages: result,
        }),
      );
    })
    .catch(() => undefined)
    .finally(() => {
      if (pending.get(key) === ticket) pending.delete(key);
    });
}

export function usePreviewHistory(
  owner: string,
  account: string | undefined,
  scope: string,
  workspaceId: string,
  viewId: string | undefined,
  root: string | undefined,
  request: PreviewTabs | undefined,
) {
  const [storage, setStorage] = useState<{ owner: string; account: string; key: string }>();
  useEffect(() => {
    if (!account || !viewId || !root) return;
    let current = true;
    void scopeKeys({ scope, workspaceId, account, viewId, root }).then((keys) => {
      if (!current || !keys) return;
      // Asked again each time the chat is shown. The same answer must not draw the whole chat again.
      setStorage((known) =>
        known?.owner === owner && known.account === account && known.key === keys.view
          ? known
          : { owner, account, key: keys.view },
      );
    });
    return () => {
      current = false;
    };
  }, [owner, account, scope, workspaceId, viewId, root]);
  const key = storage?.owner === owner && storage.account === account ? storage.key : undefined;
  // An optimistic open is not restorable until the native host accepts the page.
  const accepted = useRef(new WeakSet<Preview>());
  const [revision, changed] = useReducer((v: number) => v + 1, 0);
  const publish = useCallback((page: Preview) => {
    accepted.current.add(page);
    changed();
  }, []);
  const previous = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    if (key && request?.owner === owner) {
      const pages = request.pages.filter((page) => page.paused || accepted.current.has(page));
      if (!pages.length) return;
      previous.current = key;
      save(key, { ...request, pages });
    } else {
      if (key && !request && previous.current === key) save(key);
      previous.current = undefined;
    }
  }, [key, owner, request, revision]);
  const saved = history.useEntry(key);
  if (!key || !root || !saved || request) return { publish };
  return {
    publish,
    saved: {
      count: saved.pages.length,
      origin: saved.pages[saved.active].origin,
      restore(): PreviewTabs {
        const pages = saved.pages.map(({ origin, terminalHash }): PausedPreview => ({
          owner,
          origin,
          terminalHash,
          folder: root,
          modeScope: scope,
          id: "preview-" + crypto.randomUUID(),
          paused: true,
        }));
        return { owner, pages, active: pages[saved.active].id };
      },
      forget: () => save(key),
    },
  };
}

export interface RecoveryContext {
  account: string;
  entries: readonly WorkspaceEntry[];
}

export async function verifyPreview(
  tab: PausedPreview,
  workspaceId: string,
  viewId: string,
  { entries, account }: RecoveryContext,
  current: () => boolean,
) {
  const { modeScope: scope, folder: root, origin, terminalHash } = tab;
  if (
    !current() ||
    !validTerminalOrigin(origin) ||
    !entries.some((entry) => entry.id === workspaceId && !entry.archived)
  )
    return;
  const key = await scopeKeys({ scope, workspaceId, viewId, root, account });
  if (!key || !current()) return;
  const sessions = await readResourceSessions(scope);
  if (!current()) return;
  const matches = await Promise.all(
    sessions
      .filter((row) => row.folder === root && validTerminal(row.id))
      .map(async (row) =>
        (await terminalKey(key.view, row.id)) === terminalHash ? row.id : undefined,
      ),
  );
  const id = matches.find(Boolean);
  if (!id || !current()) return;
  // Recheck the exact id. Never attach another server just because localhost
  // has recycled the same port after restart.
  const live = await readInspectorInventory(scope, entries, true, current, id);
  if (
    !current() ||
    !live.previews.get(id)?.has(origin) ||
    !live.sessions.some((row) => row.id === id && row.folder === root)
  )
    return;
  if (
    entries.some(
      (entry) => entry.id !== workspaceId && sessionIds(sessionKey(scope, entry.id)).includes(id),
    )
  )
    return;
  return id;
}
