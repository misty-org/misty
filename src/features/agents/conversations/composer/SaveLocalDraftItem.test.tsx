import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { openRouteEvent } from "@/shared/lib/open_route";
import { MistyComposer } from "./MistyComposer";
import { SaveLocalDraftItem } from "./SaveLocalDraftItem";
const env = vi.hoisted(() => ({
  account: "a",
  profile: "p",
  space: "s",
  generation: 4,
  invoke: vi.fn(),
  report: vi.fn(),
  route: vi.fn(),
  change: vi.fn(),
  submit: vi.fn(),
  store: {
    accountId: "a",
    threadDrafts: { key: "Keep this in the composer" },
    queryScope: "key",
    query: "Keep this in the composer",
  },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => env.store },
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
}));
vi.mock("@/api/client/session", () => ({
  isAPISessionTransitioning: () => false,
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
const prompt = env.store.query;
const id = "438626b0-eb1a-4a11-85d6-fd6a2d8d7212";
beforeEach(() => {
  vi.resetAllMocks();
  env.generation = 4;
  env.invoke.mockResolvedValue({
    id,
    revision: "3f9d4a31-c73b-4da7-9b92-eb896b469986",
    savedAt: 1740000000000,
    text: prompt,
  });
  window.addEventListener(openRouteEvent, env.route);
});
afterEach(() => {
  window.removeEventListener(openRouteEvent, env.route);
  cleanup();
});
async function open(extra = false) {
  render(
    <MistyComposer
      onSubmit={env.submit}
      value={prompt}
      onChange={env.change}
      addMenuItems={
        <SaveLocalDraftItem
          scope="key"
          accountId="a"
          spaceId="s"
          prompt={prompt}
          hasExtras={extra}
          reportError={env.report}
        />
      }
    />,
  );
  fireEvent.keyDown(screen.getByRole("button", { name: "Add" }), { key: "Enter" });
  return screen.findByRole("menuitem", { name: "Save local draft" });
}

it("saves a copy and opens only the opaque route without changing, stashing or sending the current prompt", async () => {
  const save = await open();
  expect(document.getElementById(save.getAttribute("aria-describedby")!)?.textContent).toContain(
    "encrypted copy of the prompt text",
  );
  fireEvent.click(save);
  await waitFor(() => expect(env.route).toHaveBeenCalledOnce());
  expect(env.route.mock.calls[0][0].detail).toEqual({ route: "/draft/" + id, newTab: true });
  expect(env.invoke).toHaveBeenCalledExactlyOnceWith("agent_local_drafts", {
    owner: { account: "a", profile: "p", spaceId: "s" },
    operation: { action: "create", text: prompt },
  });
  expect(env.change).not.toHaveBeenCalled();
  expect(env.submit).not.toHaveBeenCalled();
});
it("does not save a partial copy of a prompt containing extras", async () => {
  const item = await open(true);
  expect(item.getAttribute("aria-disabled")).toBe("true");
  expect(document.getElementById(item.getAttribute("aria-describedby")!)?.textContent).toContain(
    "Stash prompt to keep files and quotes",
  );
  fireEvent.click(item);
  expect(env.invoke).not.toHaveBeenCalled();
});
it("reports blocked credentials without echoing the prompt", async () => {
  env.invoke.mockRejectedValueOnce(Error("DRAFT_SENSITIVE"));
  fireEvent.click(await open());
  await waitFor(() =>
    expect(env.report).toHaveBeenCalledExactlyOnceWith(
      "Remove credentials from the prompt before saving it.",
    ),
  );
  expect(env.route).not.toHaveBeenCalled();
});
