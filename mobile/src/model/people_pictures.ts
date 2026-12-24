import { Directory, File, Paths } from "expo-file-system";
import { useEffect, useState } from "react";
import * as engine from "../../modules/session";
import { currentApiBase } from "./server";

const folder = new Directory(Paths.cache, "people");
const coming = new Map<string, Promise<string | undefined>>();
const here = new Map<string, string>();

/** A picture, kept on this phone. Without one, or if it can't be had, a drawn face takes its place. */
function fetchPicture(key: string, path: string): Promise<string | undefined> {
  const asked = coming.get(key);
  if (asked) return asked;
  const work = (async () => {
    const file = new File(folder, `${key}.png`);
    if (!file.exists) {
      if (!folder.exists) folder.create({ intermediates: true, idempotent: true });
      const answer = await engine.request(currentApiBase(), path, { saveTo: file.uri }).catch(() => undefined);
      if (answer?.status !== 200) return undefined;
    }
    here.set(key, file.uri);
    return file.uri;
  })().finally(() => coming.delete(key));
  coming.set(key, work);
  return work;
}

function useKept(key: string, path: string | undefined) {
  const [found, setFound] = useState<{ key: string; uri?: string }>();
  useEffect(() => {
    if (!path || here.has(key)) return;
    let shown = true;
    void fetchPicture(key, path).then((uri) => shown && setFound({ key, uri }));
    return () => void (shown = false);
  }, [key, path]);
  return path ? (here.get(key) ?? (found?.key === key ? found.uri : undefined)) : undefined;
}

export const usePicture = (id: string, version: number | undefined) => useKept(`${id}-${version}`, version ? `/people/${encodeURIComponent(id)}/avatar?v=${version}` : undefined);
export const useSpacePicture = (id: string, version: number | undefined) => useKept(`space-${id}-${version}`, version ? `/spaces/${encodeURIComponent(id)}/avatar?v=${version}` : undefined);

/** Takes the kept pictures off this phone, except the ones that are given. They are asked for again when they are shown. */
export function forgetPictures(except: readonly (string | undefined)[] = []) {
  const kept = new Set(except.map((uri) => uri?.split("/").pop()));
  here.clear();
  if (folder.exists) for (const item of folder.list()) if (!kept.has(item.name)) item.delete();
}
