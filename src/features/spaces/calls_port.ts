import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

export interface WindowCall {
  spaceId: string;
  channelId: string;
  micOn: boolean;
  live?: boolean;
  deafened?: boolean;
}

type SpaceCallsHost = {
  current(): WindowCall | null;
  subscribe(listener: () => void): () => void;
  join(
    channel: { spaceId: string; channelId: string; name: string },
    options?: { muted?: boolean },
  ): Promise<void>;
  leave(): void;
  setMuted(muted: boolean): void;
};

export const spaceCallsHost = createPort<SpaceCallsHost>("App calls");

export const voiceChannelPage =
  createPort<ComponentType<{ spaceId: string; channelId: string; workspaceTabId?: string }>>(
    "Voice channel page",
  );
