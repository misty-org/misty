import type * as Actual2 from "@/api/client";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } =
    await import("@/features/agents/tools/run-state/fake_misty_db.test_support");
  return { invoke: fakeInvoke };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  publishLocalRunEvent: () => undefined,
}));
const client = vi.hoisted(() => ({ apiRequest: vi.fn(), cachedRequest: vi.fn() }));
vi.mock("@/api/client", async (actual) => ({
  ...(await actual<typeof Actual2>()),
  apiRequest: client.apiRequest,
}));
vi.mock("@/api/cache/cached_request", () => ({ cachedRequest: client.cachedRequest }));

import { changeConversationState } from "@/features/agents/tools/run-state/conversation_state";
import { rows, settings } from "@/features/agents/tools/run-state/fake_misty_db.test_support";
import { openQuestionSet } from "@/features/agents/tools/run-state/questions";
import { forgetKnownRunsForTests } from "@/features/agents/tools/run_contexts";
import { collaborationAPI } from "./api";
import { useCollaborationStore } from "./store";

const open = (runId = "run") =>
  changeConversationState("me", "chat", (state) =>
    openQuestionSet(state, {
      id: `q-${runId}`,
      runId,
      callId: "c",
      now: Date.now(),
      questions: [
        {
          header: "One",
          question: "Pick",
          multiSelect: false,
          options: [{ label: "A" }, { label: "B" }],
        },
      ],
    }),
  );

beforeEach(() => {
  rows.clear();
  settings.clear();
  client.apiRequest.mockReset();
  client.cachedRequest.mockReset();
  forgetKnownRunsForTests();
  useCollaborationStore.getState().setAccount("");
  useCollaborationStore.getState().setAccount("me");
});

it("reads and writes misty.db, and never the server", async () => {
  await collaborationAPI.setMode("chat", "plan");
  await expect(collaborationAPI.get("chat")).resolves.toMatchObject({ mode: "plan" });
  expect(client.apiRequest).not.toHaveBeenCalled();
  expect(client.cachedRequest).not.toHaveBeenCalled();
});

it("answering through the store passes the continuation on", async () => {
  const { set } = await open();
  await changeConversationState("me", "chat", (state) => ({
    next: {
      ...state,
      questionSets: state.questionSets.map((item) => ({ ...item, handedOff: true })),
    },
    result: undefined,
  }));
  await expect(
    useCollaborationStore.getState().answer(set, [{ selected: ["A"] }]),
  ).resolves.toContain("My answers to your questions:");
});
