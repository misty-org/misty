import { createPort } from "@/shared/lib/seams";

export const projectNames = createPort<(spaceId: string, projectId: string) => Promise<string>>(
  "the name of a Space's Project",
);
