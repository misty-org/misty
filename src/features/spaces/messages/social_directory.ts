import { useEffect } from "react";
import { create } from "zustand";
import { onRealtimeConnection, onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { readAPISessionGeneration } from "@/api/client";
import { socialAPI, type Friends, type Direct } from "./social_api";
import { pruneDirectDrafts } from "./use_direct_draft";

interface Directory {
  owner: string;
  friends?: Friends;
  conversations?: Direct[];
  error?: boolean;
  revision: number;
}
export const useDirectory = create<Directory>(() => ({ owner: "", revision: 0 }));
let pending: AbortController | undefined;
export function resetDirectory(owner = "") {
  pending?.abort();
  pending = undefined;
  pruneDirectDrafts();
  useDirectory.setState({ owner, revision: 0 }, true);
}
export async function refreshDirectory() {
  const { owner } = useDirectory.getState();
  if (!owner) return;
  pending?.abort();
  const request = new AbortController();
  pending = request;
  try {
    const [friends, rooms] = await Promise.all([
      socialAPI.friends(request.signal),
      socialAPI.dms(request.signal),
    ]);
    if (request.signal.aborted) return;
    if (
      !Array.isArray(friends?.friends) ||
      !Array.isArray(friends?.incoming) ||
      !Array.isArray(friends?.outgoing) ||
      !Array.isArray(rooms?.conversations) ||
      !rooms.conversations.every((dm) => Array.isArray(dm?.members))
    )
      throw new Error("Messages unavailable");
    pruneDirectDrafts(rooms.conversations);
    useDirectory.setState((state) => ({
      friends,
      conversations: rooms.conversations,
      error: false,
      revision: state.revision + 1,
    }));
  } catch {
    if (!request.signal.aborted)
      useDirectory.setState({ friends: undefined, conversations: undefined, error: true });
  } finally {
    if (pending === request) pending = undefined;
  }
}

export function useDirectorySync(account: string) {
  const owner = directoryOwner(account);
  useEffect(() => {
    if (!owner) return;
    resetDirectory(owner);
    let timer = 0;
    const queue = () => {
      if (!timer)
        timer = window.setTimeout(() => {
          timer = 0;
          void refreshDirectory();
        }, 120);
    };
    const off = onRealtimeMessage("control", (event) => {
      if (event.action === "direct.changed" || event.action === "friends.changed") queue();
    });
    const connected = onRealtimeConnection((id) => {
      if (id) queue();
    });
    const foreground = () => {
      if (document.visibilityState === "visible") queue();
    };
    void refreshDirectory();
    window.addEventListener("focus", foreground);
    window.addEventListener("online", queue);
    document.addEventListener("visibilitychange", foreground);
    return () => {
      off();
      connected();
      window.clearTimeout(timer);
      window.removeEventListener("focus", foreground);
      window.removeEventListener("online", queue);
      document.removeEventListener("visibilitychange", foreground);
      resetDirectory();
    };
  }, [owner]);
}
function directoryOwner(account: string) {
  return account && account + ":" + readAPISessionGeneration();
}

const empty: Directory = { owner: "", revision: 0 };

export function useAccountDirectory(account: string) {
  const owner = directoryOwner(account);
  return useDirectory((state) => (owner && state.owner === owner ? state : empty));
}
