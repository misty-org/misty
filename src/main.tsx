import { invoke } from "@tauri-apps/api/core";
import { requireDesktopHost } from "@/setup/require_desktop_host";
import { showStartupFailure } from "@/setup/startup_failure";

const view: unknown = Reflect.get(window, "__MISTY_VIEW__");

function startDesktop() {
  const marks = document.documentElement.dataset;
  marks.mistyStarting = "";
  void import("./desktop/Desktop")
    .then(({ startup }) => startup)
    .then(
      () => {
        delete marks.mistyStarting;
      },
      (error: unknown) => {
        delete marks.mistyStarting;
        marks.mistyStartFailed = "";
        console.error("Misty could not start:", error);
        showStartupFailure();
        if ("__TAURI_INTERNALS__" in window) {
          void invoke("reveal_main_window").catch(() => undefined);
        }
      },
    );
}

if (import.meta.env.MISTY_MOBILE) {
  void import("./mobile/Mobile");
} else if (view === "cursor") {
  void import("./overlay/Overlay");
} else if (view === "copilot") {
  void import("./overlay/CopilotWindow");
} else if (view === "annotations") {
  void import("./overlay/AnnotationsWindow");
} else if (view === "rich-card") {
  void import("./overlay/RichCardWindow");
} else if (requireDesktopHost()) {
  startDesktop();
}
