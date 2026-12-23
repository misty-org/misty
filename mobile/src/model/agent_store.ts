import type { EngineCatalog } from "@misty/work/composer/engine_catalog_types";
import { effectiveEffort, shownModel, usablePick, type EngineInfo } from "@misty/work/engines/engine_models";
import { resolveEngineMode } from "@misty/work/engines/engine_modes";
import type { EngineId } from "@misty/work/engines/engine_names";
import { askApp, type AgentOptions } from "@misty/work/host/app_requests";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

/** What was read from a computer. It stays in sight while it is read again, or when that fails. */
type Read<T> = { value?: T; loading?: boolean; problem?: string; at?: number };
type Choice = { model?: string; effort?: string; mode?: string };
type Offered = Omit<AgentOptions, "chosen">;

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
  loadAgents: (computerId: string) => Promise<void>;
  loadOptions: (computerId: string, engine: string, conversationId?: string) => Promise<void>;
  loadCommands: (computerId: string, engine: string, workspaceId: string) => Promise<void>;
  pick: (draft: string, choice: Choice) => void;
  /** The message that takes along what was picked has gone out. */
  settle: (draft: string, conversationId: string, choice: Choice) => void;
  setFast: (computerId: string, engine: string, tier: string, fast: boolean) => Promise<void>;
  write: (draft: string, text: string) => void;
};

const freshFor = 5 * 60_000;
const wordsOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));
const placeOf = (...parts: string[]) => parts.join("/");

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
        write: (draft, text) =>
          set(({ drafts: { [draft]: _, ...rest } }) => ({ drafts: text ? { ...rest, [draft]: text } : rest })),
      };
    },
    {
      name: "agents",
      storage: keptOnPhone(),
      partialize: ({ agents, offered, used, picked, efforts, drafts }) => {
        const values = <T>(from: Record<string, Read<T>>) =>
          Object.fromEntries(Object.entries(from).flatMap(([key, { value }]) => (value ? [[key, { value }]] : [])));
        return { agents: values(agents), offered: values(offered), used, picked, efforts, drafts };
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
