import { useCallback, useMemo, type SetStateAction } from "react";
import { create } from "zustand";
import { useShallow } from "zustand/react/shallow";
import {
  normalizeDraftTargetKind,
  type DraftTargetKind,
  type SyncedDraft,
} from "@misty/agent-kit/conversation/draftsApi";
import { readAPIAccountId } from "@api/client/session";
import { accountGlobalKey, createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface StoredDraftEntry {
  draftKey: string;
  targetKind: DraftTargetKind;
  targetId: string;
  scope: string;
  workspaceId: string;
  target: string;
  text: string;
  title: string;
  folderLabel: string;
  updatedAt: number;
  deviceId: string;
  route?: string;
  fromRemote?: boolean;
  dirty?: boolean;
}

export interface AccountDraftBag {
  drafts: Record<string, StoredDraftEntry>;
  tombstones: Record<string, number>;
  syncedKeys: string[];
}

export interface DraftIdentity {
  accountId: string;
  draftKey: string;
  targetKind: DraftTargetKind;
  targetId: string;
  normalizedScope: string;
}

export interface DraftMetadata {
  title?: string;
  folderLabel?: string;
  route?: string;
}

type DraftMetadataResolver = (input: {
  accountId: string;
  scope: string;
  workspaceId: string;
  target: string;
  targetKind: DraftTargetKind;
  targetId: string;
}) => DraftMetadata;

type DraftChangeEvent = {
  accountId: string;
  draftKey: string;
  kind: "upsert" | "delete";
};

const MAX_STORED_DRAFTS = 200;
const MAX_TOMBSTONES = 400;
const MAX_DRAFT_KEY_LEN = 256;
const ACTIVE_TYPING_GRACE_MS = 5_000;
const NATIVE_PERSIST_DEBOUNCE_MS = 1_000;
const LOCAL_PERSIST_DEBOUNCE_MS = 300;
const LOCAL_STORAGE_PREFIX = "misty.session-drafts.v1:";
const BROADCAST_CHANNEL = "misty:session-drafts";

const EMPTY_BAG: AccountDraftBag = { drafts: {}, tombstones: {}, syncedKeys: [] };
const EMPTY_LIST: StoredDraftEntry[] = [];

const lastTypedByKey = new Map<string, number>();
const changeListeners = new Set<(event: DraftChangeEvent) => void>();
const localPersistTimers = new Map<string, ReturnType<typeof setTimeout>>();
const nativePersistTimers = new Map<string, ReturnType<typeof setTimeout>>();
const initialLocalBagCache = new Map<string, AccountDraftBag>();

interface DraftsDialogState {
  open: boolean;
  setOpen(open: boolean): void;
}

export const useDraftsDialogStore = create<DraftsDialogState>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function openDraftsDialog(): void {
  useDraftsDialogStore.getState().setOpen(true);
}

export function closeDraftsDialog(): void {
  useDraftsDialogStore.getState().setOpen(false);
}

let metadataResolver: DraftMetadataResolver | null = null;
let currentDeviceId = "";
let fallbackAccountIdResolver: (() => string) | null = null;
let draftBroadcast: BroadcastChannel | null = null;
let broadcastBound = false;

type NativeDraftSettingMap = ReturnType<typeof createDeviceSettingMap<AccountDraftBag>>;
let nativeStorage: NativeDraftSettingMap | null = null;

function ownProp<T>(record: Record<string, T>, key: string): T | undefined {
  return Object.prototype.hasOwnProperty.call(record, key) ? record[key] : undefined;
}

function clampKey(raw: string): string {
  if (raw.length <= MAX_DRAFT_KEY_LEN) return raw;
  // Deterministic FNV-1a suffix so overlong keys stay unique within the 256-char limit.
  let hash = 0x811c9dc5;
  for (let i = 0; i < raw.length; i++) {
    hash ^= raw.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  const suffix = `_${(hash >>> 0).toString(36)}`;
  return `${raw.slice(0, MAX_DRAFT_KEY_LEN - suffix.length)}${suffix}`;
}

function parseScopeTuple(scope: string): [string, string, string, string] | null {
  if (!scope.startsWith("[")) return null;
  try {
    const parsed: unknown = JSON.parse(scope);
    if (
      Array.isArray(parsed) &&
      parsed.length === 4 &&
      parsed.every((part) => typeof part === "string")
    ) {
      return parsed as [string, string, string, string];
    }
  } catch {
    // Plain scope string.
  }
  return null;
}

function activeAccountFallback(): string {
  const apiAccount = readAPIAccountId().trim();
  if (apiAccount) return apiAccount;
  const fallback = fallbackAccountIdResolver?.().trim() ?? "";
  return fallback || "local";
}

function parsePageWorkspace(workspaceId: string): { pageKind: string; account?: string } | null {
  if (!workspaceId.startsWith("page:")) return null;
  const parts = workspaceId.split(":");
  const pageKind = parts[1]?.trim() || "page";
  const account = parts.slice(2).join(":").trim() || undefined;
  return { pageKind, account };
}

/**
 * Maps `(scope, workspaceId, target)` to a stable account ID and canonical draft key that
 * survives window restarts (`windowId` changes) and matches across devices.
 */
export function resolveDraftIdentity(
  scope: string,
  workspaceId: string,
  target: string,
): DraftIdentity {
  const tuple = parseScopeTuple(scope);
  const pageInfo = parsePageWorkspace(workspaceId);
  const accountId =
    tuple?.[0]?.trim() ||
    "" ||
    (pageInfo?.account && pageInfo.account !== "local" ? pageInfo.account : "") ||
    activeAccountFallback();
  const normalizedScope = tuple ? accountGlobalKey(scope) : scope;

  if (scope === "bot") {
    const targetId = `${workspaceId}:${target}`;
    return {
      accountId,
      draftKey: clampKey(`bot:${targetId}`),
      targetKind: "bot",
      targetId: targetId.slice(0, MAX_DRAFT_KEY_LEN),
      normalizedScope,
    };
  }

  if (workspaceId === "shared") {
    return {
      accountId,
      draftKey: clampKey(`shared:${target}`),
      targetKind: "shared",
      targetId: target.slice(0, MAX_DRAFT_KEY_LEN),
      normalizedScope,
    };
  }

  if (pageInfo || scope === "page-agents" || scope === "global-page-agent") {
    const pageKind = pageInfo?.pageKind || (scope === "global-page-agent" ? "global" : "page");
    const targetId = `${pageKind}:${target}`;
    return {
      accountId,
      draftKey: clampKey(`page:${targetId}`),
      targetKind: "page",
      targetId: targetId.slice(0, MAX_DRAFT_KEY_LEN),
      normalizedScope,
    };
  }

  if (tuple && workspaceId === target) {
    return {
      accountId,
      draftKey: clampKey(`thread:${target}`),
      targetKind: "thread",
      targetId: target.slice(0, MAX_DRAFT_KEY_LEN),
      normalizedScope,
    };
  }

  const targetId = `${workspaceId}:${target}`;
  const draftKey = tuple
    ? clampKey(`workspace:${workspaceId}:${target}`)
    : clampKey(`workspace:${scope}:${workspaceId}:${target}`);

  return {
    accountId,
    draftKey,
    targetKind: "workspace",
    targetId: targetId.slice(0, MAX_DRAFT_KEY_LEN),
    normalizedScope,
  };
}

function normalizeEntry(raw: unknown): StoredDraftEntry | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const item = raw as Partial<StoredDraftEntry>;
  const draftKey = typeof item.draftKey === "string" ? item.draftKey.trim() : "";
  const text = typeof item.text === "string" ? item.text : "";
  if (!draftKey || !text.trim()) return null;
  const updatedAt =
    typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt) && item.updatedAt > 0
      ? item.updatedAt
      : Date.now();
  return {
    draftKey: draftKey.slice(0, MAX_DRAFT_KEY_LEN),
    targetKind: normalizeDraftTargetKind(item.targetKind),
    targetId: typeof item.targetId === "string" ? item.targetId.slice(0, MAX_DRAFT_KEY_LEN) : "",
    scope: typeof item.scope === "string" ? item.scope : "",
    workspaceId: typeof item.workspaceId === "string" ? item.workspaceId : "",
    target: typeof item.target === "string" ? item.target : "",
    text,
    title: typeof item.title === "string" ? item.title.slice(0, MAX_DRAFT_KEY_LEN) : "",
    folderLabel:
      typeof item.folderLabel === "string" ? item.folderLabel.slice(0, MAX_DRAFT_KEY_LEN) : "",
    updatedAt,
    deviceId: typeof item.deviceId === "string" ? item.deviceId.slice(0, 128) : "",
    ...(typeof item.route === "string" && item.route.startsWith("/") ? { route: item.route } : {}),
    ...(item.fromRemote === true ? { fromRemote: true } : {}),
    ...(item.dirty === true ? { dirty: true } : {}),
  };
}

