import { cleanup, render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { WorkspaceChatTabs } from "./WorkspaceChatTabs";

vi.mock("./WorkspaceEngineIcon", () => ({
  engineIcon: (engine?: string) => <i data-testid="tab-icon">{engine ?? "unknown"}</i>,
}));

type Props = ComponentProps<typeof WorkspaceChatTabs>;

function show(active: Props["active"], sessions: Props["sessions"] = []) {
  render(
    <TooltipProvider>
      <WorkspaceChatTabs
        scope="me"
        workspaceId="local-1"
        name="storefront"
        sessions={sessions}
        active={active}
        busy={false}
        launcher={
          { options: [{ value: "claude", label: "Claude Code" }] } as unknown as Props["launcher"]
        }
        chats={{ closed: new Set<string>(), drafts: [] } as unknown as Props["chats"]}
        onManageEngines={() => {}}
        focusComposer={() => {}}
        onSelect={() => {}}
      />
    </TooltipProvider>,
  );
}

afterEach(cleanup);

it("shows the agent's logo on a chat named after its task", () => {
  show({
    target: "sess_1",
    title: "Add shipping to the order summary",
    provider: "claude",
  });
  expect(screen.getByTestId("tab-icon").textContent).toBe("claude");
});

it("shows a tab for each chat, and none for an agent running in a terminal", () => {
  const row = { folder: "", workspace: "local-1", state: "idle", binding: "bound" } as const;
  show(undefined, [
    { ...row, id: "sess_1", label: "Chat", agent: "claude" },
    { ...row, id: "mode-terminal-1", label: "Terminal", agent: "claude" },
    { ...row, id: "mode-terminal-agent-1", label: "Left running", agent: "codex" },
  ]);
  expect(screen.getAllByRole("tab").map((tab) => tab.getAttribute("aria-label"))).toEqual(["Chat"]);
});
