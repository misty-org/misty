import type { repositoryForgeAPI, skillsAndProjectAPI } from "@/features/agents/project_repository";
import type { ProjectRepositoryViews } from "./ProjectRepositoryViews";
import type { WorkbenchTrackerInbox } from "@/features/spaces/tasks/trackers/TrackerInbox";
import type { ComponentType, ComponentProps } from "react";
import { createPort } from "@/shared/lib/seams";

// The phone can manage the Space's repository URL. Local Git, scripts and
// reviewing a checkout require the desktop provider.
export const projectRepositoryPort = createPort<{
  Views: ComponentType<ComponentProps<typeof ProjectRepositoryViews>>;
  /** The issues or pull requests of several teams in one list. */
  Inbox: ComponentType<ComponentProps<typeof WorkbenchTrackerInbox>>;
  remoteInfo: typeof repositoryForgeAPI.remoteInfo;
  clone: typeof repositoryForgeAPI.clone;
  readMistyJson: typeof skillsAndProjectAPI.readMistyJson;
  runMistyJsonScript: typeof skillsAndProjectAPI.runMistyJsonScript;
}>("local team repository");
