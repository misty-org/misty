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
} from "@/features/spaces";
import { loadPageRoutes } from "@/features/spaces/page_setup";
import { lazyPart } from "@/shared/lib/LazyPart";

const VoiceChannelPage = lazyPart(() =>
  import("@/features/voice/calls/VoiceChannelPage").then((module) => module.VoiceChannelPage),
);

{
  const loadDocs = () =>
    import("@/features/spaces/docs/DocsPage").then((m) => ({ default: m.DocsPage }));
  const loadSlides = () =>
    import("@/features/spaces/slides/SlidesRoute").then((m) => ({ default: m.SlidesRoute }));
  const loadSheets = () =>
    import("@/features/spaces/sheets/SheetsRoute").then((m) => ({ default: m.SheetsRoute }));
  const loadPage = async () => {
    const [page] = await Promise.all([
      import("@/features/spaces/page/PageRoute"),
      loadPageRoutes(),
    ]);
    return { default: page.PageRoute };
  };
  const loadFile = () =>
    import("@/features/spaces/file/FilePage").then((m) => ({ default: m.FilePage }));
  const loadWhiteboard = () =>
    import("@/features/spaces/whiteboard/WhiteboardRoute").then((m) => ({
      default: m.WhiteboardRoute,
    }));
  nativeEditorsPort.provide({
    Docs: withMobileAttachment(lazyTool(loadDocs), { title: "Document" }),
    Slides: withMobileAttachment(lazyTool(loadSlides), { title: "Slides" }),
    Sheets: withMobileAttachment(lazyTool(loadSheets), { title: "Sheet" }),
    Page: withMobileAttachment(lazyTool(loadPage), { ownsMobileChrome: true }),
    File: withMobileAttachment(lazyTool(loadFile), { ownsMobileChrome: true }),
    Whiteboard: withMobileAttachment(lazyTool(loadWhiteboard), {
      ownsMobileChrome: true,
    }),
    async preload(section: string) {
      if (section === "docs") await loadDocs();
      else if (section === "slides") await loadSlides();
      else if (section === "sheets") await loadSheets();
      else if (section === "page") await loadPage();
      else if (section === "file") await loadFile();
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
