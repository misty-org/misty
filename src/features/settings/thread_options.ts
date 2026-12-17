import { useMemo } from "react";
import type { ThreadSnoozeSetting } from "@misty/ui";
import { useDevicePreferences } from "./device-preferences/store";
import { definitionById } from "./device-preferences/registry";
import { isSnoozeList } from "./thread_presets";
export { indefiniteSnooze, threadSnoozeChoices, pickThreadSnooze } from "./thread_presets";

export const defaultSnoozes = JSON.parse(
  String(definitionById.get("app.threads.presets")!.default),
) as ThreadSnoozeSetting[];
function snoozes(value: unknown) {
  if (typeof value === "string") {
    try {
      const list: unknown = JSON.parse(value);
      if (isSnoozeList(list)) return list;
    } catch {
      /* fall back to defaults */
    }
  }
  return defaultSnoozes;
}
export function readThreadOptions(raw: unknown) {
  const source = (raw ?? {}) as Record<string, unknown>;
  const days = source.days;
  return {
    workingShelf: source.working_shelf === true,
    groupSections: source.group_sections === true,
    autoSettle: source.auto_settle === true,
    days: typeof days === "number" && Number.isInteger(days) && days >= 1 && days <= 90 ? days : 7,
    limitSnooze: source.limit_snooze === true,
    presets: snoozes(source.presets),
  };
}
export function useThreadOptions() {
  const saved = useDevicePreferences((s) => (s.ready ? s.state?.values : undefined));
  return useMemo(
    () =>
      readThreadOptions({
        working_shelf: saved?.["app.threads.working_shelf"],
        group_sections: saved?.["app.threads.group_sections"],
        auto_settle: saved?.["app.threads.auto_settle"],
        days: saved?.["app.threads.days"],
        limit_snooze: saved?.["app.threads.limit_snooze"],
        presets: saved?.["app.threads.presets"],
      }),
    [saved],
  );
}
