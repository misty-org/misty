import { afterEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  revision: 0,
  state: null as unknown,
  reads: 0,
  invoke: vi.fn(),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: native.invoke }));

import { createDeviceSetting } from "./device_setting";

afterEach(() => localStorage.clear());

it("keeps both of two changes made at once, whichever would be saved first", async () => {
  native.invoke.mockImplementation(
    async (command: string, args: { revision?: number; document?: unknown }) => {
      if (command === "settings_session_state") {
        const read = { revision: native.revision, state: native.state };
        // The first change after the page's own first read is slow to get its answer.
        const wait = ++native.reads === 2 ? 30 : 1;
        await new Promise((resolve) => setTimeout(resolve, wait));
        return read;
      }
      if (args.revision !== native.revision) throw new Error("SETTINGS_REVISION_CONFLICT");
      native.revision += 1;
      native.state = args.document;
    },
  );
  const list = createDeviceSetting<string[]>({ scope: "test.list", defaults: [] });
  await vi.waitFor(() => expect(list.getState().loaded).toBe(true));

  list.getState().set((items) => [...items, "tea"]);
  list.getState().set((items) => items.map((item) => item.toUpperCase()));
  expect(list.getState().value).toEqual(["TEA"]);

  await new Promise((resolve) => setTimeout(resolve, 120));
  expect(list.getState().value).toEqual(["TEA"]);
  expect(native.state).toMatchObject({ value: ["TEA"] });
});
