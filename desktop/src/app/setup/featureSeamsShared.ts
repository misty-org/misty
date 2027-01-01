import { lazyTool } from "@misty-ui/desktop";
import { accountResets } from "@features/account";
import { soundPreviewPort } from "@features/settings/soundPreviews";
import {
  endCallsForAccountReset,
  previewSound,
  useActiveVoiceChannel,
  useCallSpeaking,
} from "@features/spaces/voice";
import {
  callStageView,
  voiceActivity,
  voiceChannelPage,
  resetSpacesAccountState,
  nativeEditorsPort,
} from "@features/spaces";
import { loadPageRoutes } from "@features/spaces/pageSetup";
import { loadCallView, loadVoiceChannelPage } from "@features/spaces/lazyParts";
import { lazyPart } from "@shared/lib/LazyPart";

const VoiceChannelPage = lazyPart(() =>
  loadVoiceChannelPage().then((module) => module.VoiceChannelPage),
);
const CallStageView = lazyPart(() =>
  loadCallView().then((module) => module.CallStageView),
);

{
  const loadDocs = () =>
    import("@features/spaces/docs/DocsPage").then((m) => ({ default: m.DocsPage }));
  const loadSlides = () =>
    import("@features/spaces/slides/SlidesRoute").then((m) => ({ default: m.SlidesRoute }));
  const loadSheets = () =>
    import("@features/spaces/sheets/SheetsRoute").then((m) => ({ default: m.SheetsRoute }));
  const loadPage = async () => {
    const [page] = await Promise.all([
      import("@features/spaces/page/PageRoute"),
      loadPageRoutes(),
    ]);
    return { default: page.PageRoute };
  };
  const loadFile = () =>
    import("@features/spaces/file/FilePage").then((m) => ({ default: m.FilePage }));
  const loadWhiteboard = () =>
    import("@features/spaces/whiteboard/WhiteboardRoute").then((m) => ({
      default: m.WhiteboardRoute,
    }));
  nativeEditorsPort.provide({
    Docs: lazyTool(loadDocs),
    Slides: lazyTool(loadSlides),
    Sheets: lazyTool(loadSheets),
    Page: lazyTool(loadPage),
    File: lazyTool(loadFile),
    Whiteboard: lazyTool(loadWhiteboard),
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
callStageView.provide(CallStageView);
