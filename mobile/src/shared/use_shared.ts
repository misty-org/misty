import { useEffect } from "react";
import { useOnScreen } from "@/model/on_screen";
import { useShared } from "@/model/shared_store";

/** One shared workspace that is open, kept up to date with its chats and its queue. */
export function useSharedWorkspace(spaceId: string, id: string) {
  const workspaces = useShared((state) => state.bySpace[spaceId]);
  const problem = useShared((state) => state.problems[id] ?? state.problems[spaceId]);
  useOnScreen("shared workspace", id);
  useEffect(() => {
    const { load, loadChats, loadQueue } = useShared.getState();
    void load(spaceId);
    void loadChats(spaceId, id);
    void loadQueue(spaceId, id);
  }, [id, spaceId]);
  return { workspace: workspaces?.find((item) => item.id === id), loaded: Boolean(workspaces), problem };
}
