import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/api/client", () => ({ apiRequest: vi.fn() }));
vi.mock("./engine_notes", () => ({ writeNotesOnEngine: vi.fn() }));

import { apiRequest } from "@/api/client";
import { captureApi } from "./capture_api";
import { writeNotesOnEngine } from "./engine_notes";

const request = vi.mocked(apiRequest);

beforeEach(() => {
  request.mockReset();
  vi.mocked(writeNotesOnEngine).mockReset();
});

describe("the transcripts api", () => {
  it("saves, reads, renames speakers in and removes transcripts", async () => {
    request.mockResolvedValue({ id: "t/1" });
    const transcript = {
      title: "Call",
      source: { kind: "mic" as const },
      language: "en",
      turns: [],
      speakers: {},
      duration_ms: 10,
    };
    await captureApi.save(transcript);
    await captureApi.get("t/1");
    await captureApi.renameSpeakers("t/1", { "Speaker 1": "Ana" });
    await captureApi.remove("t/1");
    expect(request.mock.calls).toEqual([
      ["/me/voice/transcripts", { method: "POST", body: JSON.stringify(transcript) }],
      ["/me/voice/transcripts/t%2F1"],
      [
        "/me/voice/transcripts/t%2F1",
        { method: "PATCH", body: JSON.stringify({ speakers: { "Speaker 1": "Ana" } }) },
      ],
      ["/me/voice/transcripts/t%2F1", { method: "DELETE" }],
    ]);
  });

  it("returns notes the server wrote", async () => {
    request.mockResolvedValue({ note_id: "n1", title: "Notes" });
    expect(await captureApi.notes("t1", { mode: "notes" })).toEqual({
      note_id: "n1",
      title: "Notes",
    });
    expect(writeNotesOnEngine).not.toHaveBeenCalled();
  });

  it("writes notes on this computer when the server asks, then saves them", async () => {
    const written = { title: "T", markdown: "M", actionItems: [], chapters: [] };
    request
      .mockResolvedValueOnce({ on_device: true, input: { turns: [] } })
      .mockResolvedValueOnce({ note_id: "n2", title: "T" });
    vi.mocked(writeNotesOnEngine).mockResolvedValue(written);
    expect(await captureApi.notes("t1", { mode: "actions", user_notes: "mine" })).toEqual({
      note_id: "n2",
      title: "T",
    });
    expect(writeNotesOnEngine).toHaveBeenCalledWith({ turns: [] }, "t1:actions");
    expect(request.mock.calls[1]).toEqual([
      "/me/voice/transcripts/t1/notes",
      {
        method: "POST",
        body: JSON.stringify({ mode: "actions", user_notes: "mine", result: written }),
      },
    ]);
  });
});
