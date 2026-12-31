// A saved list only contains explicit filters. It cannot restore a checkout or select an item.
import { useEffect, useState } from "react";
import type { TrackerView, TrackerViewStore } from "@misty-ui/desktop";
import { readTrackerViews } from "@misty-ui/shared/review";
import { useProjectRepositoryStore } from "@/features/spaces/code-review/projectRepositoryStore";

export function useTrackerViews(source: "issues" | "prs", generation: number): TrackerViewStore {
  const scope = useProjectRepositoryStore((s) => s.viewScope);
  const key = "misty:workbench:views:v1:" + JSON.stringify([scope, source]);
  function read() {
    return readTrackerViews(JSON.parse(localStorage.getItem(key) ?? "[]"), source === "prs");
  }
  function available() {
    try {
      return read();
    } catch {
      return [];
    }
  }
  // Parent remounts on source, checkout or profile changes.
  const [views, setViews] = useState<readonly TrackerView[]>(available);
  useEffect(() => {
    function changed(event: StorageEvent) {
      if (event.key !== key && event.key !== null) return;
      try {
        setViews(readTrackerViews(JSON.parse(event.newValue ?? "[]"), source === "prs"));
      } catch {
        setViews([]);
      }
    }
    window.addEventListener("storage", changed);
    return () => window.removeEventListener("storage", changed);
  }, [key, source]);
  return {
    views,
    persist(update) {
      const state = useProjectRepositoryStore.getState();
      if (!scope || state.generation !== generation || state.viewScope !== scope)
        throw new Error("Reopen this Space before saving a view.");
      let current: TrackerView[];
      try {
        current = read();
      } catch {
        throw new Error("Unable to read saved views on this device.");
      }
      const next = readTrackerViews(update(current), source === "prs");
      try {
        const serialized = JSON.stringify(next);
        localStorage.setItem(key, serialized);
        if (localStorage.getItem(key) !== serialized) throw new Error();
      } catch {
        throw new Error("Unable to save views. Check storage on this device and try again.");
      }
      setViews(next);
    },
  };
}
