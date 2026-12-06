import type { ComponentType } from "react";
import { accountResets, deviceDataErasers, setupFlow } from "@/features/account";
import {
  filesPage,
  MistyMarkdown,
  provideExploreApps,
  resetAiSurfaceAccountState,
  watchAllRunEvents,
} from "@/features/agents";
import { engineConfigHost } from "@/features/engine-config/host";
import { dockLeaves, spacesDirectory, useWorkspaceStore } from "@/features/app-windows";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcut_types";
import { projectNames, spaceServerOnline, spacesGateway } from "@/features/agents";
import { browserLibrary } from "@/features/browser";
import { callsForApps, endCallsForAccountReset } from "@/features/direct";
import { setupStepCopy, useSetupStepDone, useSetupSteps } from "@/features/onboarding";
import {
  artifactGateway,
  catalogLogoUrl,
  FilesPage,
  handoffGateway,
  appCallsHost,
  voiceChannelPage,
  resetSpacesAccountState,
  spaceRequest,
  startFilesReveal,
  useExploreInstalledApps,
  useSpacesStore,
  projectAgents,
  projectArtifacts,
  projectBranches,
  projectMemory,
  projectSharedChats,
  projectNameIn,
  useSpacesConnection,
  type ProjectPartProps,
} from "@/features/spaces";
import { lazyPart } from "./LazyPart";
import { ProjectAgents } from "./layouts/DesktopLayout/ProjectAgents";

const ProjectArtifactsPage = lazyPart(() =>
  import("@/features/spaces/artifacts/ArtifactsPage").then(
    (module) => module.ArtifactsPage as ComponentType<ProjectPartProps>,
  ),
);
const ProjectBranchesPage = lazyPart(() =>
  import("@/features/spaces/tasks/ProjectBranches").then((module) => module.ProjectBranches),
);
const ProjectMemoryPage = lazyPart(() =>
  import("@/features/agents/memory/ProjectMemory").then((module) => module.ProjectMemory),
);
const ProjectSharedChatsPage = lazyPart(() =>
  import("@/features/agents/snapshots/SharedChats").then((module) => module.SharedChats),
);
const VoiceChannelPage = lazyPart(() =>
  import("@/features/direct/calls/VoiceChannelPage").then((module) => module.VoiceChannelPage),
);
const SetupStepBody = lazyPart(() =>
  import("@/features/onboarding/setup/SetupSteps").then((module) => module.SetupStepBody),
);

accountResets.listen((previousAccountId) => {
  endCallsForAccountReset();
  resetSpacesAccountState();
  resetAiSurfaceAccountState(previousAccountId);
});

deviceDataErasers.listen(async () => {
  await browserLibrary.clearWebsiteData({ kinds: ["cookies", "cache"], since: 0 });
});

setupFlow.provide({
  stepCopy: setupStepCopy,
  useSteps: useSetupSteps,
  StepBody: SetupStepBody,
  useStepDone: useSetupStepDone,
});

spacesDirectory.provide(useSpacesStore);

filesPage.provide(FilesPage);
projectAgents.provide(ProjectAgents);
projectArtifacts.provide(ProjectArtifactsPage);
projectBranches.provide(ProjectBranchesPage);
projectMemory.provide(ProjectMemoryPage);
projectSharedChats.provide(ProjectSharedChatsPage);
projectNames.provide(projectNameIn);
spaceServerOnline.provide(() => useSpacesConnection((state) => state.state === "connected"));
startFilesReveal();

appCallsHost.provide(callsForApps);
voiceChannelPage.provide(VoiceChannelPage);

spacesGateway.provide({
  ...handoffGateway,
  ...artifactGateway,
  spaceRequest,
});

function focusedShortcutScope(): ShortcutScope {
  const { layout } = useWorkspaceStore.getState();
  const pane = dockLeaves(layout.root).find((candidate) => candidate.id === layout.focusedPaneId);
  const tab = pane?.views.find((candidate) => candidate.id === pane.activeViewId);
  switch (tab?.surfaceId) {
    case "space":
      return "tool:space";
    default:
      return "workspace";
  }
}

shortcutScope.provide(focusedShortcutScope);

engineConfigHost.provide({
  Markdown: MistyMarkdown,
  watchRunEvents: watchAllRunEvents,
});

provideExploreApps({ useExploreInstalledApps, catalogLogoUrl });
