import { useEffect } from "react";
import { checkoutFilesChanged } from "@/shared/lib/checkoutUpdates";
import { parseRemoteFolder } from "@misty/work/project/remoteFolder";
import { onAnyFileSaved } from "./workspaceDrafts";
import { watchWorkspace } from "./workspaceFilesHelpers";

/** An agent or a build can write all the time. The page reads the project again this often. */
const EVERY_MS = 1500;
const RETRY_MS = 6000;

function start(account: string, root: string, changed: () => void): () => void {
  let stopped = false;
  let missed = false;
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let retry: ReturnType<typeof setTimeout> | undefined;
  const tell = () => {
    if (stopped || timer) return;
    if (document.visibilityState === "hidden") {
      missed = true;
      return;
    }
    timer = setTimeout(
      () => {
        timer = undefined;
        last = Date.now();
        changed();
      },
      Math.max(0, last + EVERY_MS - Date.now()),
    );
  };
  const shown = () => {
    if (!missed || document.visibilityState === "hidden") return;
    missed = false;
    tell();
  };
  document.addEventListener("visibilitychange", shown);
  const done = () => {
    stopped = true;
    clearTimeout(timer);
    clearTimeout(retry);
    document.removeEventListener("visibilitychange", shown);
  };

  // Another computer doesn't say when its files change, so look after a save and on return.
  if (parseRemoteFolder(root)) {
    const unlisten = onAnyFileSaved((path) => {
      if (path.startsWith(root)) tell();
    });
    window.addEventListener("focus", tell);
    return () => {
      done();
      unlisten();
      window.removeEventListener("focus", tell);
    };
  }

  const id = crypto.randomUUID();
  const wait = async () => {
    while (!stopped) {
      const signal = await watchWorkspace(account, root, id).catch(() => undefined);
      if (stopped || signal === "cancelled") return;
      if (signal === "changed") tell();
      if (!signal) {
        retry = setTimeout(() => void wait(), RETRY_MS);
        return;
      }
    }
  };
  void wait();
  return () => {
    done();
    void watchWorkspace(account, root, id, true).catch(() => {});
  };
}

const watches = new Map<string, { views: number; names: Map<string, number>; stop: () => void }>();

/** Keeps what shows `checkout` current while its files change. `root` is its folder on disk. */
export function useWatchedCheckout(
  account: string,
  checkout: string | undefined,
  root: string | undefined,
) {
  useEffect(() => {
    if (!account || !checkout || !root) return;
    const key = JSON.stringify([account, root]);
    // Work and Editor can show the same folder at once, and one watch is enough for both.
    let watch = watches.get(key);
    if (!watch) {
      const names = new Map<string, number>();
      const stop = start(account, root, () => {
        for (const name of names.keys()) checkoutFilesChanged(name);
      });
      watch = { views: 0, names, stop };
      watches.set(key, watch);
    }
    const { names } = watch;
    const mine = new Set([checkout, root]);
    watch.views += 1;
    for (const name of mine) names.set(name, (names.get(name) ?? 0) + 1);
    return () => {
      for (const name of mine) {
        const left = (names.get(name) ?? 1) - 1;
        if (left) names.set(name, left);
        else names.delete(name);
      }
      watch.views -= 1;
      if (watch.views) return;
      watches.delete(key);
      watch.stop();
    };
  }, [account, checkout, root]);
}
