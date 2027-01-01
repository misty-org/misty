import { describe, expect, it } from "vitest";
import {
  conversationIdFor,
  followAddress,
  runIdFor,
  runIdOfFollowAddress,
} from "./runIdentity";

describe("a run's id", () => {
  it("is the same for the same turn, and differs by turn and account", async () => {
    const one = await runIdFor("me", "key");
    expect(one).toMatch(
      /^invocation_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/,
    );
    expect(await runIdFor("me", "key")).toBe(one);
    expect(await runIdFor("me", "other")).not.toBe(one);
    expect(await runIdFor("you", "key")).not.toBe(one);
    expect(await conversationIdFor("me", "key")).toMatch(/^conversation_/);
  });

  it("names what a follower follows", () => {
    expect(runIdOfFollowAddress(followAddress("invocation_1"))).toBe("invocation_1");
  });
});
