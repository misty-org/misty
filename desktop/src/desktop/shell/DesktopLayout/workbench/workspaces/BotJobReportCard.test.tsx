import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import { useSpacesStore } from "@/features/spaces";
import { BotJobReportCard } from "./BotJobReportCard";

const mocks = vi.hoisted(() => ({
  getPage: vi.fn(),
  addToLibrary: vi.fn(),
  spaceRequest: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@misty/work/pages/pages_api", () => ({
  createPagesApi: () => ({
    get: mocks.getPage,
    addToLibrary: mocks.addToLibrary,
  }),
}));

vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
}));

function makeJob(overrides: Partial<BotJobRecord> = {}): BotJobRecord {
  return {
    id: "job_1",
    bot_id: "bot_1",
    session_id: "sess_1",
    device_id: "dev_mac",
    queue_entry_id: "",
    state: "completed",
    card_version: 2,
    title: "Verify release",
    plan: [],
    done_when: [],
    recorded_facts: [],
    taint_private: false,
    taint_outside: false,
    taint_sources: [],
    working_seconds: 125,
    cost_cents: 42,
    stuck_turns: 0,
    parent_job_id: "",
    origin_kind: "user",
    origin_bot_id: "",
    stop_reason: "",
    started_at: "2026-12-23T10:00:00Z",
    last_heartbeat_at: null,
    finished_at: "2026-12-23T10:02:05Z",
    created_at: "2026-12-23T10:00:00Z",
    updated_at: "2026-12-23T10:02:05Z",
    report: {
      done: "Prepared release checklist and ran all tests passed.",
      proof: [
        {
          at: "2026-12-23T10:01:00Z",
          kind: "test",
          summary: "cargo test --workspace",
          exit_code: 1,
          passed: false,
        },
      ],
      skipped: [{ step: "Deploy staging", reason: "Requires owner sign-off" }],
      needs_you: [{ label: "Sign in to GitHub on MacBook", action_kind: "site_signin" }],
      suggested_replies: [
        {
          id: "rep_1",
          space_id: "space_eng",
          channel_id: "chan_rel",
          text: "Release notes are ready for review.",
        },
      ],
      attached_page_ids: ["page_1"],
      working_seconds: 125,
      cost_cents: 42,
    },
    ...overrides,
  };
}

describe("BotJobReportCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSpacesStore.setState({
      spaces: [{ id: "space_eng", name: "Engineering" }] as never,
    });
    mocks.getPage.mockResolvedValue({
      id: "page_1",
      bot_id: "bot_1",
      job_id: "job_1",
      title: "Release Notes Draft",
      body: "## Changes\n- Added signed Bot cards",
      sources: [],
      not_checked: [],
      origin: "agent",
      source_detail: "",
      taint_private: true,
      taint_outside: false,
      published_artifact_id: "",
      published_space_id: "",
      revision: 1,
      trashed_at: null,
      created_at: "2026-12-23T10:02:00Z",
      updated_at: "2026-12-23T10:02:00Z",
    });
    mocks.addToLibrary.mockResolvedValue({
      page: { id: "page_1" },
      artifact_id: "art_1",
      space_id: "space_eng",
    });
    mocks.spaceRequest.mockResolvedValue({ message: { id: "msg_1" } });
  });

  afterEach(() => {
    cleanup();
  });

  it("surfaces a top proof mismatch alert when Bot prose contradicts Misty-recorded failing test exit code", async () => {
    render(<BotJobReportCard job={makeJob()} />);

    const alert = screen.getByTestId("bot-report-proof-mismatch");
    expect(alert).toBeTruthy();
    expect(alert.textContent).toMatch(/exit code 1/i);
    expect(screen.getByText("cargo test --workspace")).toBeTruthy();
    expect(screen.getByText("Exit 1")).toBeTruthy();
    expect(screen.getByText("Deploy staging")).toBeTruthy();
    expect(screen.getByText("Sign in to GitHub on MacBook")).toBeTruthy();
    expect(screen.getByText("Working time: 2m 5s")).toBeTruthy();
    expect(screen.getByText("Estimated cost: $0.42")).toBeTruthy();
    expect(await screen.findByText("Release Notes Draft")).toBeTruthy();
  });

  it("wires BotCodeReviewCard live when job report includes code diff/branch metadata with working push and draft PR actions", async () => {
    const onPushBranch = vi.fn().mockResolvedValue(undefined);
    const onOpenDraftPr = vi.fn().mockResolvedValue(undefined);
    const patch = [
      "diff --git a/src/app.ts b/src/app.ts",
      "--- a/src/app.ts",
      "+++ b/src/app.ts",
      "@@ -1,1 +1,2 @@",
      " export const a = 1;",
      "+export const b = 2;",
    ].join("\n");

    const codeJob = makeJob({
      id: "job_code",
      report: {
        done: "Implemented helper on feature branch.",
        proof: [
          {
            at: "2026-12-23T10:01:00Z",
            kind: "test",
            summary: "vitest run",
            exit_code: 0,
            passed: true,
          },
          {
            at: "2026-12-23T10:01:30Z",
            kind: "command",
            summary: "git checkout -b feat/bot-helper",
            details: patch,
          },
        ],
        skipped: [],
        needs_you: [
          {
            label: "Review branch feat/bot-helper",
            action_kind: "open_draft_pr",
            target_id: "feat/bot-helper",
          },
        ],
        attached_page_ids: [],
        working_seconds: 45,
        cost_cents: 12,
      },
    });

    render(
      <BotJobReportCard job={codeJob} onPushBranch={onPushBranch} onOpenDraftPr={onOpenDraftPr} />,
    );

    const card = screen.getByTestId("bot-code-review-job_code");
    expect(card).toBeTruthy();
    expect(card.textContent).toContain("feat/bot-helper");
    expect(card.textContent).toContain("Tests passed");

    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    await waitFor(() => {
      expect(onPushBranch).toHaveBeenCalledWith(
        "feat/bot-helper",
        codeJob,
        expect.objectContaining({ branch: "feat/bot-helper", patch }),
      );
    });

    fireEvent.click(screen.getByRole("button", { name: "Open draft PR" }));
    await waitFor(() => {
      expect(onOpenDraftPr).toHaveBeenCalledWith(
        "feat/bot-helper",
        codeJob,
        expect.objectContaining({ branch: "feat/bot-helper", patch }),
      );
    });
  });

  it("lets owner edit and post suggested Space replies and explicitly add private pages to Library", async () => {
    render(<BotJobReportCard job={makeJob()} />);

    expect(await screen.findByText("Release Notes Draft")).toBeTruthy();

    // Edit and post suggested reply as owner
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByLabelText("Edit suggested Space reply"), {
      target: { value: "Release notes verified and ready." },
    });
    fireEvent.click(screen.getByRole("button", { name: "Post" }));

    await waitFor(() => {
      expect(mocks.spaceRequest).toHaveBeenCalledWith(
        "/spaces/space_eng/conversations/chan_rel/messages",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            content: [{ type: "text", text: "Release notes verified and ready." }],
          }),
        }),
      );
    });

    // Add private page explicitly to Space Library
    fireEvent.click(screen.getByRole("button", { name: "Add to Library" }));
    const confirmButtons = screen.getAllByRole("button", { name: "Add to Library" });
    fireEvent.click(confirmButtons[confirmButtons.length - 1]!);

    await waitFor(() => {
      expect(mocks.addToLibrary).toHaveBeenCalledWith("page_1", {
        space_id: "space_eng",
        name: "Release Notes Draft",
      });
    });
  });
});
