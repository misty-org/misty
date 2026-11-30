import { useEffect } from "react";
import {
  askToFindFaces,
  useModelStore,
  type ModelGroup,
  type ModelProgress,
  type ModelView,
} from "@/features/models";
import { notify } from "@misty/ui";
import { failureText } from "./explore_index";
import type { BarAction } from "./explore_view";
import { pillProgress } from "./ExploreSpeechParts";

export const modelGroups: { group: ModelGroup; title: string; kind: string }[] = [
  { group: "text", title: "Search by meaning", kind: "Text model" },
  { group: "picture", title: "Pictures", kind: "Picture model" },
  { group: "captions", title: "Descriptions", kind: "Description model" },
  { group: "faces", title: "Faces", kind: "Face model" },
];

export const modelKind = (group: ModelGroup) =>
  modelGroups.find((one) => one.group === group)?.kind ?? "Model";

export function useExploreModels() {
  const models = useModelStore((state) => state.models);
  const error = useModelStore((state) => state.error);
  const progress = useModelStore((state) => state.progress);
  const failures = useModelStore((state) => state.failures);
  useEffect(() => {
    if (!useModelStore.getState().models) void useModelStore.getState().load();
  }, []);
  const stateOf = (model: ModelView) => {
    const coming: ModelProgress | undefined = progress[model.id];
    return { coming, downloading: Boolean(coming), failure: failures[model.id] };
  };
  return { models, error, stateOf };
}

async function choose(group: ModelGroup, id: string | null, failed: string) {
  try {
    await useModelStore.getState().use(group, id);
  } catch (reason) {
    notify({ message: failureText(reason, failed), tone: "error" });
  }
}

export const turnOnModel = (model: ModelView) =>
  model.group === "faces"
    ? askToFindFaces(model.id)
    : choose(model.group, model.id, `${model.name} couldn't be turned on.`);

export const stopUsingModel = (model: ModelView) =>
  choose(model.group, null, `${model.name} couldn't be turned off.`);

export function modelAction(
  model: ModelView,
  downloading: boolean,
  coming?: ModelProgress,
): BarAction | null {
  if (model.installed && model.inUse) return null;
  if (model.installed)
    return { label: "Use", variant: "secondary", onClick: () => void turnOnModel(model) };
  return {
    label: "Get",
    variant: "get",
    progress: pillProgress(coming, downloading),
    onClick: () => void useModelStore.getState().install(model.id),
  };
}

export function modelLine(model: ModelView, size: string) {
  if (model.installed && model.inUse) return `In use, ${size}`;
  if (model.installed) return `Downloaded, ${size}`;
  return model.description;
}

export const inUseFirst = (models: readonly ModelView[]) =>
  [...models].sort(
    (a, b) => Number(b.inUse) - Number(a.inUse) || Number(b.installed) - Number(a.installed),
  );
