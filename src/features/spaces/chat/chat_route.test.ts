import { describe, expect, it } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { conversationPath } from "./chat_route";
import { conversationName } from "./sidebar/conversation_groups";

const conversation = (patch: Partial<SpaceConversation>) =>
  ({
    id: "c",
    space_id: "home",
    title: "Launch",
    kind: "text",
    participants: [],
    created_by_user_id: "me",
    created_at: "2026-10-16T00:00:00Z",
    updated_at: "2026-10-16T00:00:00Z",
    ...patch,
  }) as SpaceConversation;

describe("one chat system", () => {
  it("opens every chat in Space chat", () => {
    expect(conversationPath("home", conversation({ id: "c1" }))).toBe(
      "/spaces/home/social/misty?conversation=c1",
    );
  });

  it("names a channel by its title", () => {
    expect(conversationName(conversation({ title: "Trip plans" }), "me")).toBe("Trip plans");
  });
});
