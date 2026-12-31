import { RotateCw } from "lucide-react";
import type { ReactNode } from "react";
import { ErrorState, PaneLoading } from "@misty-ui/desktop";
import { useChatFolder } from "@/features/agents/shared-folders/chatFolder";

export function PaneFolder(props: { conversationId: string; children(folder: string): ReactNode }) {
  const { folder, loaded, failed, retry } = useChatFolder(props.conversationId);
  if (failed)
    return (
      <ErrorState
        title="Couldn't read the chat's folder"
        line="Something went wrong on this device. Try again in a moment."
        action={{ label: "Try again", icon: RotateCw, onClick: retry }}
      />
    );
  if (!loaded || !folder) return <PaneLoading label="Loading the chat's folder" />;
  return <>{props.children(folder)}</>;
}
