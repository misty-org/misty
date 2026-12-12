import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

export interface ProjectPartProps {
  spaceId: string;
  projectId: string;
  role?: "admin" | "member";
}

export const projectArtifacts =
  createPort<ComponentType<ProjectPartProps>>("the Project's artifacts");