function pruneBag(bag: AccountDraftBag, allowWhitespaceOnly = false): AccountDraftBag {
  const entries = Object.values(bag.drafts)
    .filter((entry) => (allowWhitespaceOnly ? entry.text.length > 0 : entry.text.trim().length > 0))
    .sort((a, b) => b.updatedAt - a.updatedAt || a.draftKey.localeCompare(b.draftKey))
    .slice(0, MAX_STORED_DRAFTS);
  const drafts: Record<string, StoredDraftEntry> = {};
  for (const entry of entries) drafts[entry.draftKey] = entry;

  const tombstonesEntries = Object.entries(bag.tombstones)
    .filter(([, at]) => typeof at === "number" && Number.isFinite(at) && at > 0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, MAX_TOMBSTONES);
  const tombstones: Record<string, number> = Object.fromEntries(tombstonesEntries);

  const syncedSet = new Set<string>();
  for (const key of bag.syncedKeys) {
    if (typeof key === "string" && key && (ownProp(drafts, key) || ownProp(tombstones, key))) {
      syncedSet.add(key);
    }
  }
  return { drafts, tombstones, syncedKeys: [...syncedSet] };
}

function normalizeBag(raw: unknown): AccountDraftBag {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return EMPTY_BAG;
  const record = raw as Partial<AccountDraftBag>;
  const drafts: Record<string, StoredDraftEntry> = {};
  if (record.drafts && typeof record.drafts === "object" && !Array.isArray(record.drafts)) {
    for (const value of Object.values(record.drafts)) {
      const entry = normalizeEntry(value);
      if (entry) drafts[entry.draftKey] = entry;
    }
  }
  const tombstones: Record<string, number> = {};
  if (
    record.tombstones &&
    typeof record.tombstones === "object" &&
    !Array.isArray(record.tombstones)
  ) {
    for (const [key, value] of Object.entries(record.tombstones)) {
      if (key && typeof value === "number" && Number.isFinite(value) && value > 0) {
        tombstones[key] = value;
      }
    }
  }
  const syncedKeys = Array.isArray(record.syncedKeys)
    ? record.syncedKeys.filter((item): item is string => typeof item === "string" && Boolean(item))
    : [];
  return pruneBag({ drafts, tombstones, syncedKeys });
}

