import type { WorkbenchListState } from "@misty-ui/desktop";
import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
export const defaults: WorkbenchListState = { sort: "default", collapsed: [], pinned: [] };
function ids(value: unknown) {
  if (!Array.isArray(value)) return [];
  return [
    ...new Set(value.filter((id): id is string => typeof id === "string" && id.length <= 512)),
  ].slice(-256);
}
export const preferences = createDeviceSettingMap<WorkbenchListState>({
  scope: "shell.workbench-list.v1",
  normalize(raw) {
    const state = raw as Partial<WorkbenchListState> | null;
    if (!state) return undefined;
    return {
      sort: state.sort === "name" || state.sort === "recent" ? state.sort : "default",
      collapsed: ids(state.collapsed),
      pinned: ids(state.pinned),
      botsHeight: typeof state.botsHeight === "number" ? state.botsHeight : null,
    };
  },
});
