import { beforeEach, describe, expect, it } from "vitest";
import {
  mobileLinkPlace,
  openMobilePlace,
  placeKey,
  placePath,
  routeToMobilePlace,
  useMobileNavigation,
} from "./mobile_navigation";

describe("the phone's places", () => {
  beforeEach(() => useMobileNavigation.setState({ tab: "work", searchOpen: false, opening: null }));

  it("keeps the underlying tab while Search is open and dismisses on navigation", () => {
    const nav = useMobileNavigation.getState();
    nav.setTab("tasks");
    nav.setTab("search");
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "tasks", searchOpen: true });
    nav.dismissSearch();
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "tasks", searchOpen: false });
    nav.setTab("search");
    openMobilePlace({ kind: "channel", spaceId: "s1", conversationId: "c1" });
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "spaces", searchOpen: false });
  });

  it.each([
    ["hub", "tasks"],
    ["core", "ai"],
    ["orchestrator", "ai"],
    ["agents", "agents"],
  ])("opens %s on the new destination", (path, section) => {
    expect(routeToMobilePlace("/spaces/s1/" + path)).toMatchObject({
      kind: "section",
      spaceId: "s1",
      section,
    });
  });

  it("reads a Space, a channel and a thread from a link", () => {
    expect(mobileLinkPlace("space/s1")).toEqual({ kind: "space", spaceId: "s1" });
    expect(mobileLinkPlace("space/s1/c/c1")).toEqual({
      kind: "channel",
      spaceId: "s1",
      conversationId: "c1",
    });
    expect(mobileLinkPlace("space/s1/c/everyone")).toEqual({
      kind: "channel",
      spaceId: "s1",
      conversationId: "",
    });
    expect(mobileLinkPlace("space/s1/c/c1/t/t1")).toEqual({
      kind: "channel",
      spaceId: "s1",
      conversationId: "c1",
      threadId: "t1",
    });
    expect(mobileLinkPlace("auth/google/complete")).toBeNull();
    expect(mobileLinkPlace("space/s1/c")).toBeNull();
    expect(mobileLinkPlace("space/s1/x/y")).toBeNull();
  });

  it("opens a channel directly from Chats", () => {
    const channel = { kind: "channel", spaceId: "s1", conversationId: "c1" } as const;
    expect(placePath(channel).map(placeKey)).toEqual(["spaces", "channel:s1:c1"]);
    expect(placePath({ kind: "spaces" }).map(placeKey)).toEqual(["spaces"]);
  });

  it("keeps DMs, default channels and voice rooms on the Chats stack", () => {
    expect(routeToMobilePlace("/chats/dm1")).toEqual({ kind: "direct", id: "dm1" });
    expect(routeToMobilePlace("/spaces/s1/social/misty")).toMatchObject({
      kind: "channel",
      spaceId: "s1",
      conversationId: "",
    });
    const voice = routeToMobilePlace("/spaces/s1/voice/v1")!;
    expect(placePath(voice)).toEqual([
      { kind: "spaces" },
      { kind: "section", spaceId: "s1", section: "voice", itemId: "v1" },
    ]);
  });

  it("switches to the Chats tab when a place opens", () => {
    openMobilePlace({ kind: "person", spaceId: "s1", userId: "u1" }, true);
    const state = useMobileNavigation.getState();
    expect(state.tab).toBe("spaces");
    expect(state.opening).toMatchObject({ push: true, place: { kind: "person", userId: "u1" } });
    openMobilePlace({ kind: "space", spaceId: "s1" });
    expect(useMobileNavigation.getState().opening?.nonce).toBe(2);
  });

  it("keeps Work selected while the default Space loads", () => {
    const nav = useMobileNavigation.getState();
    nav.reset();
    nav.setActiveSpace("s1", false);
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "work", activeSpaceId: "s1" });
    nav.setActiveSpace("s2");
    expect(useMobileNavigation.getState().tab).toBe("spaces");
  });

  it("forgets the last place when the account signs out", () => {
    openMobilePlace({ kind: "channel", spaceId: "s1", conversationId: "c1" });
    useMobileNavigation.getState().setTab("you");
    useMobileNavigation.getState().reset();
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "work", opening: null });
  });

  it("keeps task destinations on the Tasks stack", () => {
    for (const query of ["?task=t1", "?newProject=1", "?project=p1&newTask=1"]) {
      const place = mobileLinkPlace("spaces/s1/tasks" + query);
      expect(place).toMatchObject({ section: "tasks", taskSearch: query });
      openMobilePlace(place!);
      expect(useMobileNavigation.getState().tab).toBe("tasks");
    }
    useMobileNavigation.getState().reset();
  });

  it("routes Bot and Workspace deep links to the Work tab with optional host and server scope", () => {
    expect(routeToMobilePlace("/work?bot=bot_1&host=mac&server=srv_1")).toEqual({
      kind: "bot",
      botId: "bot_1",
      hostId: "mac",
      serverId: "srv_1",
    });
    expect(routeToMobilePlace("/work/bots/bot_2")).toEqual({
      kind: "bot",
      botId: "bot_2",
    });
    expect(routeToMobilePlace("/work/workspaces/ws_9?host=linux&server=srv_2")).toEqual({
      kind: "workspace",
      workspaceId: "ws_9",
      hostId: "linux",
      serverId: "srv_2",
    });
    expect(mobileLinkPlace("bot/bot_3?host=mac")).toEqual({
      kind: "bot",
      botId: "bot_3",
      hostId: "mac",
    });
    expect(mobileLinkPlace("work?bot=bot_4")).toEqual({
      kind: "bot",
      botId: "bot_4",
    });
    expect(mobileLinkPlace("work/workspaces/ws_7")).toEqual({
      kind: "workspace",
      workspaceId: "ws_7",
    });
    expect(mobileLinkPlace("bot/")).toBeNull();
    expect(mobileLinkPlace("work/workspaces/")).toBeNull();

    const botPlace = mobileLinkPlace("bot/bot_3?host=mac")!;
    expect(placeKey(botPlace)).toBe("bot:bot_3");
    expect(placePath(botPlace).map(placeKey)).toEqual(["work", "bot:bot_3"]);
    openMobilePlace(botPlace);
    expect(useMobileNavigation.getState().tab).toBe("work");

    const wsPlace = routeToMobilePlace("/work/workspaces/ws_9")!;
    expect(placeKey(wsPlace)).toBe("workspace:ws_9");
    expect(placePath(wsPlace).map(placeKey)).toEqual(["work", "workspace:ws_9"]);
    openMobilePlace(wsPlace);
    expect(useMobileNavigation.getState().tab).toBe("work");
  });

  it("translates desktop routes into native mobile places", () => {
    expect(routeToMobilePlace("/spaces/s1/tasks")).toEqual({
      kind: "section",
      spaceId: "s1",
      section: "tasks",
      itemId: undefined,
    });
    expect(routeToMobilePlace("/spaces/s1/artifacts")).toEqual({
      kind: "section",
      spaceId: "s1",
      section: "artifacts",
      itemId: undefined,
    });
    expect(routeToMobilePlace("/spaces/s1/docs/doc_9")).toEqual({
      kind: "section",
      spaceId: "s1",
      section: "docs",
      itemId: "doc_9",
    });
    expect(routeToMobilePlace("/spaces/s1/voice/vc_2")).toEqual({
      kind: "section",
      spaceId: "s1",
      section: "voice",
      itemId: "vc_2",
    });
    expect(routeToMobilePlace("/spaces/s1/chat?conversation=c1&thread=t2")).toEqual({
      kind: "channel",
      spaceId: "s1",
      conversationId: "c1",
      messageId: undefined,
      threadId: "t2",
    });
    expect(routeToMobilePlace("/spaces/s1/settings")).toEqual({
      kind: "space-settings",
      spaceId: "s1",
    });
    expect(routeToMobilePlace("/invite/tok_123")).toEqual({
      kind: "invite",
      token: "tok_123",
    });
  });
});
