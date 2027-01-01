import { Phone, Video } from "lucide-react";
import type { ActionBarItem } from "@misty-ui/desktop";

export type ChatBarCalls = {
  disabled: boolean;
  videoDisabled?: boolean;
  start(video: boolean): void;
};

export function chatCallItems(calls?: ChatBarCalls): ActionBarItem[] {
  if (!calls) return [];
  return [
    {
      id: "voice-call",
      icon: Phone,
      label: "Voice call",
      priority: 6,
      disabled: calls.disabled,
      onSelect: () => calls.start(false),
    },
    {
      id: "video-call",
      icon: Video,
      label: "Video call",
      priority: 6,
      disabled: calls.disabled || Boolean(calls.videoDisabled),
      onSelect: () => calls.start(true),
    },
  ];
}
