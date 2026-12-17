import type { ComponentType } from "react";
import { lazyTool } from "@misty/ui";
import { accountResets } from "@/features/account";
import { withMobileAttachment } from "@/shared/platform/MobileSurface";
import { projectNames, spaceChatParts, spacesGateway } from "@/features/agents";
import { soundPreviewPort } from "@/features/settings/sound_previews";
import { callsForApps, endCallsForAccountReset, previewSound } from "@/features/voice";
import {
  artifactGateway,
  handoffGateway,
  appCallsHost,
  voiceChannelPage,
  resetSpacesAccountState,
  spaceRequest,
  spaceCan,
  nativeEditorsPort,
  spacesAPI,
  spaceChatPath,
  useSpacesStore,
  useProjectRepositoryStore,
  useAgentPaceStore,
  projectArtifacts,
  projectNameIn,
  type ProjectPartProps,
  ChatAvatar,
  ChatMemberList,
  ChatSearchBox,
  ChatThreadsHeader,
  PinnedHeaderBar,
  chatBarActions,
  chatMembersItem,
  chatMuteItem,
  chatPinnedItem,
  chatThreadsItem,
  useMemberPicture,
  useSpaceChatTyping,
} from "@/features/spaces";
import { lazyPart } from "./LazyPart";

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
  const loadCanvas = () =>
    import("@/features/spaces/canvas/CanvasRoute").then((m) => ({ default: m.CanvasRoute }));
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

projectNames.provide(projectNameIn);
soundPreviewPort.provide(previewSound);

appCallsHost.provide(callsForApps);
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
  canCreatePrivateChannel: (spaceId) => {
    const { spaces, referenceOnly } = useSpacesStore.getState();
    return (
      !referenceOnly &&
      spaceCan(
        spaces.find((space) => space.id === spaceId),
        "channels.create_single",
      )
    );
  },
  createConversation: spacesAPI.createConversation,
  chatPath: spaceChatPath,
  store: useSpacesStore,
  pace: useAgentPaceStore,
});

spaceChatParts.provide({
  ChatAvatar,
  ChatMemberList,
  ChatSearchBox,
  ChatThreadsHeader,
  PinnedHeaderBar,
  chatBarActions,
  chatMembersItem,
  chatMuteItem,
  chatPinnedItem,
  chatThreadsItem,
  useMemberPicture,
  useChatTyping: useSpaceChatTyping,
});
