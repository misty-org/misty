import { useEffect, useState } from "react";
import { sourcesApi } from "@/features/files";
import { localPath, type FileItem } from "./model";

export function useTranscribed(items: ReadonlyArray<FileItem>, on: boolean): Set<string> | null {
  const [heard, setHeard] = useState<Set<string> | null>(null);
  const paths = on ? items.flatMap((item) => localPath(item) ?? []) : [];
  const key = paths.join("\n");
  useEffect(() => {
    if (!on) {
      setHeard(null);
      return;
    }
    let live = true;
    void sourcesApi.transcribed(key ? key.split("\n") : []).then(
      (found) => live && setHeard(new Set(found)),
      () => live && setHeard(new Set()),
    );
    return () => {
      live = false;
    };
  }, [on, key]);
  return on ? (heard ?? new Set()) : null;
}
