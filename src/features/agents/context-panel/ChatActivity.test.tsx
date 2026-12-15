import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { AgentProfileSchema } from "@/shared/schemas/native_agents_schema";
import { ChatActivity } from "./ChatActivity";

vi.mock("../spaces-gateway/spaces_gateway", async (original) => ({
  ...(await original<typeof import("../spaces-gateway/spaces_gateway")>()),
  useAgentPace: (select: (state: { mode: string }) => unknown) => select({ mode: "human" }),
}));

afterEach(cleanup);

it("opens environment settings from chat activity and returns to the workspace", () => {
  const agent = AgentProfileSchema.parse({
    id: "main",
    name: "Main",
    role: "Assistant",
    owner_user_id: "owner",
    system_managed: false,
    version: 1,
    created_at: "",
    updated_at: "",
  });
  render(
    <TooltipProvider>
      <ChatActivity conversationId="draft" agent={agent} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Configure" }));
  expect(screen.getByText("Engine")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(screen.getByText("Workspace")).toBeTruthy();
});
