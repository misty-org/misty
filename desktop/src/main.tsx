import { invoke } from "@tauri-apps/api/core";
import { requireDesktopHost } from "@/setup/require_desktop_host";
import { showStartupFailure } from "@/setup/startup_failure";

const view: unknown = Reflect.get(window, "__MISTY_VIEW__");

if (import.meta.env.DEV) {
  // React's development build times every render, and the browser would keep each one for good: over
  // 100,000 in two minutes. A recording in the developer tools has them either way.
  new PerformanceObserver(() => performance.clearMeasures()).observe({ type: "measure" });
}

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

if (view === "cursor") {
  void import("./overlay/Overlay");
} else if (view === "buddy") {
  void import("./overlay/BuddyWindow");
} else if (view === "annotations") {
  void import("./overlay/AnnotationsWindow");
} else if (view === "rich-card") {
  void import("./overlay/RichCardWindow");
} else if (requireDesktopHost()) {
  startDesktop();
}
