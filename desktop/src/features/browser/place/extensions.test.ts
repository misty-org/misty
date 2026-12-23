import { expect, it } from "vitest";
import { extensionAction, extensionAbilities, needsRestart, type Extension } from "./extensions";

const extension = (change: Partial<Extension>): Extension => ({
  id: "a",
  name: "A",
  version: "1",
  description: "",
  enabled: true,
  pinned: false,
  running: true,
  icon: null,
  popupPath: null,
  optionsPath: null,
  permissions: [],
  hostPermissions: [],
  ...change,
});

it("says plainly what an extension can reach", () => {
  const abilities = (hostPermissions: string[], permissions: string[] = []) =>
    extensionAbilities(extension({ hostPermissions, permissions }));
  for (const host of ["<all_urls>", "*://*/*", "https://*/*"])
    expect(abilities([host], ["tabs"])).toEqual([
      "Read and change everything on every site you visit",
    ]);
  expect(abilities(["https://*.github.com/*", "https://www.gitlab.com/*"])).toEqual([
    "Read and change what you see on github.com, gitlab.com",
  ]);
  expect(abilities([], ["tabs", "history"])).toEqual([
    "Read and change your browsing history",
    "See the pages you open",
  ]);
  expect(abilities([], ["storage"])).toEqual([]);
});

it("asks for a restart only when what runs isn't what was chosen", () => {
  expect(needsRestart(extension({}))).toBe(false);
  expect(needsRestart(extension({ running: false }))).toBe(true);
  expect(needsRestart(extension({ enabled: false }))).toBe(true);
  expect(needsRestart(extension({ enabled: false, running: false }))).toBe(false);
});

it("routes click actions to Chromium and gives popup pages priority", () => {
  expect(extensionAction(extension({ hasAction: true }))).toBe("Open");
  expect(extensionAction(extension({ hasAction: true, popupPath: "popup.html" }))).toBe("Open");
  expect(extensionAction(extension({ hasAction: true, running: false }))).toBe("Manage");
  expect(extensionAction(extension({ optionsPath: "settings.html" }))).toBe("Options");
});

it("offers repair only for missing store files, without a restart loop", () => {
  const missing = extension({ missing: true, running: false });
  expect(needsRestart(missing)).toBe(false);
  expect(extensionAction(missing)).toBe("Manage");
  expect(extensionAction({ ...missing, canReinstall: true })).toBe("Reinstall");
});
