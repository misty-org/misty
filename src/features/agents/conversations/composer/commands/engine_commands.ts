import { engineCatalog, type EngineCatalog } from "@/features/agents/engines/engines_api";

const catalogs = new Map<string, Promise<EngineCatalog>>();

export function catalogFor(engine: string, folder: string) {
  const key = `${engine}\n${folder}`;
  let pending = catalogs.get(key);
  if (!pending) {
    pending = engineCatalog(engine, folder).catch(() => ({ commands: [], skills: [] }));
    catalogs.set(key, pending);
    setTimeout(() => catalogs.delete(key), 60_000);
  }
  return pending;
}
