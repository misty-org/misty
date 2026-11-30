import { useEffect } from "react";
import { create } from "zustand";
import { invoke } from "@/native/invoke";
import { mistyEngine } from "./engines_api";

export type ConceptSupport = "native" | "covered" | "absent";

export interface EngineConcepts {
  fork_at_turn: ConceptSupport;
  helpers: ConceptSupport;
  task_list: ConceptSupport;
  plan: ConceptSupport;
  rewind: ConceptSupport;
}

export type EngineConcept = keyof EngineConcepts;

const mistyConcepts: EngineConcepts = {
  fork_at_turn: "covered",
  helpers: "covered",
  task_list: "native",
  plan: "native",
  rewind: "covered",
};

const noConcepts: EngineConcepts = {
  fork_at_turn: "absent",
  helpers: "absent",
  task_list: "absent",
  plan: "absent",
  rewind: "absent",
};

interface EngineConceptsStore {
  byEngine: Record<string, EngineConcepts>;
  load(engine: string): Promise<EngineConcepts>;
}

const pending = new Map<string, Promise<EngineConcepts>>();

const isMisty = (engine: string | undefined) => !engine || engine === mistyEngine;

export const useEngineConceptsStore = create<EngineConceptsStore>((set, get) => ({
  byEngine: {},
  load(engine) {
    const known = get().byEngine[engine];
    if (known) return Promise.resolve(known);
    let loading = pending.get(engine);
    if (!loading) {
      loading = invoke<EngineConcepts>("engine_concepts", { engine })
        .catch(() => noConcepts)
        .then((concepts) => {
          set((state) => ({ byEngine: { ...state.byEngine, [engine]: concepts } }));
          return concepts;
        })
        .finally(() => pending.delete(engine));
      pending.set(engine, loading);
    }
    return loading;
  },
}));

export function useEngineConcepts(engine: string | undefined): EngineConcepts | undefined {
  const misty = isMisty(engine);
  const concepts = useEngineConceptsStore((state) =>
    misty ? mistyConcepts : state.byEngine[engine ?? ""],
  );
  useEffect(() => {
    if (!misty && engine) void useEngineConceptsStore.getState().load(engine);
  }, [misty, engine]);
  return concepts;
}

export async function engineConceptsFor(engine: string | undefined): Promise<EngineConcepts> {
  if (isMisty(engine)) return mistyConcepts;
  return useEngineConceptsStore.getState().load(engine ?? "");
}

export function knownEngineConcepts(engine: string | undefined): EngineConcepts | undefined {
  if (isMisty(engine)) return mistyConcepts;
  return useEngineConceptsStore.getState().byEngine[engine ?? ""];
}

export const offers = (concepts: EngineConcepts | undefined, concept: EngineConcept) =>
  Boolean(concepts) && concepts![concept] !== "absent";
