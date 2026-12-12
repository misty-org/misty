import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { defaultCoreModel, defaultCoreSpeechModel, isFreeModel } from "./home_options";

interface CoreChoicesState {
  models: Record<string, string>;
  speech: Record<string, string>;
  freeOnly: boolean;
  setModel(spaceId: string, model: string): void;
  setSpeech(spaceId: string, model: string): void;
  markFreeOnly(spaceId: string): void;
}

export const useCoreChoices = create<CoreChoicesState>()(
  persist(
    (set) => ({
      models: {},
      speech: {},
      freeOnly: false,
      setModel: (spaceId, model) =>
        set((state) => ({ models: { ...state.models, [spaceId]: model } })),
      setSpeech: (spaceId, model) =>
        set((state) => ({ speech: { ...state.speech, [spaceId]: model } })),
      markFreeOnly: (spaceId) =>
        set((state) => {
          const current = state.models[spaceId] ?? defaultCoreModel;
          return {
            freeOnly: true,
            models: isFreeModel(current)
              ? state.models
              : { ...state.models, [spaceId]: defaultCoreModel },
          };
        }),
    }),
    {
      name: "misty:core-choices:v1",
      storage: createJSONStorage(() => localStorage),
      partialize: (state) => ({ models: state.models, speech: state.speech }),
    },
  ),
);

export function useCoreModel(spaceId: string): string {
  return useCoreChoices((state) => state.models[spaceId] ?? defaultCoreModel);
}

export function useCoreSpeechModel(spaceId: string): string {
  return useCoreChoices((state) => state.speech[spaceId] ?? defaultCoreSpeechModel);
}
