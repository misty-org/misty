import type { ComponentType, ReactNode } from "react";
import { createPort } from "@/shared/lib/seams";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";

export interface AgentChannelPageProps {
  spaceId: string;
  channel: SpaceConversation;
  threadId?: string;
}

export interface ProjectStartsHandle {
  ask(prompt: string): void;
  dialog: ReactNode;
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

export const projectStartsPort =
  createPort<(spaceId: string, projectId: string) => ProjectStartsHandle>("projectStarts");

export const openAgentThreadPort =
  createPort<(agentId: string, threadId?: string) => void>("openAgentThread");

export const startTaskThreadPort = createPort<
  (input: { agentId: string; title: string; instruction: string }) => Promise<string>
>("startTaskThread");

export const nativeEditorsPort = createPort<NativeEditorsBundle>("nativeEditors");

export const blankOfficeFilesPort = createPort<BlankOfficeFiles>("blankOfficeFiles");

const emptyProjectStarts: ProjectStartsHandle = {
  ask: () => undefined,
  dialog: null,
};

export function useProjectStartsSafe(spaceId: string, projectId: string): ProjectStartsHandle {
  const hook = projectStartsPort.maybe();
  return hook ? hook(spaceId, projectId) : emptyProjectStarts;
}
