import "@app/styles/styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ExternalLink, PictureInPicture2, X } from "lucide-react";
import { useEffect, useState, type PointerEvent } from "react";
import ReactDOM from "react-dom/client";
import { IconButton, TooltipProvider } from "@misty-ui/desktop";
import { PagePicture } from "@features/agents/agent-browser/PagePicture";
import { applyCachedAppTheme } from "@features/settings";

document.documentElement.dataset.view = "page-picture";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

/** What the window it came from says about the page (`picture_window.rs`). */
interface PicturedPage {
  viewId: string;
  runId: string | null;
  agentId: string | null;
  title: string;
  working: boolean;
}

const popIn = (how: "back" | "open" | "close") =>
  void invoke("browser_live_picture_pop_in", { how }).catch(() => undefined);

const drag = (event: PointerEvent<HTMLDivElement>) => {
  if (event.button !== 0 || (event.target as HTMLElement).closest("button")) return;
  void getCurrentWindow()
    .startDragging()
    .catch(() => undefined);
};

/** The live view of an agent's page in a small window over every other app. */
function PagePictureApp() {
  const [page, setPage] = useState<PicturedPage | null>(null);
  useEffect(() => {
    let active = true;
    let heard = false;
    const shows = listen<PicturedPage>("misty://page-picture", ({ payload }) => {
      heard = true;
      if (active) setPage(payload);
    });
    void shows
      .then(() => invoke<PicturedPage | null>("browser_live_picture_popped"))
      .then((shown) => {
        if (active && !heard) setPage(shown);
      })
      .catch(() => undefined);
    return () => {
      active = false;
      void shows.then((stop) => stop()).catch(() => undefined);
    };
  }, []);
  if (!page) return null;
  return (
    <TooltipProvider>
      <PagePicture
        page={{ viewId: page.viewId, runId: page.runId ?? undefined, working: page.working }}
        title={page.title}
        agentId={page.agentId ?? undefined}
        fills
        onGrab={{ onPointerDown: drag }}
        className="relative h-full"
        actions={
          <>
            <IconButton label="Back to Misty" onClick={() => popIn("back")}>
              <PictureInPicture2 />
            </IconButton>
            <IconButton label="Open in Browser pane" onClick={() => popIn("open")}>
              <ExternalLink />
            </IconButton>
            <IconButton label="Close floating view" onClick={() => popIn("close")}>
              <X />
            </IconButton>
          </>
        }
      />
    </TooltipProvider>
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<PagePictureApp />);
}
