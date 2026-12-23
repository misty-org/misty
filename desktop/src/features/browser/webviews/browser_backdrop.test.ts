import { afterEach, expect, it } from "vitest";
import { syncBrowserBackdrop } from "./browser_backdrop";

afterEach(() => document.body.replaceChildren());

it("cuts live pages out of the zoomed wallpaper even under a modal, then restores it", () => {
  const wallpaper = document.createElement("div");
  wallpaper.dataset.contentBackdrop = "";
  wallpaper.getBoundingClientRect = () => new DOMRect(40, 20, 800, 600);
  Object.defineProperties(wallpaper, {
    offsetWidth: { value: 400 },
    offsetHeight: { value: 300 },
  });
  const pane = document.createElement("section");
  pane.inert = true;
  pane.setAttribute("aria-hidden", "true");
  const page = document.createElement("div");
  page.dataset.browserPageHost = "";
  page.dataset.browserPagePresented = "";
  page.getBoundingClientRect = () => new DOMRect(100, 80, 400, 200);
  pane.append(page);
  document.body.append(wallpaper, pane);

  syncBrowserBackdrop();
  expect(wallpaper.style.clipPath).toContain("M30 30H230V130H30Z");
  pane.dataset.tabKept = "";
  syncBrowserBackdrop();
  expect(wallpaper.style.clipPath).toBe("");
  delete pane.dataset.tabKept;
  syncBrowserBackdrop();
  expect(wallpaper.style.clipPath).not.toBe("");
  page.remove();
  syncBrowserBackdrop();
  expect(wallpaper.style.clipPath).toBe("");
});
