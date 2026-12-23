import { expect, it } from "vitest";
import { hostShown } from "./host_shown";

it("keeps a live tab behind a modal and parks it when the user switches away", () => {
  const panel = document.createElement("div");
  panel.setAttribute("role", "tabpanel");
  const host = document.createElement("div");
  panel.append(host);
  document.body.append(panel);
  try {
    panel.setAttribute("aria-hidden", "true");
    panel.inert = true;
    expect(hostShown(host)).toBe(true);
    panel.classList.add("hidden");
    expect(hostShown(host)).toBe(false);
    panel.classList.remove("hidden");
    panel.dataset.tabKept = "";
    expect(hostShown(host)).toBe(false);
  } finally {
    panel.remove();
  }
});
