import { openSettings, type SettingsSection } from "@/features/settings";
import { requestOpenProjects } from "@/shared/lib/open_projects";

export type AgentsHubPage = "agents" | "clis" | "channels";

export const agentsHubSections: Partial<Record<AgentsHubPage, SettingsSection>> = {
  clis: "engines-clis",
  channels: "engines-channels",
};

export function openAgentsHub(page: AgentsHubPage = "agents") {
  if (page === "agents") requestOpenProjects();
  else openSettings(agentsHubSections[page]);
}