function readLocalBag(accountId: string): AccountDraftBag {
  if (typeof window === "undefined") return EMPTY_BAG;
  try {
    const raw = window.localStorage.getItem(`${LOCAL_STORAGE_PREFIX}${accountId}`);
    if (!raw) return EMPTY_BAG;
    return normalizeBag(JSON.parse(raw));
  } catch {
    return EMPTY_BAG;
  }
}

/** Referentially stable initial read for Zustand selectors before an account is loaded in memory. */
function readCachedLocalBag(accountId: string): AccountDraftBag {
  const cached = initialLocalBagCache.get(accountId);
  if (cached) return cached;
  const loaded = readLocalBag(accountId);
  initialLocalBagCache.set(accountId, loaded);
  return loaded;
}

function writeLocalBag(accountId: string, bag: AccountDraftBag): void {
  clearTimeout(localPersistTimers.get(accountId));
  localPersistTimers.delete(accountId);
  const persistable = pruneBag(bag, false);
  initialLocalBagCache.set(accountId, persistable);
  if (typeof window === "undefined") return;
  try {
    const key = `${LOCAL_STORAGE_PREFIX}${accountId}`;
    if (
      Object.keys(persistable.drafts).length === 0 &&
      Object.keys(persistable.tombstones).length === 0 &&
      persistable.syncedKeys.length === 0
    ) {
      window.localStorage.removeItem(key);
    } else {
      window.localStorage.setItem(key, JSON.stringify(persistable));
    }
  } catch {
    // Storage quota or private browsing; keep in-memory store intact.
  }
}

/** Saves and tells the other windows once the typing pauses, so no key waits for the disk. */
function scheduleLocalPersist(accountId: string): void {
  clearTimeout(localPersistTimers.get(accountId));
  localPersistTimers.set(
    accountId,
    setTimeout(() => persistLocalNow(accountId), LOCAL_PERSIST_DEBOUNCE_MS),
  );
}

function persistLocalNow(accountId: string): void {
  writeLocalBag(accountId, useDraftsStore.getState().byAccount[accountId] ?? EMPTY_BAG);
  announceLocalChange(accountId);
}

