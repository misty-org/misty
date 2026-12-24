import { afterEach, describe, expect, it } from "vitest";
import type { SpaceEvent } from "../realtime/live_types";
import type { SpaceMember } from "./member_types";
import type { SpaceMessage } from "./message_types";
import {
  buildMessageSpans,
  forgetDeletedSpaceMessages,
  historyAfterNewestPage,
  mergeNewestSpaceMessagePage,
  mergeSavedSpaceMessage,
  mergeSpaceMessages,
  messageFromSpaceEvent,
  noteDeletedSpaceMessage,
  oldestServerMessage,
  patchedBySpaceEvent,
  withThreadReply,
  withoutThreadReply,
} from "./message_list";

function message(id: string, seq: number, extra: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    id,
    seq,
    space_id: "s",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text: id }],
    artifacts: [],
    reactions: [],
    created_at: "2026-11-30T10:00:00Z",
    ...extra,
  };
}

function event(
  type: string,
  payload: Record<string, unknown>,
  extra: Partial<SpaceEvent> = {},
): SpaceEvent {
  return { id: 1, space_id: "s", type, payload, created_at: "now", ...extra };
}

afterEach(forgetDeletedSpaceMessages);

describe("merging messages", () => {
  it("orders by seq and lets a saved message replace its optimistic copy", () => {
    const optimistic = message("opt", 99, { client_nonce: "n1", local_delivery_state: "sending" });
    const merged = mergeSpaceMessages(
      [message("b", 2), optimistic],
      [message("a", 1), message("saved", 3, { client_nonce: "n1" })],
    );
    expect(merged.map((m) => m.id)).toEqual(["a", "b", "saved"]);
  });

  it("never brings back a message someone deleted", () => {
    noteDeletedSpaceMessage("gone");
    noteDeletedSpaceMessage("");
    expect(
      mergeSpaceMessages([], [message("gone", 1), message("kept", 2)]).map((m) => m.id),
    ).toEqual(["kept"]);
    forgetDeletedSpaceMessages();
    expect(mergeSpaceMessages([], [message("gone", 1)])).toHaveLength(1);
  });

  it("forgets the oldest deleted ids past its limit", () => {
    for (let index = 0; index <= 2_000; index += 1) noteDeletedSpaceMessage(`d${index}`);
    expect(mergeSpaceMessages([], [message("d0", 1)])).toHaveLength(1);
    expect(mergeSpaceMessages([], [message("d2000", 1)])).toHaveLength(0);
  });

  it("keeps a thread's reply count when a save comes back without one", () => {
    const known = message("m", 1, { reply_count: 3, last_reply_at: "t" });
    const saved = message("m", 1, { content: [{ type: "text", text: "edited" }] });
    const [result] = mergeSavedSpaceMessage([known], saved);
    expect(result.reply_count).toBe(3);
    expect(result.last_reply_at).toBe("t");
    expect(result.content).toEqual([{ type: "text", text: "edited" }]);
    expect(mergeSavedSpaceMessage([], saved)[0].reply_count).toBeUndefined();
    expect(mergeSavedSpaceMessage([known], { ...saved, reply_count: 0 })[0].reply_count).toBe(0);
  });
});

describe("thread reply counts", () => {
  it("counts a reply up and down on its root", () => {
    const root = message("root", 1);
    const reply = message("r", 2, { thread_root_id: "root", created_at: "later" });
    const up = withThreadReply([root, message("other", 3)], reply);
    expect(up[0].reply_count).toBe(1);
    expect(up[0].last_reply_at).toBe("later");
    expect(up[1].reply_count).toBeUndefined();
    expect(withoutThreadReply(up, "root")[0].reply_count).toBe(0);
    expect(withoutThreadReply([root], "root")[0].reply_count).toBe(0);
  });
});

describe("the newest page", () => {
  it("takes the page alone when nothing is loaded yet, keeping unsent messages", () => {
    const local = message("local", 50, { local_delivery_state: "failed" });
    const { messages, keptEarlier } = mergeNewestSpaceMessagePage([local], [message("a", 1)]);
    expect(messages.map((m) => m.id)).toEqual(["a", "local"]);
    expect(keptEarlier).toBe(false);
  });

  it("keeps earlier loaded messages when the page overlaps them", () => {
    const loaded = [message("a", 1), message("b", 2), message("c", 3)];
    const { messages, keptEarlier } = mergeNewestSpaceMessagePage(loaded, [
      message("c", 3),
      message("d", 4),
    ]);
    expect(messages.map((m) => m.id)).toEqual(["a", "b", "c", "d"]);
    expect(keptEarlier).toBe(true);
  });

  it("drops a gap of older messages when the page doesn't reach them", () => {
    const loaded = [message("a", 1), message("b", 2)];
    const { messages, keptEarlier } = mergeNewestSpaceMessagePage(loaded, [
      message("y", 10),
      message("z", 11),
    ]);
    expect(messages.map((m) => m.id)).toEqual(["y", "z"]);
    expect(keptEarlier).toBe(false);
  });

  it("says whether more history waits", () => {
    expect(historyAfterNewestPage("complete", 50, true, 50)).toBe("complete");
    expect(historyAfterNewestPage("more", 50, true, 50)).toBe("more");
    expect(historyAfterNewestPage(undefined, 10, false, 50)).toBe("complete");
    expect(historyAfterNewestPage(undefined, 50, false, 50)).toBe("more");
  });

  it("finds the oldest message the server has", () => {
    expect(
      oldestServerMessage([message("l", 1, { local_delivery_state: "sending" }), message("s", 2)])
        ?.id,
    ).toBe("s");
  });
});

