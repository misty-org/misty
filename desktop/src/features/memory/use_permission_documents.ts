import { useCallback, useEffect, useState } from "react";
import { notify } from "@misty/ui";
import type {
  MemoryPlaceKind,
  PermissionDocument,
} from "@misty/work/memory/memory_types";
import { errorText } from "@/shared/lib/format";
import { memoryAPI } from "./memory_api";

/** What agents may remember from each page of a Space, with the switches that change it. */
export function usePermissionDocuments(spaceId: string) {
  const [documents, setDocuments] = useState<PermissionDocument[]>();
  const [problem, setProblem] = useState("");
  const load = useCallback(() => {
    setProblem("");
    return memoryAPI
      .documents(spaceId)
      .then(setDocuments, (reason: unknown) => setProblem(errorText(reason)));
  }, [spaceId]);
  useEffect(() => {
    setDocuments(undefined);
    if (spaceId) void load();
  }, [spaceId, load]);

  const remember = (kind: MemoryPlaceKind, id: string, on: boolean) => {
    const show = (value: boolean) =>
      setDocuments((now) =>
        now?.map((document) => ({
          ...document,
          places: document.places.map((place) =>
            place.kind === kind && place.id === id ? { ...place, remember: value } : place,
          ),
        })),
      );
    show(on);
    void memoryAPI.setPlace(spaceId, kind, id, on).catch((reason: unknown) => {
      show(!on);
      notify({ message: errorText(reason), tone: "error" });
    });
  };
  return { documents, problem, load, remember };
}
