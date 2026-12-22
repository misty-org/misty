import { cleanup, render, screen } from "@testing-library/react";
import { createRef } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  personAvatar: vi.fn(),
  pinnedMessages: vi.fn(),
  pinMessage: vi.fn(),
  unpinMessage: vi.fn(),
  downloadAttachment: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/files", () => ({
  LinkPreviews: () => null,
  FileNameIcon: () => null,
}));
vi.mock("@/features/spaces/chat/emoji/ChatEmojiPicker", () => ({
  ChatEmojiPicker: (props: { children: unknown }) => <>{props.children as never}</>,
  isJumbo: () => false,
}));

import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { usePinnedStore } from "./pinned_store";
import { MessageRow } from "./ChatMessageRow";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { handlers, message } from "./chat_message_list.test_support";

beforeEach(() => {
  api.personAvatar.mockRejectedValue(new Error("none"));
  api.pinnedMessages.mockResolvedValue([]);
  usePinnedStore.setState({ byChat: {} });
  useSpacesStore.setState({
    spaces: [{ id: "sp", name: "Crew", role: "member", permissions: [] } as unknown as Space],
    membersBySpace: {},
  });
});

afterEach(cleanup);

function makeChatProps(currentUserId: string): SpaceChatMessagesProps {
  return {
    error: "",
    loading: false,
    messages: [],
    currentUserId,
    isOwner: false,
    canWrite: true,
    editingMessageId: "",
    editingText: "",
    editSaving: false,
    nodes: [],
    spaceId: "sp",
    endRef: createRef(),
    scrollRef: createRef(),
    ...handlers(),
  } as unknown as SpaceChatMessagesProps;
}

describe("ChatMessageRow unified authorship alignment", () => {
  it("aligns the viewer, peers and agent posts on the left", () => {
    const viewerId = "usr_alex";
    const chatProps = makeChatProps(viewerId);

    const viewerHumanMsg = message("m-viewer", {
      sender_kind: "person",
      sender_user_id: viewerId,
      sender_name: "Alex",
      content: [{ type: "text", text: "Hello from Alex" }],
    });

    const otherHumanMsg = message("m-other", {
      sender_kind: "person",
      sender_user_id: "usr_sam",
      sender_name: "Sam",
      content: [{ type: "text", text: "Hello from Sam" }],
    });

    const viewerAgentMsg = message("m-agent", {
      sender_kind: "agent",
      sender_user_id: viewerId,
      sender_agent_id: "agent_claude_orbit_a",
      sender_name: "Claude",
      sender: { kind: "agent", display_name: "Claude", run_by_name: "Alex" },
      content: [{ type: "text", text: "Automated summary from Alex's agent" }],
    });

    render(
      <MemoryRouter>
        {[viewerHumanMsg, otherHumanMsg, viewerAgentMsg].map((msg) => (
          <MessageRow
            key={msg.id}
            message={msg}
            grouped={false}
            avatarUrl=""
            replied={undefined}
            repliedAvatarUrl=""
            replyCount={0}
            props={chatProps}
          />
        ))}
      </MemoryRouter>,
    );

    // Viewer's own human message -> left-aligned (outgoing=true)
    const viewerArticle = screen.getByRole("article", { name: "Message from Alex" });
    expect(viewerArticle.querySelector(".justify-self-end")).toBeNull();

    // Another human's message -> left-aligned (outgoing=false)
    const otherArticle = screen.getByRole("article", { name: "Message from Sam" });
    expect(otherArticle.querySelector(".justify-self-end")).toBeNull();

    // Viewer's own badged agent post -> ALWAYS left-aligned (outgoing=false)
    const agentArticle = screen.getByRole("article", { name: "Message from Claude" });
    expect(agentArticle.querySelector(".justify-self-end")).toBeNull();
    expect(agentArticle.textContent).toContain("@Alex's agent");
  });
});
