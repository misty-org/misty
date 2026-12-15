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
  beforeEach(() => useMobileNavigation.setState({ tab: "search", opening: null }));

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

  it("opens a channel under its Space, under the Spaces list", () => {
    const channel = { kind: "channel", spaceId: "s1", conversationId: "c1" } as const;
    expect(placePath(channel).map(placeKey)).toEqual(["spaces", "space:s1", "channel:s1:c1"]);
    expect(placePath({ kind: "spaces" }).map(placeKey)).toEqual(["spaces"]);
  });

  it("switches to the Spaces tab when a place opens", () => {
    openMobilePlace({ kind: "person", spaceId: "s1", userId: "u1" }, true);
    const state = useMobileNavigation.getState();
    expect(state.tab).toBe("spaces");
    expect(state.opening).toMatchObject({ push: true, place: { kind: "person", userId: "u1" } });
    openMobilePlace({ kind: "space", spaceId: "s1" });
    expect(useMobileNavigation.getState().opening?.nonce).toBe(2);
  });

  it("forgets the last place when the account signs out", () => {
    openMobilePlace({ kind: "channel", spaceId: "s1", conversationId: "c1" });
    useMobileNavigation.getState().setTab("you");
    useMobileNavigation.getState().reset();
    expect(useMobileNavigation.getState()).toMatchObject({ tab: "spaces", opening: null });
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