function getNativeStorage(): NativeDraftSettingMap | null {
  if (!hasTauriInternals()) return null;
  if (!nativeStorage) {
    nativeStorage = createDeviceSettingMap<AccountDraftBag>({
      scope: "shell.session-drafts.v1",
      normalize: (stored) => normalizeBag(stored),
      limit: 32,
    });
  }
  return nativeStorage;
}

function scheduleNativePersist(accountId: string, immediate = false): void {
  const storage = getNativeStorage();
  if (!storage) return;
  const existing = nativePersistTimers.get(accountId);
  if (existing !== undefined) {
    clearTimeout(existing);
    nativePersistTimers.delete(accountId);
  }
  const write = () => {
    nativePersistTimers.delete(accountId);
    const bag = pruneBag(useDraftsStore.getState().byAccount[accountId] ?? EMPTY_BAG, false);
    storage.set(accountId, bag);
  };
  if (immediate) {
    write();
    return;
  }
  nativePersistTimers.set(accountId, setTimeout(write, NATIVE_PERSIST_DEBOUNCE_MS));
}

/** Saves what still waits to be saved immediately (e.g. on app unload). */
export function flushNativeDraftsPersist(): void {
  for (const accountId of [...localPersistTimers.keys()]) persistLocalNow(accountId);
  const storage = getNativeStorage();
  if (!storage) return;
  for (const [accountId, timer] of nativePersistTimers) {
    clearTimeout(timer);
    nativePersistTimers.delete(accountId);
    const bag = pruneBag(useDraftsStore.getState().byAccount[accountId] ?? EMPTY_BAG, false);
    storage.set(accountId, bag);
  }
}

function ensureBroadcast(): void {
  if (broadcastBound || typeof window === "undefined") return;
  broadcastBound = true;

  if (typeof BroadcastChannel !== "undefined") {
    try {
      draftBroadcast = new BroadcastChannel(BROADCAST_CHANNEL);
      draftBroadcast.onmessage = (event: MessageEvent<{ accountId?: string }>) => {
        const accountId = event.data?.accountId;
        if (typeof accountId === "string" && accountId) {
          mergeBagFromStorage(accountId, readLocalBag(accountId));
        }
      };
    } catch {
      draftBroadcast = null;
    }
  }

  window.addEventListener("storage", (event) => {
    if (!event.key?.startsWith(LOCAL_STORAGE_PREFIX)) return;
    const accountId = event.key.slice(LOCAL_STORAGE_PREFIX.length);
    if (accountId) {
      mergeBagFromStorage(accountId, readLocalBag(accountId));
    }
  });
}

function announceLocalChange(accountId: string): void {
  ensureBroadcast();
  try {
    draftBroadcast?.postMessage({ accountId });
  } catch {
    // Ignore channel errors on closed windows.
  }
}

function emitDraftChange(event: DraftChangeEvent): void {
  for (const listener of changeListeners) {
    try {
      listener(event);
    } catch {
      // Never break typing if a listener fails.
    }
  }
}

interface DraftsStoreState {
  byAccount: Record<string, AccountDraftBag>;
}

const useDraftsStore = create<DraftsStoreState>(() => ({ byAccount: {} }));

function ensureLoaded(accountId: string): AccountDraftBag {
  ensureBroadcast();
  const state = useDraftsStore.getState();
  const existing = ownProp(state.byAccount, accountId);
  if (existing) return existing;
  const loaded = readCachedLocalBag(accountId);
  useDraftsStore.setState((prev) =>
    ownProp(prev.byAccount, accountId)
      ? prev
      : { byAccount: { ...prev.byAccount, [accountId]: loaded } },
  );
  return loaded;
}

function mergeTwoBags(current: AccountDraftBag, incoming: AccountDraftBag): AccountDraftBag {
  const drafts: Record<string, StoredDraftEntry> = { ...current.drafts };
  const tombstones: Record<string, number> = { ...current.tombstones };
  const syncedSet = new Set<string>([...current.syncedKeys, ...incoming.syncedKeys]);

  for (const [key, deletedAt] of Object.entries(incoming.tombstones)) {
    const existingDeleted = ownProp(tombstones, key) ?? 0;
    if (deletedAt > existingDeleted) tombstones[key] = deletedAt;
    const local = ownProp(drafts, key);
    if (local && deletedAt >= local.updatedAt) {
      delete drafts[key];
    }
  }

  for (const [key, entry] of Object.entries(incoming.drafts)) {
    const tombstoneAt = ownProp(tombstones, key) ?? 0;
    if (tombstoneAt >= entry.updatedAt) continue;
    const local = ownProp(drafts, key);
    const typedAt = lastTypedByKey.get(key) ?? 0;
    if (local && Date.now() - typedAt < ACTIVE_TYPING_GRACE_MS) continue;
    if (!local || entry.updatedAt > local.updatedAt) {
      drafts[key] = entry;
      if (tombstoneAt > 0) delete tombstones[key];
    }
  }

  return pruneBag({ drafts, tombstones, syncedKeys: [...syncedSet] });
}