describe("events patching messages", () => {
  const current = [
    message("m", 1, { reactions: [{ emoji: "👍", count: 1, reacted_by_me: true }] }),
  ];

  it("leaves pins alone", () => {
    expect(patchedBySpaceEvent(current, event("message.pinned", {}), "me")).toBe(current);
  });

  it("puts in an edit, keeping artifacts and edit time it doesn't name", () => {
    const edited = patchedBySpaceEvent(
      current,
      event("message.updated", { content: [{ type: "text", text: "new" }] }, { entity_id: "m" }),
      "me",
    );
    expect(edited?.[0].content).toEqual([{ type: "text", text: "new" }]);
    expect(edited?.[0].artifacts).toEqual([]);
    const withFiles = patchedBySpaceEvent(
      current,
      event("message.updated", {
        message_id: "m",
        content: [],
        artifacts: [{ id: "f" }],
        edited_at: "t",
      }),
      "me",
    );
    expect(withFiles?.[0].artifacts).toEqual([{ id: "f" }]);
    expect(withFiles?.[0].edited_at).toBe("t");
    expect(
      patchedBySpaceEvent(current, event("message.updated", { message_id: "m" }), "me"),
    ).toBeNull();
  });

  it("updates reaction counts and whether the reader reacted", () => {
    const added = patchedBySpaceEvent(
      current,
      event(
        "message.reaction_added",
        {
          message_id: "m",
          emoji: "🎉",
          reactions: [{ emoji: "👍", count: 2 }, { emoji: "🎉", count: 1 }, { emoji: 3 }],
        },
        { actor_user_id: "me" },
      ),
      "me",
    );
    expect(added?.[0].reactions).toEqual([
      { emoji: "👍", count: 2, reacted_by_me: true },
      { emoji: "🎉", count: 1, reacted_by_me: true },
    ]);
    const removedByOther = patchedBySpaceEvent(
      current,
      event(
        "message.reaction_removed",
        { message_id: "m", emoji: "👍", reactions: [{ emoji: "👍", count: 0 }] },
        { actor_user_id: "ana" },
      ),
      "me",
    );
    expect(removedByOther?.[0].reactions).toEqual([{ emoji: "👍", count: 0, reacted_by_me: true }]);
    const removedMine = patchedBySpaceEvent(
      [message("m", 1)],
      event(
        "message.reaction_removed",
        { message_id: "m", emoji: "👍", reactions: [{ emoji: "👍", count: 0 }] },
        {
          actor_user_id: "me",
        },
      ),
      "me",
    );
    expect(removedMine?.[0].reactions).toEqual([{ emoji: "👍", count: 0, reacted_by_me: false }]);
    expect(
      patchedBySpaceEvent(current, event("message.reaction_added", { message_id: "m" }), "me"),
    ).toBeNull();
  });

  it("returns nothing for events it doesn't patch", () => {
    expect(patchedBySpaceEvent(current, event("message.created", {}), "me")).toBeNull();
  });

  it("reads a whole message out of an event only when it is complete", () => {
    const whole = message("m", 1);
    expect(messageFromSpaceEvent(event("message.created", { ...whole }))?.id).toBe("m");
    expect(messageFromSpaceEvent(event("node.created", { ...whole }))).toBeUndefined();
    expect(messageFromSpaceEvent(event("message.created", { ...whole, seq: "1" }))).toBeUndefined();
  });
});

describe("mentions in typed text", () => {
  const members = [
    { user_id: "u1", name: "Ana" },
    { user_id: "u2", name: "Ana Maria" },
    { user_id: "u3", name: " " },
  ] as SpaceMember[];

  it("is plain text when nobody can be mentioned", () => {
    expect(buildMessageSpans("hi @Ana", [])).toEqual([{ type: "text", text: "hi @Ana" }]);
  });

  it("turns names, agents and roles into mentions, longest name first", () => {
    expect(
      buildMessageSpans(
        "@ana maria and @Scout, ask @Mods!",
        members,
        [{ agent_id: "a1", agent_name: "Scout" }],
        [{ id: "r1", name: "Mods" }],
      ),
    ).toEqual([
      { type: "mention", user_id: "u2", label: "Ana Maria" },
      { type: "text", text: " and " },
      { type: "mention", agent_id: "a1", label: "Scout" },
      { type: "text", text: ", ask " },
      { type: "mention", role_id: "r1", label: "Mods" },
      { type: "text", text: "!" },
    ]);
  });

  it("leaves an ambiguous name as text and joins the text around it", () => {
    expect(
      buildMessageSpans("hi @Sam there", [
        { user_id: "a", name: "Sam" },
        { user_id: "b", name: "sam" },
      ] as SpaceMember[]),
    ).toEqual([{ type: "text", text: "hi @Sam there" }]);
  });

  it("does not match a name inside a longer word", () => {
    expect(buildMessageSpans("@Anaxagoras", members)).toEqual([
      { type: "text", text: "@Anaxagoras" },
    ]);
  });
});
