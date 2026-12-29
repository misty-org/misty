import { expect, it } from "vitest";
import { spaceOfPage, type Known } from "./space_of_page";

const known: Known = {
  chats: [{ id: "launch", spaceId: "club" }],
  teams: [{ id: "design", space_id: "club" }],
  files: [{ id: "plan", spaceId: "home" }],
  conversations: [
    { id: "fix", workspace_id: "site" },
    { id: "old", workspace_id: "kept" },
    { id: "job", workspace_id: "bot:scout" },
  ],
  workspaces: [
    { id: "site", spaceId: "club" },
    { id: "kept", spaceId: "gone", leftSpace: "Studio" },
    { id: "loose" },
  ],
};
const of = (name: string, params?: object) => spaceOfPage({ name, params }, known);

it("tells the Space of a chat, a task, a team and a file", () => {
  expect([of("Chat", { id: "launch" }), of("Task", { id: "t1", spaceId: "home" }), of("Team", { id: "design" }), of("File", { id: "plan" })]).toEqual(["club", "home", "club", "home"]);
});

it("tells the Space of what is worked on by its workspace", () => {
  expect([of("Conversation", { id: "fix" }), of("Workspace", { id: "site" }), of("Changes", { workspaceId: "site" }), of("Diff", { conversationId: "fix", runId: "r", path: "a" })]).toEqual(["club", "club", "club", "club"]);
});

it("tells the Space of a shared workspace and its chats", () => {
  expect([of("SharedWorkspace", { spaceId: "club", id: "app" }), of("SharedChat", { spaceId: "club", workspaceId: "app", id: "c1" })]).toEqual(["club", "club"]);
});

it("leaves the open Space alone for the person's own pages and what no Space claims", () => {
  expect([of("Home"), of("Calendar"), of("Conversation", { id: "job" }), of("Conversation", { id: "old" }), of("Workspace", { id: "loose" }), of("Chat", { id: "unknown" })]).toEqual(Array(6).fill(undefined));
});
