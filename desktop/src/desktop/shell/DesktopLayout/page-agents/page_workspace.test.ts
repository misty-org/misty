import { expect, it } from "vitest";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";
import { agentsPageOf, pageWorkspaceId } from "./page_workspace";

it("keeps each account's chats beside a page apart from Work's", () => {
  expect(pageWorkspaceId("files", "me")).not.toBe(pageWorkspaceId("files", "you"));
  expect(agentsPageOf(pageWorkspaceId("browser", "me"))).toBe("browser");
  expect(agentsPageOf("bot:1")).toBeUndefined();
  expect(agentsPageOf("page:hub:me")).toBeUndefined();
});

it("remembers where the person was when a message had to wait", () => {
  const store = useWorkspaceStructuredSessionStore.getState();
  const page = { name: "Files", facts: [{ label: "Open folder", value: "/a" }] };
  store.enqueuePrompt("c", "Tidy this", "me", undefined, page);
  expect(store.popNextQueuedPrompt("c", "me")?.page).toEqual(page);
});