function mergeBagFromStorage(accountId: string, incoming: AccountDraftBag): void {
  const current =
    ownProp(useDraftsStore.getState().byAccount, accountId) ?? readCachedLocalBag(accountId);
  const merged = mergeTwoBags(current, incoming);
  if (JSON.stringify(merged) === JSON.stringify(current)) return;
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: merged },
  }));
  writeLocalBag(accountId, merged);
}

/** Hydrates drafts for `accountId` from localStorage and Tauri native storage (when available). */
export async function hydrateAccountDrafts(accountId: string): Promise<void> {
  if (!accountId) return;
  ensureLoaded(accountId);
  const storage = getNativeStorage();
  if (!storage) return;
  try {
    await storage.ready();
    const nativeBag = storage.get(accountId);
    if (nativeBag) mergeBagFromStorage(accountId, nativeBag);
  } catch {
    // Keep localStorage copy untouched if native storage is unavailable.
  }
}

export function registerDraftMetadataResolver(resolver: DraftMetadataResolver | null): void {
  metadataResolver = resolver;
}

export function registerDraftAccountResolver(resolver: (() => string) | null): void {
  fallbackAccountIdResolver = resolver;
}

export function setCurrentDraftDeviceId(deviceId: string | null | undefined): void {
  currentDeviceId = (deviceId ?? "").trim();
}

export function subscribeDraftChanges(listener: (event: DraftChangeEvent) => void): () => void {
  changeListeners.add(listener);
  return () => {
    changeListeners.delete(listener);
  };
}

export function getAccountDraftBag(accountId: string): AccountDraftBag {
  if (!accountId) return EMPTY_BAG;
  return ensureLoaded(accountId);
}

export function getAccountDrafts(accountId: string): StoredDraftEntry[] {
  const bag = getAccountDraftBag(accountId);
  const list = Object.values(bag.drafts).filter((entry) => entry.text.trim().length > 0);
  return list.sort((a, b) => b.updatedAt - a.updatedAt || a.draftKey.localeCompare(b.draftKey));
}

export function useAccountDrafts(accountId: string): StoredDraftEntry[] {
  const bag = useDraftsStore((state) => {
    if (!accountId) return EMPTY_BAG;
    return ownProp(state.byAccount, accountId) ?? readCachedLocalBag(accountId);
  });
  return useMemo(() => {
    const list = Object.values(bag.drafts).filter((entry) => entry.text.trim().length > 0);
    if (list.length === 0) return EMPTY_LIST;
    return list.sort((a, b) => b.updatedAt - a.updatedAt || a.draftKey.localeCompare(b.draftKey));
  }, [bag]);
}

/** What was typed but not sent in each chat, by chat, without the one that is open. */
export function useUnsentTexts(accountId: string, exceptId?: string): Record<string, string> {
  return useDraftsStore(
    useShallow((state) => {
      const texts: Record<string, string> = {};
      if (!accountId) return texts;
      const bag = ownProp(state.byAccount, accountId) ?? readCachedLocalBag(accountId);
      for (const { targetId, text } of Object.values(bag.drafts))
        if (targetId !== exceptId && text.trim()) texts[targetId] = text;
      return texts;
    }),
  );
}

