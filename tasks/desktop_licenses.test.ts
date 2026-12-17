import assert from "node:assert/strict";
import test from "node:test";
import { resolve } from "node:path";
import { generateThirdPartyLicenseManifest } from "./desktop_licenses.ts";

test("packages local project notices, donor credits and declared and bundled runtime dependencies offline", async () => {
  const root = resolve(import.meta.dirname, "..");
  const { entries, schemaVersion } = await generateThirdPartyLicenseManifest({
    packageManifests: [{ bundle: "Desktop", path: resolve(root, "package.json") }],
    bundleName: "Renderer",
    bundledModuleIds: [
      resolve(root, "node_modules/react/index.js") + "?commonjs",
      "\0virtual:ignored",
    ],
  });
  assert.equal(schemaVersion, 1);
  const find = (name: string) => entries.find((e) => e.name === name);
  for (const name of [
    "Misty",
    "@misty/ui",
    "Herdr",
    "Orca",
    "T3 Code",
    "OpenDoc",
    "@xterm/addon-search",
  ]) {
    assert.ok(find(name)?.noticeText, name);
  }
  assert.match(find("Misty")!.noticeText, /Misty, created by Matthew Chen/);
  assert.match(find("Herdr")!.noticeText, /Apache License/);
  assert.match(find("Orca")!.noticeText, /Lovecast/);
  assert.match(find("T3 Code")!.noticeText, /T3 Tools/);
  assert.ok(find("react")?.bundles.includes("Renderer"));
  assert.ok(find("react")?.bundles.includes("Desktop"));
  for (const entry of entries) {
    assert.ok(entry.license.length > 0);
    if (entry.sourceUrl) assert.equal(new URL(entry.sourceUrl).protocol, "https:");
    assert.equal(entry.noticeText.includes(root), false, entry.name);
  }
});
