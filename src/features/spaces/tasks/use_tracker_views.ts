// Adapted from T3 Code's SavedViewsMenu local storage. A saved list only
// contains explicit filters. It cannot restore a checkout or select an item.
import { useEffect, useState } from "react";
import type { TrackerPreferences, TrackerView, TrackerViewStore } from "@misty/ui";
import { useProjectRepositoryStore } from "./project_repository_store";

function uniqueSelections(value: unknown, limit: number) {
  return (
    Array.isArray(value) &&
    value.length <= limit &&
    value.every((item) => typeof item === "string" && !!item && item.length <= 2048) &&
    new Set(value).size === value.length
  );
}

function decode(input: unknown, prs: boolean): TrackerView[] {
  if (!Array.isArray(input)) throw new Error("Invalid views");
  const ids = new Set<string>();
  return input.map((item) => {
    const prefs: Partial<TrackerPreferences> | undefined = item?.preferences;
    if (
      typeof item?.id !== "string" ||
      !item.id ||
      ids.has(item.id) ||
      typeof item.name !== "string" ||
      !item.name.trim() ||
      item.name.length > 80 ||
      !prefs ||
      typeof prefs.query !== "string" ||
      prefs.query.length > 2048 ||
      typeof prefs.person !== "string" ||
      typeof prefs.label !== "string" ||
      (prefs.author !== undefined && typeof prefs.author !== "string") ||
      (prefs.labels !== undefined && !uniqueSelections(prefs.labels, prs ? 10 : 20)) ||
      (prefs.hiddenProjects !== undefined && !uniqueSelections(prefs.hiddenProjects, 4096)) ||
      typeof prefs.involvement !== "string" ||
      !["all", "reviewing", "authored"].includes(prefs.involvement) ||
      typeof prefs.order !== "string" ||
      !["involvement", "created", "updated"].includes(prefs.order) ||
      typeof prefs.draft !== "string" ||
      !(prs ? ["", "ready", "draft"] : [""]).includes(prefs.draft) ||
      !prefs.state ||
      !(prs ? ["open", "closed", "merged", "all"] : ["open", "closed", "all"]).includes(prefs.state)
    )
      throw new Error("Invalid view");
    ids.add(item.id);
    const { query, person, label, involvement, order, draft, state } = prefs;
    return {
      id: item.id,
      name: item.name,
      preferences: {
        query,
        person,
        label,
        involvement,
        order,
        draft,
        state,
        ...(prefs.author ? { author: prefs.author } : {}),
        ...(prefs.labels?.length ? { labels: prefs.labels } : {}),
        ...(prefs.hiddenProjects?.length ? { hiddenProjects: prefs.hiddenProjects } : {}),
      },
    };
  });
}

export function useTrackerViews(source: "issues" | "prs", generation: number): TrackerViewStore {
  const scope = useProjectRepositoryStore((s) => s.viewScope);
  const key = "misty:workbench:views:v1:" + JSON.stringify([scope, source]);
  function read() {
    return decode(JSON.parse(localStorage.getItem(key) ?? "[]"), source === "prs");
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
        setViews(decode(JSON.parse(event.newValue ?? "[]"), source === "prs"));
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
      const next = decode(update(current), source === "prs");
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
