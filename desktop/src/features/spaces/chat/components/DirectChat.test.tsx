import { cleanup, render, renderHook, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@/features/spaces/members/member_pictures", () => ({ useMemberPicture: () => null }));

import { conversationName } from "@/features/spaces/chat/sidebar/conversation_groups";
import { useDirectChat } from "./DirectChat";

const direct = (patch: Partial<SpaceConversation> = {}) =>
  ({
    id: "d",
    kind: "text",
    audience: "direct",
    title: "Me",
    participants: [
      { kind: "person", user_id: "me", name: "Me", joined_at: "" },
      { kind: "person", user_id: "ana", name: "Ana", joined_at: "" },
    ],
    permissions: ["messages.read", "messages.write"],
    created_at: "",
    updated_at: "",
    ...patch,
  }) as SpaceConversation;

afterEach(cleanup);

describe("a direct chat", () => {
  it("opens with a welcome to the other person", () => {
    const { result } = renderHook(() => useDirectChat("space", direct()));
    render(<>{result.current?.welcome}</>);
    expect(screen.getByRole("heading", { name: "Ana" })).toBeTruthy();
    expect(screen.getByText("This is the start of the conversation.")).toBeTruthy();
  });

  it("names the other person by their email when they have no name, never by its title", () => {
    const nameless = direct({
      participants: [
        { kind: "person", user_id: "me", name: "Me", joined_at: "" },
        { kind: "person", user_id: "ana", name: "", email: "ana@example.com", joined_at: "" },
      ],
    });
    expect(conversationName(nameless, "me")).toBe("ana@example.com");
  });
});
