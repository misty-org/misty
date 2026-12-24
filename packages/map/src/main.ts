import "./page.css";
import { openPhotoMap, type OpenPhotoMap } from "../../../../misty-ui/src/patterns/photo_map";
import type { MapPage, MapSpot, MapTold } from "./bridge";

/** The same map as in the desktop's Files. */
const styles = {
  light: "https://tiles.openfreemap.org/styles/positron",
  dark: "https://tiles.openfreemap.org/styles/dark",
};

const web = window as typeof window & {
  ReactNativeWebView?: { postMessage(message: string): void };
  misty: MapPage;
};
const tell = (told: MapTold) => web.ReactNativeWebView?.postMessage(JSON.stringify(told));
const page = document.documentElement;
const box = document.getElementById("root")!;

let map: OpenPhotoMap | undefined;
let ready = false;
let spots: MapSpot[] = [];

web.misty = {
  open({ dark, colors }) {
    page.dataset.theme = dark ? "dark" : "light";
    page.style.colorScheme = dark ? "dark" : "light";
    for (const [name, value] of Object.entries(colors)) page.style.setProperty(name, value);
    map?.remove();
    ready = false;
    map = openPhotoMap(box, {
      style: dark ? styles.dark : styles.light,
      onReady: () => {
        ready = true;
        map?.show(spots);
        tell({ type: "opened" });
      },
      // One tile that is missing doesn't close an open map.
      onFailed: () => {
        if (!ready) tell({ type: "failed" });
      },
      onSelect: (ids) => tell({ type: "chosen", ids }),
    });
  },
  show(next) {
    spots = next;
    if (ready) map?.show(spots);
  },
};

// The page never leaves itself, so its links open in the browser.
document.addEventListener("click", (event) => {
  const link = event.target instanceof Element ? event.target.closest("a") : null;
  if (!link?.href) return;
  event.preventDefault();
  tell({ type: "link", url: link.href });
});

tell({ type: "ready" });
