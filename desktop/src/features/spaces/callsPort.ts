import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

interface VoiceActivity {
  useActiveVoiceChannel(): { spaceId: string; channelId: string } | undefined;
  useCallSpeaking(): string[];
}

/** Voice sits above Spaces, so the sidebar reads the current call through this port. */
export const voiceActivity = createPort<VoiceActivity>("Voice activity");

export const voiceChannelPage =
  createPort<ComponentType<{ spaceId: string; channelId: string; workspaceTabId?: string }>>(
    "Voice channel page",
  );

export const callStageView = createPort<ComponentType>("Call stage view");
