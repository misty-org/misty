import type { repositoryForgeAPI, skillsAndProjectAPI } from "@/features/agents/project_repository";
import type { ProjectRepositoryViews } from "./ProjectRepositoryViews";
import type { ComponentType, ComponentProps } from "react";
import { createPort } from "@/shared/lib/seams";

export const taskDispatchPort = createPort<{
  confirmAndQueueTaskDispatch: typeof import("./task_dispatch").confirmAndQueueTaskDispatch;
  getLastCheckouts: typeof import("./task_dispatch").getLastCheckouts;
  listSessions(): { sessionId: string; agentName: string; workspaceName: string }[];
}>("desktop task dispatch");

export interface ProjectPartProps {
  spaceId: string;
  projectId: string;
  role?: "admin" | "member";
}

export const projectArtifacts =
  createPort<ComponentType<ProjectPartProps>>("the Project's artifacts");

// The phone can manage the Space's repository URL. Local Git, scripts and
// reviewing a checkout require the desktop provider.
export const projectRepositoryPort = createPort<{
  Views: ComponentType<ComponentProps<typeof ProjectRepositoryViews>>;
  remoteInfo: typeof repositoryForgeAPI.remoteInfo;
  clone: typeof repositoryForgeAPI.clone;
  readMistyJson: typeof skillsAndProjectAPI.readMistyJson;
  runMistyJsonScript: typeof skillsAndProjectAPI.runMistyJsonScript;
}>("local project repository");
