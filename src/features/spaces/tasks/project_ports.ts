import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

export interface ProjectPartProps {
  spaceId: string;
  projectId: string;
  role?: "admin" | "member";
}

export const projectAgents = createPort<ComponentType<ProjectPartProps>>("the Project's agents");
export const projectBranches = createPort<ComponentType<ProjectPartProps>>("the Project's branches");
export const projectMemory = createPort<ComponentType<ProjectPartProps>>("the Project's memory");
export const projectArtifacts = createPort<ComponentType<ProjectPartProps>>("the Project's artifacts");
export const projectSharedChats = createPort<ComponentType<ProjectPartProps>>("the Project's shared chats");