function writeDraftValue(
  scope: string,
  workspaceId: string,
  target: string,
  updater: (before: string) => string,
): void {
  const identity = resolveDraftIdentity(scope, workspaceId, target);
  const { accountId, draftKey, targetKind, targetId, normalizedScope } = identity;
  const currentBag = ensureLoaded(accountId);
  const existing = ownProp(currentBag.drafts, draftKey);
  const before = existing?.text ?? "";
  const next = updater(before);
  if (next === before) return;

  const now = Date.now();
  lastTypedByKey.set(draftKey, now);

  if (next.length === 0) {
    // Clearing a draft removes it locally and tombstones it if it was ever synced.
    const { [draftKey]: _removed, ...restDrafts } = currentBag.drafts;
    const wasSynced = currentBag.syncedKeys.includes(draftKey);
    const nextTombstones = wasSynced
      ? { ...currentBag.tombstones, [draftKey]: now }
      : currentBag.tombstones;
    const nextBag: AccountDraftBag = {
      drafts: restDrafts,
      tombstones: nextTombstones,
      syncedKeys: currentBag.syncedKeys,
    };
    useDraftsStore.setState((prev) => ({
      byAccount: { ...prev.byAccount, [accountId]: nextBag },
    }));
    scheduleLocalPersist(accountId);
    scheduleNativePersist(accountId, false);
    emitDraftChange({ accountId, draftKey, kind: "delete" });
    return;
  }

  const hasContent = next.trim().length > 0;
  const needsMeta = hasContent && (!existing?.title || !existing?.folderLabel);
  const meta =
    needsMeta && metadataResolver
      ? metadataResolver({
          accountId,
          scope: normalizedScope,
          workspaceId,
          target,
          targetKind,
          targetId,
        })
      : {};

  const entry: StoredDraftEntry = {
    draftKey,
    targetKind,
    targetId,
    scope: normalizedScope,
    workspaceId,
    target,
    text: next,
    title: meta.title?.trim() || existing?.title || "",
    folderLabel: meta.folderLabel?.trim() || existing?.folderLabel || "",
    updatedAt: Math.max(now, (existing?.updatedAt ?? 0) + 1),
    deviceId: currentDeviceId || existing?.deviceId || "",
    ...(meta.route || existing?.route ? { route: meta.route ?? existing?.route } : {}),
    fromRemote: false,
    dirty: hasContent,
  };

  const hasOldTombstone = ownProp(currentBag.tombstones, draftKey) !== undefined;
  const wasSynced = currentBag.syncedKeys.includes(draftKey);
  let nextTombstones = currentBag.tombstones;
  if (!hasContent && wasSynced) {
    nextTombstones = { ...currentBag.tombstones, [draftKey]: now };
  } else if (hasOldTombstone) {
    const { [draftKey]: _oldTombstone, ...restTombstones } = currentBag.tombstones;
    nextTombstones = restTombstones;
  }
  const nextBag: AccountDraftBag = {
    drafts: { ...currentBag.drafts, [draftKey]: entry },
    tombstones: nextTombstones,
    syncedKeys: currentBag.syncedKeys,
  };
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  if (hasContent) {
    scheduleLocalPersist(accountId);
    scheduleNativePersist(accountId, false);
    emitDraftChange({ accountId, draftKey, kind: "upsert" });
  } else {
    scheduleLocalPersist(accountId);
    if (!wasSynced) return;
    scheduleNativePersist(accountId, false);
    emitDraftChange({ accountId, draftKey, kind: "delete" });
  }
}

/** Appends text to a chat's unsent draft without sending it. */
export function appendSessionDraft(
  scope: string,
  workspaceId: string,
  target: string,
  text: string,
): void {
  writeDraftValue(scope, workspaceId, target, (before) =>
    before.trim() ? `${before}\n\n${text}` : text,
  );
}

/** Updates a chat's unsent draft without following it, so what only writes isn't drawn at every key. */
export function useSetSessionDraft(scope: string, workspaceId: string, target: string) {
  return useCallback(
    (value: SetStateAction<string>) => {
      writeDraftValue(scope, workspaceId, target, (before) =>
        typeof value === "function" ? value(before) : value,
      );
    },
    [scope, workspaceId, target],
  );
}

/**
 * Reads and updates the persisted, synced unsent draft for one chat composer. What calls it is drawn
 * again at every key, so call it in the message box itself, never in the view that holds the chat.
 */
export function useSessionDraft(scope: string, workspaceId: string, target: string) {
  const { accountId, draftKey } = resolveDraftIdentity(scope, workspaceId, target);
  const draft = useDraftsStore((state) => {
    const bag = ownProp(state.byAccount, accountId) ?? readCachedLocalBag(accountId);
    return ownProp(bag.drafts, draftKey)?.text ?? "";
  });

  const setDraft = useSetSessionDraft(scope, workspaceId, target);

  return [draft, setDraft] as const;
}

