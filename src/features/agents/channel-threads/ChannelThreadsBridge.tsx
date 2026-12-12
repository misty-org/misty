import { useEffect } from "react";
import { listenForThreadEvents } from "./thread_events";
import { useMoveLocalChats } from "./use_move_local_chats";
import { useMoveLocalChannels } from "@/features/agents/local-channels/use_move_local_channels";

export function ChannelThreadsBridge() {
  useEffect(() => listenForThreadEvents(), []);
  useMoveLocalChats();
  useMoveLocalChannels();
  return null;
}
