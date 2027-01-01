import type { ListedExtension } from "@misty/agent-kit/extensions/extensionRequests";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("./kept", () => ({ keptOnPhone: () => undefined }));

import { useExtensionCache } from "./extensionCache";

const sampleItem = {
  id: "ext_1",
  kind: "mcp",
  name: "Linear",
  description: "Read and create issues",
  source: "registry",
  installed: true,
  builtin: false,
  removable: true,
  enabledEngines: ["claude"],
  enabledBots: [],
} as unknown as ListedExtension;

beforeEach(() => {
  useExtensionCache.setState({ byComputer: {} });
});

it("caches last-fetched extensions per computer for offline viewing and forgets revoked computers", () => {
  useExtensionCache.getState().save(
    "mac_1",
    { items: [sampleItem], bots: [{ id: "bot_1", name: "Scout" }], repos: [] },
    12345,
  );
  useExtensionCache.getState().save("linux_2", { items: [], bots: [], repos: [] }, 67890);

  expect(useExtensionCache.getState().byComputer.mac_1).toMatchObject({
    savedAt: 12345,
    items: [sampleItem],
  });
  expect(useExtensionCache.getState().byComputer.linux_2?.savedAt).toBe(67890);

  useExtensionCache.getState().forgetComputer("mac_1");
  expect(useExtensionCache.getState().byComputer.mac_1).toBeUndefined();
  expect(useExtensionCache.getState().byComputer.linux_2).toBeDefined();
});
