import type { EngineCatalog } from "@misty/agent-kit/composer/engineCatalogTypes";
import {
  deleteDraft,
  listDrafts,
  saveDraft,
  type DraftTargetKind,
  type SyncedDraft,
} from "@misty/live/conversation/draftsApi";
import { effectiveEffort, shownModel, usablePick, type EngineInfo } from "@misty/agent-kit/engines/engineModels";
import { resolveEngineMode } from "@misty/agent-kit/engines/engineModes";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import { askApp, type AgentOptions } from "@misty/agent-kit/host/appRequests";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";
import { server } from "./server";

/** What was read from a computer. It stays in sight while it is read again, or when that fails. */
type Read<T> = { value?: T; loading?: boolean; problem?: string; at?: number };
type Choice = { model?: string; effort?: string; mode?: string };
type Offered = Omit<AgentOptions, "chosen">;

export type PhoneDraftMeta = {
  draftKey: string;
  targetKind: DraftTargetKind;
  targetId: string;
  title?: string;
  folderLabel?: string;
  updatedAt: number;
  deviceId?: string;
};

type AgentStore = {
  /** The agents each computer has. */
  agents: Record<string, Read<EngineInfo[]>>;
  /** What an agent offers on a computer. */
  offered: Record<string, Read<Offered>>;
  commands: Record<string, Read<EngineCatalog>>;
  /** What each conversation uses on its computer. */
  used: Record<string, Choice>;
  /** What was picked here since. It goes along with the next message. */
  picked: Record<string, Choice>;
  /** The effort last used with each model. */
  efforts: Record<string, string>;
  /** What was typed and not sent, by conversation. */
  drafts: Record<string, string>;
  /** Sync metadata for drafts persisted across restarts and devices. */
  draftMeta: Record<string, PhoneDraftMeta>;
  /** Local delete timestamps so older remote copies never resurrect deleted drafts. */
  draftTombstones: Record<string, number>;
  loadAgents: (computerId: string) => Promise<void>;
  loadOptions: (computerId: string, engine: string, conversationId?: string) => Promise<void>;
  loadCommands: (computerId: string, engine: string, workspaceId: string) => Promise<void>;
  pick: (draft: string, choice: Choice) => void;
  /** The message that takes along what was picked has gone out. */
  settle: (draft: string, conversationId: string, choice: Choice) => void;
  setFast: (computerId: string, engine: string, tier: string, fast: boolean) => Promise<void>;
  write: (draft: string, text: string, meta?: { title?: string; folderLabel?: string }) => void;
  syncDrafts: () => Promise<void>;
};

const freshFor = 5 * 60_000;
const DRAFT_SYNC_DEBOUNCE_MS = 1_200;
const DRAFT_DELETE_DEBOUNCE_MS = 300;
const DRAFT_TYPING_GRACE_MS = 5_000;
const wordsOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));
const placeOf = (...parts: string[]) => parts.join("/");
const draftPushTimers = new Map<string, ReturnType<typeof setTimeout>>();

function canonicalForLocalDraft(draft: string): {
  draftKey: string;
  targetKind: DraftTargetKind;
  targetId: string;
} {
  if (draft.startsWith("shared:")) {
    return { draftKey: draft, targetKind: "shared", targetId: draft.slice(7) };
  }
  if (draft.startsWith("bot:")) {
    return { draftKey: draft, targetKind: "bot", targetId: draft.slice(4) };
  }
  if (draft === "new" || draft.startsWith("new/") || draft.startsWith("mobile:")) {
    const key = draft.startsWith("mobile:") ? draft : `mobile:${draft}`;
    return { draftKey: key, targetKind: "other", targetId: draft };
  }
  if (draft.startsWith("thread:")) {
    return { draftKey: draft, targetKind: "thread", targetId: draft.slice(7) };
  }
  return { draftKey: `thread:${draft}`, targetKind: "thread", targetId: draft };
}

function localKeyForSyncedDraft(remote: SyncedDraft): string {
  if (remote.target_kind === "thread" && remote.target_id) return remote.target_id;
  if (remote.draft_key.startsWith("thread:")) return remote.draft_key.slice(7);
  if (remote.target_kind === "shared" && remote.target_id) return `shared:${remote.target_id}`;
  if (remote.draft_key.startsWith("shared:")) return remote.draft_key;
  if (remote.target_kind === "bot" && remote.target_id) {
    const parts = remote.target_id.split(":");
    return parts[1] || remote.draft_key;
  }
  if (remote.draft_key.startsWith("mobile:")) return remote.draft_key.slice(7);
  return remote.draft_key;
}

