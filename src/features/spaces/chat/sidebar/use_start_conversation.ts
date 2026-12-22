import { useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";

import { refreshDirectory, socialAPI, useDirectory } from "@/features/spaces/messages";

export const directMessagePath = (id: string) => "/chats/" + encodeURIComponent(id);

export function useStartConversation(
  owner: string,
  open: (path: string) => void,
  windowKey?: () => string,
) {
  const [busyOwner, setBusyOwner] = useState("");
  const pending = useRef<symbol | null>(null);
  useEffect(() => {
    return () => {
      pending.current = null;
    };
  }, [owner]);

  async function create(ids: string[], title: string, confirmed: boolean) {
    if (pending.current || !owner || owner !== useDirectory.getState().owner) return;
    const side = windowKey?.();
    const request = Symbol();
    pending.current = request;
    const current = () =>
      pending.current === request &&
      side === windowKey?.() &&
      owner === useDirectory.getState().owner;
    setBusyOwner(owner);
    try {
      const dm = await socialAPI.create(ids, title, confirmed);
      if (!current()) return;
      await refreshDirectory();
      if (current()) open(directMessagePath(dm.id));
    } catch {
      if (current())
        notify({ message: "Couldn’t start this conversation. Try again.", tone: "error" });
    } finally {
      if (pending.current === request) {
        pending.current = null;
        setBusyOwner("");
      }
    }
  }
  return { busy: !!owner && busyOwner === owner, create };
}
