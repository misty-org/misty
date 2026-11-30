import { useMemo } from "react";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { useRegistry } from "@/native/registry";

export type EngineInstallRoute = "maker-build" | "npm" | "script" | "none";

export interface CatalogEngine {
  id: string;
  name: string;
  maker?: string;
  source?: string;
  install: { route: EngineInstallRoute; npm?: string; windows?: string };
}

export function useRegistryEngines(): readonly CatalogEngine[] {
  const engines = useRegistry((state) => state.engines) as readonly CatalogEngine[];
  return useMemo(
    () => OFFERED_ENGINES.flatMap((id) => engines.filter((engine) => engine.id === id)),
    [engines],
  );
}

export function useRegistryEngineIds(): readonly string[] {
  const engines = useRegistryEngines();
  return useMemo(() => engines.map((engine) => engine.id), [engines]);
}

export function installRouteText(route: EngineInstallRoute): string {
  switch (route) {
    case "maker-build":
      return "Maker's build";
    case "npm":
      return "npm";
    case "script":
      return "Maker's script";
    case "none":
      return "Not through Misty";
  }
}

export function engineMatches(engine: CatalogEngine, query: string): boolean {
  const words = query.trim().toLowerCase();
  if (!words) return true;
  return `${engine.name} ${engine.maker ?? ""}`.toLowerCase().includes(words);
}