function scheduleRemoteDraftSync(
  draftKey: string,
  action: () => Promise<void>,
  delayMs: number,
) {
  const existing = draftPushTimers.get(draftKey);
  if (existing) clearTimeout(existing);
  draftPushTimers.set(
    draftKey,
    setTimeout(() => {
      draftPushTimers.delete(draftKey);
      void action().catch(() => undefined);
    }, delayMs),
  );
}

export const useAgents = create<AgentStore>()(
  persist(
    (set, get) => {
      async function read<Name extends "agents" | "offered" | "commands">(
        name: Name,
        key: string,
        ask: () => Promise<NonNullable<AgentStore[Name][string]["value"]>>,
      ) {
        if (get()[name][key]?.loading) return;
        const change = (next: Read<unknown>) =>
          set((state) => ({ [name]: { ...state[name], [key]: { ...state[name][key], ...next } } }) as Partial<AgentStore>);
        change({ loading: true, problem: undefined });
        try {
          change({ value: await ask(), loading: false, at: Date.now() });
        } catch (reason) {
          change({ loading: false, problem: wordsOf(reason) });
        }
      }
      return {
        agents: {},
        offered: {},
        commands: {},
        used: {},
        picked: {},
        efforts: {},
        drafts: {},
        draftMeta: {},
        draftTombstones: {},
        loadAgents: (computerId) => read("agents", computerId, async () => (await askApp(computerId, "agents.list", {})).agents),
        loadOptions: (computerId, engine, conversation) =>
          read("offered", placeOf(computerId, engine), async () => {
            const { chosen, ...offered } = await askApp(computerId, "agents.options", { engine, conversation });
            if (conversation && chosen) set((state) => ({ used: { ...state.used, [conversation]: chosen } }));
            return offered;
          }),
        loadCommands: async (computerId, engine, workspace) => {
          const key = placeOf(computerId, engine, workspace);
          if ((get().commands[key]?.at ?? 0) > Date.now() - freshFor) return;
          await read("commands", key, () => askApp(computerId, "agents.commands", { engine, workspace }));
        },
        pick: (draft, choice) => set((state) => ({ picked: { ...state.picked, [draft]: { ...state.picked[draft], ...choice } } })),
        settle: (draft, conversationId, choice) =>
          set(({ used, picked: { [draft]: _, ...rest } }) => ({
            picked: draft === conversationId ? rest : { ...rest, [draft]: choice },
            used: { ...used, [conversationId]: { ...used[conversationId], ...choice } },
          })),
        setFast: async (computerId, engine, tier, fast) => {
          const speed = await askApp(computerId, "agents.speed", { engine, tier, fast });
          set(({ offered }) => {
            const key = placeOf(computerId, engine);
            const value = offered[key]?.value;
            return value ? { offered: { ...offered, [key]: { ...offered[key], value: { ...value, speed } } } } : {};
          });
        },
        write: (draft, text, meta) => {
          const now = Date.now();
          const prevMeta = get().draftMeta[draft];
          const identity = prevMeta
            ? {
                draftKey: prevMeta.draftKey,
                targetKind: prevMeta.targetKind,
                targetId: prevMeta.targetId,
              }
            : canonicalForLocalDraft(draft);
          const hasText = Boolean(text.trim());
          set((state) => {
            const { [draft]: _oldDraft, ...restDrafts } = state.drafts;
            const { [draft]: _oldMeta, ...restMeta } = state.draftMeta;
            const { [identity.draftKey]: _oldTombstone, ...restTombstones } = state.draftTombstones;
            if (!text) {
              return {
                drafts: restDrafts,
                draftMeta: restMeta,
                draftTombstones: { ...restTombstones, [identity.draftKey]: now },
              };
            }
            const nextMeta: PhoneDraftMeta = {
              ...identity,
              title: meta?.title ?? prevMeta?.title,
              folderLabel: meta?.folderLabel ?? prevMeta?.folderLabel,
              updatedAt: now,
            };
            return {
              drafts: { ...restDrafts, [draft]: text },
              draftMeta: { ...restMeta, [draft]: nextMeta },
              draftTombstones: restTombstones,
            };
          });
          if (hasText) {
            const latestMeta = get().draftMeta[draft];
            scheduleRemoteDraftSync(
              identity.draftKey,
              async () => {
                const body = get().drafts[draft];
                if (!body || !body.trim()) return;
                await saveDraft(server, {
                  draft_key: identity.draftKey,
                  target_kind: identity.targetKind,
                  target_id: identity.targetId,
                  title: latestMeta?.title ?? "",
                  folder_label: latestMeta?.folderLabel ?? "",
                  body,
                  updated_at: new Date(latestMeta?.updatedAt ?? now).toISOString(),
                });
              },
              DRAFT_SYNC_DEBOUNCE_MS,
            );
          } else {
            scheduleRemoteDraftSync(
              identity.draftKey,
              () => deleteDraft(server, identity.draftKey),
              DRAFT_DELETE_DEBOUNCE_MS,
            );
          }
        },
        syncDrafts: async () => {
          const remote = await listDrafts(server);
          const now = Date.now();
          set((state) => {
            const nextDrafts = { ...state.drafts };
            const nextMeta = { ...state.draftMeta };
            for (const item of remote) {
              if (!item.body || !item.body.trim()) continue;
              const remoteAt = Date.parse(item.updated_at) || 0;
              const tombstone = state.draftTombstones[item.draft_key] ?? 0;
              if (tombstone >= remoteAt && tombstone > 0) continue;
              const localKey = localKeyForSyncedDraft(item);
              const existingMeta = nextMeta[localKey];
              const existingAt = existingMeta?.updatedAt ?? 0;
              // Never clobber active typing on this phone.
              if (existingAt > now - DRAFT_TYPING_GRACE_MS) continue;
              if (existingAt > remoteAt && nextDrafts[localKey]?.trim()) continue;
              nextDrafts[localKey] = item.body;
              nextMeta[localKey] = {
                draftKey: item.draft_key,
                targetKind: item.target_kind,
                targetId: item.target_id,
                title: item.title || existingMeta?.title,
                folderLabel: item.folder_label || existingMeta?.folderLabel,
                updatedAt: remoteAt || now,
                deviceId: item.device_id || undefined,
              };
            }
            return { drafts: nextDrafts, draftMeta: nextMeta };
          });
        },
      };
    },
    {
      name: "agents",
      storage: keptOnPhone(),
      partialize: ({ agents, offered, used, picked, efforts, drafts, draftMeta, draftTombstones }) => {
        const values = <T>(from: Record<string, Read<T>>) =>
          Object.fromEntries(Object.entries(from).flatMap(([key, { value }]) => (value ? [[key, { value }]] : [])));
        return {
          agents: values(agents),
          offered: values(offered),
          used,
          picked,
          efforts,
          drafts,
          draftMeta,
          draftTombstones,
        };
      },
    },
  ),
);

