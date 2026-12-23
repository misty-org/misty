import { createStore } from "zustand/vanilla";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { ARTIFACT_SCHEME } from "@/features/spaces/rooms/use_artifact_images";

export const canvasAssetVersion = createStore<{ version: number }>()(() => ({ version: 0 }));

export function makeAssetResolver(spaceId: string) {
  const urls = new Map<string, string>();
  const asked = new Set<string>();
  const resolve = (src: string): string | null => {
    if (!src.startsWith(ARTIFACT_SCHEME)) return null;
    const id = src.slice(ARTIFACT_SCHEME.length);
    const known = urls.get(id);
    if (known) return known;
    if (!asked.has(id)) {
      asked.add(id);
      void artifactsAPI.content(spaceId, id).then(
        (blob) => {
          urls.set(id, URL.createObjectURL(blob));
          canvasAssetVersion.setState((state) => ({ version: state.version + 1 }));
        },
        () => asked.delete(id),
      );
    }
    return "";
  };
  const dispose = () => {
    for (const url of urls.values()) URL.revokeObjectURL(url);
    urls.clear();
    asked.clear();
  };
  return { resolve, dispose };
}
