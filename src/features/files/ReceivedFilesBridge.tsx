import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { notify } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { disk } from "./api/disk";

const RECEIVED_EVENT = "misty://files-received";
const GATHER_MS = 1500;

interface Received {
  from: string;
  path: string;
}

export function ReceivedFilesBridge() {
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const waiting = new Map<string, { paths: string[]; timer: ReturnType<typeof setTimeout> }>();
    const show = (from: string) => {
      const gathered = waiting.get(from);
      waiting.delete(from);
      if (!gathered?.paths.length) return;
      const count = gathered.paths.length;
      const last = gathered.paths[count - 1];
      notify({
        message:
          count === 1
            ? `A file from ${from} is in Downloads`
            : `${count} files from ${from} are in Downloads`,
        action: { label: "Show", onSelect: () => void disk.reveal(last).catch(() => undefined) },
      });
    };
    const stop = listen<Received>(RECEIVED_EVENT, ({ payload }) => {
      const gathered = waiting.get(payload.from);
      if (gathered) clearTimeout(gathered.timer);
      waiting.set(payload.from, {
        paths: [...(gathered?.paths ?? []), payload.path],
        timer: setTimeout(() => show(payload.from), GATHER_MS),
      });
    });
    return () => {
      for (const gathered of waiting.values()) clearTimeout(gathered.timer);
      void stop.then((unlisten) => unlisten());
    };
  }, []);
  return null;
}
