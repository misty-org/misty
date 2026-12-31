import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useBrowserTabs } from "@/features/browser/place/browserTabs";
import { useSessionRegistry } from "@/features/sessions";
import { readWorkspacePrompt } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceSessionViewHelpers";
import { PageAgents } from "./PageAgents";
import { readPage } from "./pageContext";
import { useKeptPages } from "./pageAgentsStore";

const engine = vi.hoisted(() => ({
  value: { engine: null as unknown, choices: [] as unknown[], ready: true, failed: false },
}));
vi.mock("@/features/agents", async (original) => ({
  ...(await original<object>()),
  useAgentAccountId: () => "me",
  useDefaultEngine: () => ({ ...engine.value, retry: vi.fn() }),
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceSessionView", () => ({
  WorkspaceSessionView: ({ session }: { session: { target: string } }) => (
    <p data-testid="chat">{session.target}</p>
  ),
}));

const claude = { id: "claude", name: "Claude Code", installed: true };
const show = () =>
  render(
    <PageAgents page="browser" scope="s" spaceId="design">
      <p>The page</p>
    </PageAgents>,
  );

beforeEach(() => {
  engine.value = { engine: claude, choices: [claude], ready: true, failed: false };
  useKeptPages.setState({}, true);
  useBrowserTabs.setState({
    tabs: [{ id: "t", url: "https://news.example/", title: "Morning news", usedAt: 1 }],
    active: "t",
  });
});
afterEach(cleanup);

it("says which page the agent sees, and lets the person keep it back", async () => {
  show();
  expect(screen.getByText("The page")).toBeTruthy();
  expect(screen.getByText("Morning news")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Stop sharing this page" }));
  expect(screen.queryByText("Morning news")).toBeNull();
  expect(await readPage("browser")).toBeUndefined();
});

it("starts a chat of the page, in the window's Space, with the first message", async () => {
  show();
  const field = screen.getByPlaceholderText("Ask about this page…");
  fireEvent.change(field, { target: { value: "Sum this up" } });
  fireEvent.keyDown(field, { key: "Enter" });
  const chat = (await waitFor(() => screen.getByTestId("chat"))).textContent!;
  expect(useSessionRegistry.getState().sessionsById[chat]).toMatchObject({
    workspaceId: "page:browser:me",
    linkedSpaceId: "design",
  });
  expect(readWorkspacePrompt(chat)).toBe("Sum this up");
});

it("points to Hub when no agent is installed", () => {
  engine.value = { engine: null, choices: [], ready: true, failed: false };
  show();
  // The first chat is still the one shown until the person starts another.
  const again = screen.queryByRole("button", { name: "New chat" });
  if (again && !again.hasAttribute("disabled")) fireEvent.click(again);
  expect(screen.getByRole("button", { name: "Open Hub" })).toBeTruthy();
});