/** The model, effort and mode a message will use, and what else can be picked. */
export function useAgentSettings(draft: string, computerId: string, engine: EngineId, conversationId?: string) {
  const offered = useAgents((state) => state.offered[placeOf(computerId, engine)]);
  const used = useAgents((state) => state.used[draft]);
  const picked = useAgents((state) => state.picked[draft]);
  const efforts = useAgents((state) => state.efforts);
  const { loadOptions, pick } = useAgents.getState();
  useEffect(() => {
    if (computerId) void loadOptions(computerId, engine, conversationId);
  }, [computerId, conversationId, engine, loadOptions]);
  const chosen = { ...used, ...picked };
  const { models, modes = [], speed = {} } = offered?.value ?? {};
  const model = shownModel(models, usablePick(engine, models, chosen.model ?? ""));
  const effortFor = (id: string) =>
    effectiveEffort({
      engine,
      model: model.list.find((item) => item.id === id),
      chosen: id === model.value ? chosen.effort : undefined,
      remembered: efforts[placeOf(engine, id)],
    });
  const setEffort = (id: string, effort: string) => {
    pick(draft, { effort });
    if (id && effort) useAgents.setState((state) => ({ efforts: { ...state.efforts, [placeOf(engine, id)]: effort } }));
  };
  return {
    loading: offered?.loading && !offered.value,
    problem: offered?.problem,
    known: Boolean(offered?.value),
    model,
    effort: effortFor(model.value),
    modes,
    mode: resolveEngineMode(modes, chosen.mode),
    speed,
    picked,
    pickModel: (id: string) => {
      const effort = effortFor(id);
      pick(draft, { model: id });
      setEffort(id, effort);
    },
    pickEffort: (effort: string) => setEffort(model.value, effort),
    pickMode: (mode: string) => pick(draft, { mode }),
    reload: () => void loadOptions(computerId, engine, conversationId),
  };
}

export type AgentSettings = ReturnType<typeof useAgentSettings>;

export const useCommands = (computerId: string, engine: string, workspaceId: string) =>
  useAgents((state) => state.commands[placeOf(computerId, engine, workspaceId)]);
