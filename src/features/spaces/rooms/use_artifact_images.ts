import { useCallback, useEffect, useRef, useState } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";

export const ARTIFACT_SCHEME = "misty-artifact:";

export function useArtifactImages(spaceId: string) {
  const [urls, setUrls] = useState<Map<string, string>>(new Map());
  const asked = useRef(new Set<string>());
  useEffect(() => {
    const made = urls;
    return () => {
      for (const url of made.values()) URL.revokeObjectURL(url);
    };
  }, [urls]);
  return useCallback(
    (src: string) => {
      if (!src.startsWith(ARTIFACT_SCHEME)) return src;
      const id = src.slice(ARTIFACT_SCHEME.length);
      const known = urls.get(id);
      if (known) return known;
      if (!asked.current.has(id)) {
        asked.current.add(id);
        void artifactsAPI.content(spaceId, id).then(
          (blob) => setUrls((current) => new Map(current).set(id, URL.createObjectURL(blob))),
          () => undefined,
        );
      }
      return "";
    },
    [spaceId, urls],
  );
}
