import { useEffect } from "react";
import { listenForThreadEvents } from "./thread_events";
import { useMoveLocalChats } from "./use_move_local_chats";

export function ChannelThreadsBridge() {
  useEffect(() => listenForThreadEvents(), []);
  useMoveLocalChats();
  return null;
}
