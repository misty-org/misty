import type { useComputerKit } from "@/features/agents";
import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";

export interface AgentChannelPageProps {
  spaceId: string;
  channel: SpaceConversation;
  threadId?: string;
}

export interface NativeEditorProps {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}

export interface NativeEditorsBundle {
  Docs: ComponentType<NativeEditorProps>;
  Slides: ComponentType<NativeEditorProps>;
  Sheets: ComponentType<NativeEditorProps>;
  Canvas: ComponentType<NativeEditorProps>;
  Whiteboard: ComponentType<NativeEditorProps>;
  preload(section: string): Promise<void>;
}

export interface BlankOfficeFiles {
  createBlankDocxBytes(): Promise<Uint8Array>;
  createBlankXlsxBytes(): Promise<Uint8Array>;
  createBlankPptxBytes(): Promise<Uint8Array>;
}

export const agentChannelPagePort =
  createPort<ComponentType<AgentChannelPageProps>>("agentChannelPage");

export const openAgentThreadPort =
  createPort<(agentId: string, threadId?: string) => void>("openAgentThread");

export const startTaskThreadPort =
  createPort<(input: { agentId: string; title: string; instruction: string }) => Promise<string>>(
    "startTaskThread",
  );

export const nativeEditorsPort = createPort<NativeEditorsBundle>("nativeEditors");

export const blankOfficeFilesPort = createPort<BlankOfficeFiles>("blankOfficeFiles");

// The desktop Hub owns local terminals, native windows, and the CLI runner.
// The phone opens its existing Projects or assistant channel for these routes.
export const desktopHubPort = createPort<{
  Page: ComponentType<{ spaceId: string }>;
  preload(): Promise<unknown>;
}>("desktop Hub");

export const computerKitPort = createPort<typeof useComputerKit>("local agent tools");

export const librarySpaceSwitcherPort =
  createPort<ComponentType<{ spaceId: string }>>("library space switcher");
