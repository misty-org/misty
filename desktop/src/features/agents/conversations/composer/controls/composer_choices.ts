import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { changeDocument, readDocument } from "@/features/agents/tools/run-state/documents";

export interface ComposerChoices {
  model: string;
  effort: string;
  profileId?: string;
  profileByEngine?: Record<string, string>;
}

export function profileIdForEngine(
  choices: ComposerChoices | undefined,
  engine: string | undefined,
): string | undefined {
  if (!choices || !engine) return undefined;
  const fromMap = choices.profileByEngine?.[engine]?.trim();
  if (fromMap) return fromMap;
  return undefined;
}

const blank = (): ComposerChoices => ({ model: "", effort: "" });

interface ComposerChoicesState {
  byConversation: Record<string, ComposerChoices>;
  draft: ComposerChoices;
  load(account: string, conversationId: string): Promise<void>;
  choose(
    account: string,
    conversationId: string | undefined,
    patch: Partial<ComposerChoices>,
  ): void;
}

export const useComposerChoices = create<ComposerChoicesState>((set, get) => ({
  byConversation: {},
  draft: blank(),
  async load(account, conversationId) {
    if (!account || !conversationId || get().byConversation[conversationId]) return;
    const saved = await readDocument(account, "composer", conversationId, blank).catch(blank);
    set((state) => ({
      byConversation: {
        ...state.byConversation,
        [conversationId]: state.byConversation[conversationId] ?? { ...blank(), ...saved },
      },
    }));
  },
  choose(account, conversationId, patch) {
    if (!conversationId) {
      set((state) => ({ draft: { ...state.draft, ...patch } }));
      return;
    }
    const next = { ...(get().byConversation[conversationId] ?? blank()), ...patch };
    set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: next } }));
    if (!account) return;
    void changeDocument(account, "composer", conversationId, blank, (stored) => {
      const saved = { ...blank(), ...stored, ...patch };
      return { next: saved, result: saved };
    })
      .then((saved) =>
        set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: saved } })),
      )
      .catch(() => undefined);
  },
}));

function normalizeStringMap(
  stored: unknown,
  nestedKey: "byModel" | "byEngine",
): Record<string, string> {
  const outer = (stored ?? {}) as { state?: Record<string, unknown> };
  const source = (outer.state?.[nestedKey] ?? stored) as Record<string, unknown>;
  const map: Record<string, string> = {};
  if (!source || typeof source !== "object") return map;
  for (const [key, value] of Object.entries(source)) {
    if (typeof value === "string" && value) map[key] = value;
  }
  return map;
}

const savedEfforts = createDeviceSetting<Record<string, string>>({
  scope: "model-efforts",
  defaults: {},
  normalize: (stored) => normalizeStringMap(stored, "byModel"),
});

export const useModelEfforts = create<{
  byModel: Record<string, string>;
  remember(engine: string, model: string, effort: string): void;
}>()((set) => ({
  byModel: savedEfforts.getState().value,
  remember: (engine, model, effort) => {
    const key = `${engine}:${model}`;
    set((state) => ({ byModel: { ...state.byModel, [key]: effort } }));
    savedEfforts.getState().set((current) => ({ ...current, [key]: effort }));
  },
}));

savedEfforts.subscribe((state) => useModelEfforts.setState({ byModel: state.value }));

export function rememberedEffort(engine: string | undefined, model: string): string | undefined {
  if (!engine || !model) return undefined;
  return useModelEfforts.getState().byModel[`${engine}:${model}`];
}

const savedModels = createDeviceSetting<Record<string, string>>({
  scope: "engine-last-models",
  defaults: {},
  normalize: (stored) => normalizeStringMap(stored, "byEngine"),
});

export const useEngineLastModels = create<{
  byEngine: Record<string, string>;
  remember(engine: string, model: string): void;
}>()((set) => ({
  byEngine: savedModels.getState().value,
  remember: (engine, model) => {
    if (!engine || !model) return;
    set((state) => ({ byEngine: { ...state.byEngine, [engine]: model } }));
    savedModels.getState().set((current) => ({ ...current, [engine]: model }));
  },
}));

savedModels.subscribe((state) => useEngineLastModels.setState({ byEngine: state.value }));

export function rememberedModel(engine: string | undefined): string | undefined {
  if (!engine) return undefined;
  return useEngineLastModels.getState().byEngine[engine];
}

/** Seeds a newly created chat with the last-used model and effort for its engine. */
export function seedEngineChoices(
  account: string,
  conversationId: string,
  engine: string | undefined,
): void {
  if (!engine || !conversationId) return;
  const model = rememberedModel(engine);
  if (!model) return;
  const effort = rememberedEffort(engine, model);
  useComposerChoices.getState().choose(account, conversationId, {
    model,
    ...(effort ? { effort } : {}),
  });
}

export function useChatChoices(conversationId: string | undefined): ComposerChoices {
  return useComposerChoices((state) =>
    conversationId ? (state.byConversation[conversationId] ?? state.draft) : state.draft,
  );
}

export async function choicesForTurn(
  account: string,
  conversationId: string,
): Promise<ComposerChoices> {
  const store = useComposerChoices.getState();
  if (!conversationId) return store.draft;
  const known = store.byConversation[conversationId];
  if (known) return known;
  const saved = await readDocument<ComposerChoices | null>(
    account,
    "composer",
    conversationId,
    () => null,
  ).catch(() => null);
  if (saved) return { ...blank(), ...saved };
  const draft = store.draft;
  if (draft.model || draft.effort || draft.profileId || draft.profileByEngine) {
    store.choose(account, conversationId, draft);
  }
  return draft;
}
