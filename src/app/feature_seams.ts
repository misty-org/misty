import type { ComponentType, ReactNode } from "react";
import { accountResets, deviceDataErasers, setupFlow } from "@/features/account";
import { MistyMarkdown, provideExploreApps, resetAiSurfaceAccountState } from "@/features/agents";
import { engineConfigHost } from "@/features/engine-config/host";
import { dockLeaves, spacesDirectory, useWorkspaceStore } from "@/features/app-windows";
import { shortcutScope } from "@/features/shortcuts";
import type { ShortcutScope } from "@/shared/shortcuts/shortcut_types";
import { projectNames, spacesGateway } from "@/features/agents";
import { browserLibrary } from "@/features/browser";
import { callsForApps, endCallsForAccountReset } from "@/features/direct";
import { setupStepCopy, useSetupStepDone, useSetupSteps } from "@/features/onboarding";
import {
  artifactGateway,
  catalogLogoUrl,
  handoffGateway,
  appCallsHost,
  voiceChannelPage,
  resetSpacesAccountState,
  spaceRequest,
  useExploreInstalledApps,
  useSpacesStore,
  projectArtifacts,
  projectMemory,
  projectNameIn,
  type ProjectPartProps,
} from "@/features/spaces";
import { lazyPart } from "./LazyPart";

type ProjectMemoryProps = ProjectPartProps & { name: string; mark: ReactNode };

const ProjectArtifactsPage = lazyPart(() =>
  import("@/features/spaces/artifacts/ArtifactsPage").then(
    (module) => module.ArtifactsPage as ComponentType<ProjectPartProps>,
  ),
);
const ProjectMemoryDialog = lazyPart(() =>
  import("@/features/agents/memory/ProjectMemory").then(
    (module) => module.ProjectMemory as ComponentType<ProjectMemoryProps>,
  ),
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

projectArtifacts.provide(ProjectArtifactsPage);
projectMemory.provide(ProjectMemoryDialog);
projectNames.provide(projectNameIn);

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
});

provideExploreApps({ useExploreInstalledApps, catalogLogoUrl });
