import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

const lastWorkspace = createDeviceSettingMap<string>({
  scope: "misty.work-draft.last-workspace.v1",
  normalize: (raw) => (typeof raw === "string" ? raw : undefined),
});

const DEFAULT_SCOPE = "__global__";

function scopeKey(spaceId: string | undefined): string {
  return spaceId?.trim() || DEFAULT_SCOPE;
}

export function readLastDraftTarget(spaceId: string | undefined): string | undefined {
  return lastWorkspace.get(scopeKey(spaceId));
}

export function rememberLastDraftTarget(spaceId: string | undefined, targetId: string): void {
  if (!targetId || targetId.startsWith("new-build-thread:")) return;
  lastWorkspace.set(scopeKey(spaceId), targetId);
}
