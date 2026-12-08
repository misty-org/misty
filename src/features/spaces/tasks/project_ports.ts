import type { ComponentType, ReactNode } from "react";
import { createPort } from "@/shared/lib/seams";

export interface ProjectPartProps {
  spaceId: string;
  projectId: string;
  role?: "admin" | "member";
}

export const projectMemory = createPort<ComponentType<ProjectPartProps & { name: string; mark: ReactNode }>>(
  "the Project's memory",
);
export const projectArtifacts = createPort<ComponentType<ProjectPartProps>>("the Project's artifacts");