/** Deletes a draft by its canonical key and returns the removed entry so callers can offer Undo. */
export function deleteDraftByKey(
  accountId: string,
  draftKey: string,
): StoredDraftEntry | undefined {
  const currentBag = ensureLoaded(accountId);
  const removed = ownProp(currentBag.drafts, draftKey);
  if (!removed) return undefined;
  const now = Date.now();
  const { [draftKey]: _gone, ...restDrafts } = currentBag.drafts;
  const nextBag = pruneBag({
    drafts: restDrafts,
    tombstones: { ...currentBag.tombstones, [draftKey]: now },
    syncedKeys: currentBag.syncedKeys,
  });
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  writeLocalBag(accountId, nextBag);
  scheduleNativePersist(accountId, true);
  announceLocalChange(accountId);
  emitDraftChange({ accountId, draftKey, kind: "delete" });
  return removed;
}

/** Restores a previously deleted draft (for Undo) and schedules server sync. */
export function restoreDraftEntry(accountId: string, entry: StoredDraftEntry): void {
  const currentBag = ensureLoaded(accountId);
  const now = Math.max(Date.now(), entry.updatedAt + 1);
  const { [entry.draftKey]: _cleared, ...restTombstones } = currentBag.tombstones;
  const restored: StoredDraftEntry = {
    ...entry,
    updatedAt: now,
    deviceId: currentDeviceId || entry.deviceId,
    fromRemote: false,
    dirty: true,
  };
  const nextBag = pruneBag({
    drafts: { ...currentBag.drafts, [entry.draftKey]: restored },
    tombstones: restTombstones,
    syncedKeys: currentBag.syncedKeys,
  });
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  writeLocalBag(accountId, nextBag);
  scheduleNativePersist(accountId, true);
  announceLocalChange(accountId);
  emitDraftChange({ accountId, draftKey: entry.draftKey, kind: "upsert" });
}

function targetFieldsFromRemote(remote: SyncedDraft): { workspaceId: string; target: string } {
  const kind = normalizeDraftTargetKind(remote.target_kind);
  const targetId = remote.target_id || "";
  if (kind === "thread") {
    const id = targetId || remote.draft_key.replace(/^thread:/, "");
    return { workspaceId: id, target: id };
  }
  if (kind === "shared") {
    const id = targetId || remote.draft_key.replace(/^shared:/, "");
    return { workspaceId: "shared", target: id };
  }
  if (kind === "bot" || kind === "workspace" || kind === "page") {
    const sep = targetId.indexOf(":");
    if (sep > 0) {
      return { workspaceId: targetId.slice(0, sep), target: targetId.slice(sep + 1) };
    }
  }
  return { workspaceId: "", target: targetId || remote.draft_key };
}

/**
 * Merges remote drafts pulled from `/v1/me/drafts` into local state using last-write-wins:
 * - Never clobbers a draft actively being typed locally.
 * - Respects local tombstones for deletes not yet pushed to the server.
 * - Preserves unredacted local text when `remoteUpdatedAt <= local.updatedAt`.
 * - Drops clean previously-synced local drafts that were deleted/sent on another device.
 */
export function mergeRemoteDrafts(
  accountId: string,
  remoteDrafts: readonly SyncedDraft[],
  localDeviceId: string | null | undefined,
): void {
  if (!accountId || accountId === "local") return;
  const currentBag = ensureLoaded(accountId);
  const now = Date.now();
  const device = (localDeviceId ?? currentDeviceId).trim();

  const drafts: Record<string, StoredDraftEntry> = { ...currentBag.drafts };
  const tombstones: Record<string, number> = { ...currentBag.tombstones };
  const previouslySynced = new Set(currentBag.syncedKeys);
  const nextSynced = new Set<string>();
  const remoteKeys = new Set<string>();

  for (const remote of remoteDrafts) {
    const key = remote.draft_key?.trim();
    if (!key || !remote.body?.trim()) continue;
    remoteKeys.add(key);

    const remoteAt = Date.parse(remote.updated_at) || now;
    const tombstoneAt = ownProp(tombstones, key) ?? 0;

    // Local delete is newer than the server copy: keep tombstone so sync deletes it on server.
    if (tombstoneAt > 0 && remoteAt <= tombstoneAt) {
      nextSynced.add(key);
      continue;
    }

    const local = ownProp(drafts, key);
    const typedAt = lastTypedByKey.get(key) ?? 0;
    if (local && now - typedAt < ACTIVE_TYPING_GRACE_MS) {
      nextSynced.add(key);
      continue;
    }

    if (local && local.updatedAt >= remoteAt) {
      // Local copy is at least as new (e.g. unredacted local copy of our own push, or offline edit).
      nextSynced.add(key);
      continue;
    }

    // Remote draft is strictly newer (or new to this device).
    delete tombstones[key];
    const parsedTarget = targetFieldsFromRemote(remote);
    const remoteDevice = (remote.device_id ?? "").trim();
    drafts[key] = {
      draftKey: key,
      targetKind: normalizeDraftTargetKind(remote.target_kind),
      targetId: remote.target_id || "",
      scope: local?.scope ?? "",
      workspaceId: local?.workspaceId || parsedTarget.workspaceId,
      target: local?.target || parsedTarget.target,
      text: remote.body,
      title: remote.title || local?.title || "",
      folderLabel: remote.folder_label || local?.folderLabel || "",
      updatedAt: remoteAt,
      deviceId: remoteDevice,
      ...(local?.route ? { route: local.route } : {}),
      fromRemote: Boolean(remoteDevice && (!device || remoteDevice !== device)),
      dirty: false,
    };
    nextSynced.add(key);
  }

  // Reconcile clean local drafts that were previously synced and removed on another device.
  for (const key of previouslySynced) {
    if (remoteKeys.has(key)) continue;
    const local = ownProp(drafts, key);
    if (local) {
      const typedAt = lastTypedByKey.get(key) ?? 0;
      if (!local.dirty && now - typedAt >= ACTIVE_TYPING_GRACE_MS) {
        delete drafts[key];
      }
    }
    // If a tombstone is already absent on the server, we can drop the tombstone cleanly.
    if (ownProp(tombstones, key) !== undefined) {
      delete tombstones[key];
    }
  }

  const nextBag = pruneBag({ drafts, tombstones, syncedKeys: [...nextSynced] });
  if (JSON.stringify(nextBag) === JSON.stringify(currentBag)) return;
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  writeLocalBag(accountId, nextBag);
  scheduleNativePersist(accountId, false);
  announceLocalChange(accountId);
}

