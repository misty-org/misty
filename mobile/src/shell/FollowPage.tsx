import { useEffect } from "react";
import { useChats } from "@/model/chatStore";
import { useLibrary } from "@/model/libraryStore";
import { useStore } from "@/model/store";
import { useTasks } from "@/model/taskStore";
import { spaceOfPage } from "./spaceOfPage";

/** Opens the Space of the page that was opened, wherever it was opened from: a link, a notification, the search or another page. It draws nothing. */
export function FollowPage({ route }: { route: { key: string; name: string; params?: object } | undefined }) {
  const chats = useChats((state) => state.chats);
  const spaces = useChats((state) => state.spaces);
  const teams = useTasks((state) => state.teams);
  const files = useLibrary((state) => state.files);
  const conversations = useStore((state) => state.conversations);
  const workspaces = useStore((state) => state.workspaces);
  const space = route && spaceOfPage(route, { chats, teams, files, conversations, workspaces });
  const known = spaces.some((item) => item.id === space);
  const key = route?.key;
  useEffect(() => {
    if (space && known) useChats.getState().openSpace(space);
  }, [key, known, space]);
  return null;
}
