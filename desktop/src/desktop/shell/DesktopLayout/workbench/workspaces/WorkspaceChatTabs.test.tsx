import { cleanup, render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { WorkspaceChatTabs } from "./WorkspaceChatTabs";

vi.mock("./WorkspaceEngineIcon", () => ({
  engineIcon: (engine?: string) => <i data-testid="tab-icon">{engine ?? "unknown"}</i>,
}));

type Props = ComponentProps<typeof WorkspaceChatTabs>;

function show(active: Props["active"]) {
  render(
    <TooltipProvider>
      <WorkspaceChatTabs
        scope="me"
        workspaceId="local-1"
        name="storefront"
        sessions={[]}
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
    kind: "agent",
    target: "sess_1",
    title: "Add shipping to the order summary",
    provider: "claude",
    mode: "chat",
  });
  expect(screen.getByTestId("tab-icon").textContent).toBe("claude");
});