/** Marks a local draft clean after a successful PUT, adopting server state only if strictly newer. */
export function markDraftSynced(
  accountId: string,
  draftKey: string,
  pushedUpdatedAt: number,
  serverDraft: SyncedDraft,
  localDeviceId: string | null | undefined,
): void {
  const currentBag = ensureLoaded(accountId);
  const local = ownProp(currentBag.drafts, draftKey);
  if (!local) return;

  const syncedSet = new Set(currentBag.syncedKeys);
  syncedSet.add(draftKey);

  const serverAt = Date.parse(serverDraft.updated_at) || pushedUpdatedAt;
  const device = (localDeviceId ?? currentDeviceId).trim();
  const remoteDevice = (serverDraft.device_id ?? "").trim();

  let updatedEntry = local;
  if (
    serverAt > local.updatedAt &&
    Date.now() - (lastTypedByKey.get(draftKey) ?? 0) >= ACTIVE_TYPING_GRACE_MS
  ) {
    // Server held a strictly newer version from another device.
    updatedEntry = {
      ...local,
      text: serverDraft.body,
      title: serverDraft.title || local.title,
      folderLabel: serverDraft.folder_label || local.folderLabel,
      updatedAt: serverAt,
      deviceId: remoteDevice,
      fromRemote: Boolean(remoteDevice && (!device || remoteDevice !== device)),
      dirty: false,
    };
  } else if (local.updatedAt === pushedUpdatedAt) {
    // Same revision we just pushed: keep unredacted local text and clear dirty flag.
    updatedEntry = { ...local, dirty: false };
  }

  const nextBag = pruneBag({
    drafts: { ...currentBag.drafts, [draftKey]: updatedEntry },
    tombstones: currentBag.tombstones,
    syncedKeys: [...syncedSet],
  });
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  writeLocalBag(accountId, nextBag);
  scheduleNativePersist(accountId, false);
}

/** Clears a pending delete tombstone once the server has confirmed deletion. */
export function markDraftDeletedOnServer(
  accountId: string,
  draftKey: string,
  deletedAt: number,
): void {
  const currentBag = ensureLoaded(accountId);
  const currentTombstone = ownProp(currentBag.tombstones, draftKey);
  if (currentTombstone === undefined || currentTombstone > deletedAt) return;

  const { [draftKey]: _cleared, ...restTombstones } = currentBag.tombstones;
  const nextSynced = currentBag.syncedKeys.filter((key) => key !== draftKey);
  const nextBag = pruneBag({
    drafts: currentBag.drafts,
    tombstones: restTombstones,
    syncedKeys: nextSynced,
  });
  useDraftsStore.setState((prev) => ({
    byAccount: { ...prev.byAccount, [accountId]: nextBag },
  }));
  writeLocalBag(accountId, nextBag);
  scheduleNativePersist(accountId, false);
}
