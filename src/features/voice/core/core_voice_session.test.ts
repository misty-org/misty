import { beforeEach, describe, expect, it } from "vitest";
import { takeCompleteSentences } from "./core_voice_tts";
import { reportsToSpeak, shouldSpeakReportInCall } from "./core_voice_session";
import { useCoreVoiceStore } from "./core_voice_store";

describe("Core voice helpers", () => {
  beforeEach(() => {
    useCoreVoiceStore.setState({
      byChannel: {},
      busyNotice: null,
      mutedForMe: false,
      pendingReports: [],
    });
  });

  it("splits streaming text by sentence for low-latency TTS", () => {
    const first = takeCompleteSentences("On it. I started the audit in engineering");
    expect(first.sentences).toEqual(["On it."]);
    expect(first.rest).toBe("I started the audit in engineering");

    const second = takeCompleteSentences(`${first.rest}! Anything else? `);
    expect(second.sentences).toEqual(["I started the audit in engineering!", "Anything else?"]);
    expect(second.rest).toBe("");
  });

  it("speaks a report only when nobody holds the turn and the requester is still in the call", () => {
    const report = {
      spaceId: "sp1",
      content: "Audit finished: all checks passed.",
      report: {
        taskId: "t1",
        channelId: "ch1",
        threadId: "thr1",
        outcome: "done" as const,
        requestedBy: "user_ana",
      },
    };
    const present = new Set(["user_ana", "user_ben"]);

    // While Ben holds the turn, report waits.
    useCoreVoiceStore.getState().setChannelStatus("vc1", {
      state: "listening",
      holderUserId: "user_ben",
      queuedUserIds: [],
    });
    expect(shouldSpeakReportInCall(report, "vc1", present)).toBe(false);

    // Once turn is deafened and Ana is still in the call, report speaks.
    useCoreVoiceStore.getState().setChannelStatus("vc1", {
      state: "deafened",
      holderUserId: null,
      queuedUserIds: [],
    });
    expect(shouldSpeakReportInCall(report, "vc1", present)).toBe(true);

    // If Ana left the call, do not speak aloud (remains on the Core page).
    expect(shouldSpeakReportInCall(report, "vc1", new Set(["user_ben"]))).toBe(false);
  });

  it("queues only new reports of tasks this person asked for, once each", () => {
    const report = (taskId: string, requestedByUserId: string, createdAt: string) => ({
      id: taskId,
      space_id: "sp1",
      role: "assistant" as const,
      content: `Task ${taskId} finished.`,
      created_at: createdAt,
      meta: {
        report: {
          taskId,
          channelId: "ch1",
          threadId: "thr1",
          outcome: "done" as const,
          requestedBy: "ana",
          requestedByUserId,
        },
      },
    });
    const messages = [
      report("old", "user_ana", "2026-01-01T00:00:00Z"),
      report("mine", "user_ana", "2026-01-03T00:00:00Z"),
      report("theirs", "user_ben", "2026-01-03T00:00:00Z"),
      report("heard", "user_ana", "2026-01-03T00:00:00Z"),
    ];
    const queued = reportsToSpeak(
      messages,
      "sp1",
      "user_ana",
      Date.parse("2026-01-02T00:00:00Z"),
      new Set(["heard"]),
    );
    expect(queued.map((item) => item.report.taskId)).toEqual(["mine"]);
  });
});
