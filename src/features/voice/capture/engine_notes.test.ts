import { beforeEach, describe, expect, it, vi } from "vitest";
import { voiceEngine } from "@/features/voice/voice_engine";
import { writeNotesOnEngine } from "./engine_notes";

const run = vi.fn();

beforeEach(() => {
  run.mockReset();
  voiceEngine.provide({ run });
});

const input = {
  mode: "summary",
  title: "Standup",
  language: "en",
  template: "## Decisions",
  userNotes: "**Ship Friday**",
  turns: [
    { speaker: "You", start: 5, end: 9, text: "We ship Friday." },
    { speaker: "Ana", start: 3725, end: 3730, text: "Agreed." },
  ],
};

describe("writing notes on the default engine", () => {
  it("asks with the transcript, the person's notes and the mode, and reads the answer", async () => {
    run.mockResolvedValue({
      text: 'Here:\n```json\n{"title":"Standup","markdown":"# Notes","actionItems":[{"text":"Ship"}],"chapters":"none"}\n```',
    });
    const notes = await writeNotesOnEngine(input, "t1:summary");
    expect(notes).toEqual({
      title: "Standup",
      markdown: "# Notes",
      actionItems: [{ text: "Ship" }],
      chapters: [],
    });
    const [{ prompt, key }] = run.mock.calls[0] as [{ prompt: string; key: string }];
    expect(key).toBe("notes:t1:summary");
    expect(prompt).toContain("Mode: summary");
    expect(prompt).toContain("Title: Standup");
    expect(prompt).toContain("Language: en");
    expect(prompt).toContain("Template:\n## Decisions");
    expect(prompt).toContain("The person's notes:\n**Ship Friday**");
    expect(prompt).toContain("[0:05] You: We ship Friday.");
    expect(prompt).toContain("[1:02:05] Ana: Agreed.");
  });

  it("reads a bare object and fills missing fields", async () => {
    run.mockResolvedValue({ text: '{"markdown": 3}' });
    expect(await writeNotesOnEngine({ mode: "notes", turns: [] }, "k")).toEqual({
      title: "",
      markdown: "3",
      actionItems: [],
      chapters: [],
    });
    expect((run.mock.calls[0] as [{ prompt: string }])[0].prompt).not.toContain("Title:");
  });

  it("fails with the engine's error, or when the answer can't be read", async () => {
    run.mockResolvedValue({ text: " ", error: "Not signed in" });
    await expect(writeNotesOnEngine(input, "k")).rejects.toThrow("Not signed in");
    run.mockResolvedValue({ text: "I can't do that", error: "partial" });
    await expect(writeNotesOnEngine(input, "k")).rejects.toThrow("couldn't be read");
  });
});
