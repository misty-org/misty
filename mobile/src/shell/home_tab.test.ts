import { beforeEach, expect, it, vi } from "vitest";

const chats = vi.hoisted(() => {
  type State = { spaceId: string };
  let state: State = { spaceId: "home" };
  const heard = new Set<(state: State, before: State) => void>();
  return {
    getState: () => state,
    subscribe: (listener: (state: State, before: State) => void) => heard.add(listener),
    open: (spaceId: string) => {
      const before = state;
      state = { spaceId };
      for (const listener of heard) listener(state, before);
    },
  };
});
vi.mock("@/model/chat_store", () => ({ currentSpaceId: () => chats.getState().spaceId, useChats: chats }));
vi.mock("@/model/kept", () => ({ keptOnPhone: () => undefined }));

import { openStart, openTab, useHomeTab } from "./home_tab";

const tab = () => useHomeTab.getState().tab;

beforeEach(() => {
  chats.open("home");
  useHomeTab.setState({ tab: "work", start: "bots", left: {} });
});

it("comes back to the page a Space was left on", () => {
  openTab("library");
  chats.open("club");
  expect(tab()).toBe("work");
  openTab("social");
  chats.open("home");
  expect(tab()).toBe("library");
  chats.open("club");
  expect(tab()).toBe("social");
});

it("goes from the Bots to the Space that is picked", () => {
  openTab("tasks");
  openTab("bots");
  chats.open("club");
  chats.open("home");
  expect(tab()).toBe("tasks");
});

it("stays where it is while the first Space of an account is read", () => {
  chats.open("");
  useHomeTab.setState({ tab: "bots" });
  chats.open("home");
  expect(tab()).toBe("bots");
});

it("opens on the Bots until the person chooses another page", () => {
  openStart();
  expect(tab()).toBe("bots");
  useHomeTab.setState({ start: "library" });
  openStart();
  expect(tab()).toBe("library");
});
