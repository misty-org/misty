import { invoke } from "@tauri-apps/api/core";
import { requireDesktopHost } from "@app/setup/requireDesktopHost";
import { showStartupFailure } from "@app/setup/startupFailure";

const view: unknown = Reflect.get(window, "__MISTY_VIEW__");

if (import.meta.env.DEV && !localStorage.getItem("misty:profile")) {
  // React's development build writes what changed in every render to the performance timeline, which costs more than
  // the render itself. It only does when this exists. Set `misty:profile` in local storage to record with it.
  Reflect.deleteProperty(console, "timeStamp");
}

function startDesktop() {
  const marks = document.documentElement.dataset;
  marks.mistyStarting = "";
  void import("./app/Desktop")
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
  void import("./app/overlay/Overlay");
} else if (view === "buddy") {
  void import("./app/overlay/BuddyWindow");
} else if (view === "annotations") {
  void import("./app/overlay/AnnotationsWindow");
} else if (view === "rich-card") {
  void import("./app/overlay/RichCardWindow");
} else if (view === "page-picture") {
  void import("./app/overlay/PagePictureWindow");
} else if (requireDesktopHost()) {
  startDesktop();
}
