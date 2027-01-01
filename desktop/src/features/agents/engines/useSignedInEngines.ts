import { useCachedResource } from "@api/cache/cachedResource";
import { cliAPI } from "@features/agents/engine-config/clis/api";
import { supportedGemini } from "@features/agents/engine-config/gemini";
import { listEngines } from "./enginesApi";

async function loadSignedInEngines(): Promise<string[]> {
  const engines = await listEngines();
  const checks = await Promise.all(
    engines
      .filter((engine) => engine.installed)
      .map(async (engine) => {
        if (engine.id === "gemini") return supportedGemini(engine.version) ? engine.id : null;
        const status = await cliAPI.signedIn(engine.id).catch(() => null);
        return status?.signedIn === true ? engine.id : null;
      }),
  );
  return checks.filter((id): id is string => Boolean(id));
}

export function useSignedInEngines(): string[] {
  return (
    useCachedResource("engines/signed-in", loadSignedInEngines, { persist: "device" }).data ?? []
  );
}
