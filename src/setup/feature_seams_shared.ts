import type { ComponentType } from "react";
import { lazyTool } from "@misty/ui";
import { accountResets } from "@/features/account";
import { withMobileAttachment } from "@/shared/platform/MobileSurface";
import { spacesGateway } from "@/features/agents";
import { soundPreviewPort } from "@/features/settings/sound_previews";
import {
  endCallsForAccountReset,
  previewSound,
  useActiveVoiceChannel,
  useCallSpeaking,
} from "@/features/voice";
import {
  artifactGateway,
  handoffGateway,
  voiceActivity,
  voiceChannelPage,
  resetSpacesAccountState,
  spaceRequest,
  nativeEditorsPort,
  spacesAPI,
  spaceChatPath,
  useSpacesStore,
  useProjectRepositoryStore,
  useAgentPaceStore,
  projectArtifacts,
  type ProjectPartProps,
} from "@/features/spaces";
import { loadCanvasRoutes } from "@/features/spaces/canvas/canvas_api";
import { lazyPart } from "@/shared/lib/LazyPart";

const VoiceChannelPage = lazyPart(() =>
  import("@/features/voice/calls/VoiceChannelPage").then((module) => module.VoiceChannelPage),
);
const ProjectArtifactsPage = lazyPart(() =>
  import("@/features/spaces/artifacts/ArtifactsPage").then(
    (module) => module.ArtifactsPage as ComponentType<ProjectPartProps>,
  ),
);

projectArtifacts.provide(ProjectArtifactsPage);

{
  const loadDocs = () =>
    import("@/features/spaces/docs/DocsPage").then((m) => ({ default: m.DocsPage }));
  const loadSlides = () =>
    import("@/features/spaces/slides/SlidesRoute").then((m) => ({ default: m.SlidesRoute }));
  const loadSheets = () =>
    import("@/features/spaces/sheets/SheetsRoute").then((m) => ({ default: m.SheetsRoute }));
  const loadCanvas = async () => {
    const [page] = await Promise.all([
      import("@/features/spaces/canvas/CanvasRoute"),
      loadCanvasRoutes(),
    ]);
    return { default: page.CanvasRoute };
  };
  const loadWhiteboard = () =>
    import("@/features/spaces/whiteboard/WhiteboardRoute").then((m) => ({
      default: m.WhiteboardRoute,
    }));
  nativeEditorsPort.provide({
    Docs: withMobileAttachment(lazyTool(loadDocs), { title: "Document" }),
    Slides: withMobileAttachment(lazyTool(loadSlides), { title: "Slides" }),
    Sheets: withMobileAttachment(lazyTool(loadSheets), { title: "Sheet" }),
    Canvas: withMobileAttachment(lazyTool(loadCanvas), { title: "Canvas" }),
    Whiteboard: withMobileAttachment(lazyTool(loadWhiteboard), { title: "Whiteboard" }),
    async preload(section: string) {
      if (section === "docs") await loadDocs();
      else if (section === "slides") await loadSlides();
      else if (section === "sheets") await loadSheets();
      else if (section === "canvas") await loadCanvas();
      else if (section === "whiteboard") await loadWhiteboard();
    },
  });
}

accountResets.listen(() => {
  endCallsForAccountReset();
  resetSpacesAccountState();
});

soundPreviewPort.provide(previewSound);

voiceActivity.provide({ useActiveVoiceChannel, useCallSpeaking });
voiceChannelPage.provide(VoiceChannelPage);

spacesGateway.provide({
  ...handoffGateway,
  ...artifactGateway,
  spaceRequest,
  conversations: spacesAPI.conversations,
  personalProjectFolder({ account, profile, spaceId }, projectId) {
    const links = useProjectRepositoryStore.getState();
    if (!links.owns(account, spaceId, profile) || !Object.hasOwn(links.byProjectId, projectId))
      return;
    return { folder: links.byProjectId[projectId], generation: links.generation };
  },
  chatPath: spaceChatPath,
  store: useSpacesStore,
  pace: useAgentPaceStore,
});
