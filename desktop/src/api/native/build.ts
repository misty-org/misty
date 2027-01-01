import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { setBuildHere, type BuildArea } from "@misty/agent-kit/build/buildRequests";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "./invoke";

/** Something changed in one area of Build on this computer. */
export type BuildChange = { area: BuildArea; event: Record<string, unknown> };

/** Lets `askBuild` reach the background program of this computer. */
export function provideBuildHere(): void {
  if (!hasTauriInternals()) return;
  setBuildHere(async (area, ask) =>
    JSON.parse(await invoke<string>("host_build", { area, asked: JSON.stringify(ask) })),
  );
}

export async function followBuild(
  area: BuildArea,
  changed: (event: Record<string, unknown>) => void,
): Promise<UnlistenFn> {
  if (!hasTauriInternals()) return () => {};
  return listen<string>("misty://build", ({ payload }) => {
    const change = JSON.parse(payload) as BuildChange;
    if (change.area === area) changed(change.event);
  });
}
