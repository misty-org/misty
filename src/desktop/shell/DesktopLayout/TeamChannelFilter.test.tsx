import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, expect, it, vi } from "vitest";
import type { Space, SpaceConversation, SpaceThread } from "@/features/spaces";
import { TeamChannelFilter } from "./TeamChannelFilter";
vi.mock("@/features/spaces", () => ({
  conversationName: (channel: SpaceConversation) => channel.title,
}));
const world = {
  conversations: [] as Partial<SpaceConversation>[],
  threads: [] as unknown[],
  opened: [] as string[],
};
afterEach(() => {
  cleanup();
  world.conversations = [];
  world.threads = [];
  world.opened = [];
});
function show() {
  render(
    <TooltipProvider>
      <TeamChannelFilter
        enabled
        space={{ id: "team" } as Space}
        me="me"
        layout={{ loose: world.conversations as SpaceConversation[], categories: [] }}
        general="general"
        threads={world.threads as SpaceThread[]}
        currentThread={null}
        everyoneUnread={0}
        openGeneral={() => world.opened.push("general")}
        openCreated={(channel) => world.opened.push("conversation=" + channel.id)}
        onThread={({ root }) =>
          world.opened.push("conversation=" + root.conversation_id + "&thread=" + root.id)
        }
        row={(channel) => <div key={channel.id}>{channel.title}</div>}
      >
        <span>All channels</span>
      </TeamChannelFilter>
    </TooltipProvider>,
  );
}
it("finds Team channels, filters unread and opens the first match only on Enter", () => {
  world.conversations = [
    { id: "design", title: "Design", kind: "text", unread_count: 3 },
    { id: "other", title: "Other", kind: "text" },
    { id: "hidden", title: "Design hidden", kind: "text", readable: false, unread_count: 1 },
    { id: "bot", title: "Design bot", kind: "agent", unread_count: 2 },
  ];
  show();
  const field = screen.getByRole("searchbox", { name: "Search channels and people" });
  fireEvent.change(field, { target: { value: "#DeSiGn" } });
  expect(screen.getByText("Design")).toBeTruthy();
  expect(screen.queryByText("Design bot")).toBeNull();
  expect(screen.queryByText("Design hidden")).toBeNull();
  expect(screen.queryByText("Other")).toBeNull();
  fireEvent.keyDown(field, { key: "Escape" });
  fireEvent.click(screen.getByRole("button", { name: "Unread only" }));
  expect(screen.queryByText("Other")).toBeNull();
  const before = world.opened.length;
  fireEvent.keyDown(field, { key: "Enter", isComposing: true });
  expect(world.opened.length).toBe(before);
  fireEvent.keyDown(field, { key: "Enter" });
  expect(world.opened.at(-1)).toMatch(/conversation=design/);
});

it("finds thread titles only in readable text channels in the current Space", () => {
  world.conversations = [
    { id: "launch", title: "Launch", kind: "text" },
    { id: "archived", title: "Blocked", kind: "text", readable: false },
    { id: "assistant", title: "Bot", kind: "agent" },
  ];
  world.threads = ["launch", "archived", "assistant", "elsewhere"].map((id) => ({
    root: {
      id: "root-" + id,
      space_id: id === "elsewhere" ? "other" : "team",
      conversation_id: id === "elsewhere" ? "launch" : id,
      content: [{ type: "text", text: "Notes for " + id }],
    },
    unread_count: 1,
  }));
  show();
  const input = screen.getByRole("searchbox");
  fireEvent.change(input, { target: { value: "notes" } });
  expect(screen.getAllByText(/^Notes for/)).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Notes for launch in Launch" })).toBeTruthy();
  fireEvent.keyDown(input, { key: "Enter" });
  expect(world.opened).toEqual(["conversation=launch&thread=root-launch"]);
});
