import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

export interface LocalAgentThread {
  id: string;
  title: string;
  workingDir: string;
  engineId: string;
  engineSessionId: string | null;
  main: boolean;
  createdAt: string;
  folderExists: boolean;
}

export interface LocalAgentChannel {
  id: string;
  spaceId: string;
  categoryId: string | null;
  title: string;
  engineId: string;
  position: number;
  createdAt: string;
  threads: LocalAgentThread[];
}

export interface LocalAgentMessage {
  id: string;
  seq: number;
  kind: "person" | "agent";
  contentJson: string;
  createdAt: string;
}

export const localChannelsAPI = {
  spaces: () =>
    hasTauriInternals() ? invoke<string[]>("local_agent_channels_spaces") : Promise.resolve([]),
  list: (spaceId: string, account: string) =>
    invoke<LocalAgentChannel[]>("local_agent_channels_list", { spaceId, account }),
  messages: (threadId: string) =>
    invoke<LocalAgentMessage[]>("local_agent_thread_messages", { threadId }),
  forget: (channelId: string) => invoke<void>("local_agent_channel_forget", { channelId }),
};
