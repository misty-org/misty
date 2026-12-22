import type { ThreadSnoozeSetting } from "@misty/ui";
import { definitionById } from "./device-preferences/registry";
import { isSnoozeList } from "./thread_presets";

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
