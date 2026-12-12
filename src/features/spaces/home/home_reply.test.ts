import { describe, expect, it } from "vitest";
import { coreConversation, coreSystemPrompt } from "./home_reply";
import type { SpaceCoreMemory, SpaceCoreMessage, SpaceOrchestrator } from "./home_api";

const core = {
  space_id: "s1",
  conversation_id: "c1",
  agent_id: "a1",
  name: "Nimbus",
  instructions: "Be brief.",
  context_text: "We ship on Fridays.",
  enabled: true,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
} satisfies SpaceOrchestrator;

const memory = (title: string, content: string): SpaceCoreMemory => ({
  id: title,
  space_id: "s1",
  title,
  content,
  category: "fact",
  created_by_user_id: "u1",
  created_by_name: "Ana",
  created_at: "2026-12-01T00:00:00Z",
});

const message = (
  role: "user" | "assistant",
  content: string,
  at: string,
  sender_name?: string,
): SpaceCoreMessage => ({ id: at, space_id: "s1", role, content, created_at: at, sender_name });

describe("Core's conversation", () => {
  it("puts the Core's name, instructions, context and memories in the system message", () => {
    const prompt = coreSystemPrompt(core, [memory("Launch", "Friday the 18th")]);
    expect(prompt).toContain("Nimbus");
    expect(prompt).toContain("Be brief.");
    expect(prompt).toContain("We ship on Fridays.");
    expect(prompt).toContain("- Launch: Friday the 18th");
  });

  it("sends the history in order without repeating the message just sent", () => {
    const messages = coreConversation(
      core,
      [],
      [
        message("user", "When do we ship?", "2026-12-11T10:02:00Z", "Ana"),
        message("assistant", "Hello Ana", "2026-12-11T10:01:00Z"),
        message("user", "Hi", "2026-12-11T10:00:00Z", "Ana"),
      ],
      "When do we ship?",
    );
    expect(messages.map((item) => [item.role, item.content])).toEqual([
      ["system", coreSystemPrompt(core, [])],
      ["user", "Ana: Hi"],
      ["assistant", "Hello Ana"],
      ["user", "When do we ship?"],
    ]);
  });
});
