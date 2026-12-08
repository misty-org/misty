import { openSettings, type SettingsSection } from "@/features/settings";
import { openExploreEvent, requestOpenExplore } from "@/shared/lib/open_explore";
import { requestOpenProjects } from "@/shared/lib/open_projects";

export type AgentsHubPage = "agents" | "clis" | "channels" | "apps";

export const agentsHubSections: Partial<Record<AgentsHubPage, SettingsSection>> = {
  clis: "engines-clis",
  channels: "engines-channels",
};

export const openAgentsPageEvent = openExploreEvent;

export function openAgentsPage(tab = "apps") {
  requestOpenExplore(tab);
}

export function openAgentsHub(page: AgentsHubPage = "agents") {
  if (page === "agents") requestOpenProjects();
  else if (page === "apps") openAgentsPage("apps");
  else openSettings(agentsHubSections[page]);
}
