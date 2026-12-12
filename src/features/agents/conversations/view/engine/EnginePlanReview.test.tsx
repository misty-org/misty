import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ respond: vi.fn(), setPermissionMode: vi.fn(), setMode: vi.fn() }));
vi.mock("./engine_api", () => ({ respondToPlan: m.respond }));
vi.mock("@/features/agents/plans/permission_mode", () => ({
  setPermissionMode: m.setPermissionMode,
}));
vi.mock("@/features/agents/plans/store", () => ({
  useCollaborationStore: { getState: () => ({ setMode: m.setMode }) },
}));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({
  MistyMarkdown: (props: { children: string }) => <div>{props.children}</div>,
}));

import { EnginePlanReview } from "./EnginePlanReview";
import type { ItemOf } from "@/features/agents/turns/turn_item_types";

const plan = (extra: Partial<ItemOf<"proposed_plan">> = {}): ItemOf<"proposed_plan"> => ({
  id: "item:t:proposed_plan:p1",
  threadId: "t",
  turnId: "t",
  ordinal: 0,
  status: "waiting",
  type: "proposed_plan",
  planId: "p1",
  markdown: "# Ship it\n1. Build\n2. Test",
  streaming: false,
  review: { state: "waiting", requestId: "r1" },
  ...extra,
});

beforeEach(() => {
  m.respond.mockReset();
  m.setPermissionMode.mockReset().mockResolvedValue(undefined);
  m.setMode.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("EnginePlanReview", () => {
  it("approves the plan, moves the chat to Accept edits and asks the engine to carry on", async () => {
    m.respond.mockResolvedValue({ review: { status: "approved" }, continueInAuto: true });
    const onSend = vi.fn();
    render(<EnginePlanReview item={plan()} conversationId="c1" onSend={onSend} />);
    expect(screen.getByRole("region", { name: "Plan" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    expect(await screen.findByText("Approved")).toBeTruthy();
    expect(m.respond).toHaveBeenCalledWith("p1", "approve", undefined);
    expect(m.setPermissionMode).toHaveBeenCalledWith("c1", "accept-edits");
    expect(m.setMode).toHaveBeenCalledWith("c1", "act");
    expect(onSend).toHaveBeenCalledWith("The plan is approved. Go ahead and carry it out.");
  });

  it("sends requested changes to an engine that doesn't take them natively", async () => {
    m.respond.mockResolvedValue({ review: { status: "changes_requested" }, native: false });
    const onSend = vi.fn();
    render(<EnginePlanReview item={plan()} onSend={onSend} />);
    fireEvent.click(screen.getByRole("button", { name: "Request changes" }));
    const send = screen.getByRole("button", { name: "Send changes" }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("What to change"), {
      target: { value: "  Add tests  " },
    });
    fireEvent.click(send);
    expect(await screen.findByText("Changes requested")).toBeTruthy();
    expect(m.respond).toHaveBeenCalledWith("p1", "request_changes", "Add tests");
    expect(onSend).toHaveBeenCalledWith("Add tests");
  });

  it("cancels a change request and puts a plan off for now, still open to review", async () => {
    m.respond.mockResolvedValue({ review: { status: "deferred" } });
    render(<EnginePlanReview item={plan()} />);
    fireEvent.click(screen.getByRole("button", { name: "Request changes" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    await vi.waitFor(() => expect(m.respond).toHaveBeenCalledWith("p1", "defer", undefined));
    expect(screen.getByRole("button", { name: "Approve" })).toBeTruthy();
  });

  it("shows why a decision failed", async () => {
    m.respond.mockRejectedValue(new Error("Plan expired"));
    render(<EnginePlanReview item={plan()} />);
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    expect((await screen.findByRole("alert")).textContent).toBe("Plan expired");
  });

  it("marks a plan still being written, and a settled one by its outcome", () => {
    const view = render(
      <EnginePlanReview
        item={plan({ markdown: "", streaming: true, review: { state: "draft" } })}
      />,
    );
    expect(screen.getByText("Writing")).toBeTruthy();
    expect(screen.getByText("Plan")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
    view.unmount();
    render(<EnginePlanReview item={plan({ review: { state: "superseded" } })} />);
    expect(screen.getByText("Replaced by a newer plan")).toBeTruthy();
    cleanup();
    render(<EnginePlanReview item={plan({ streaming: true, review: { state: "draft" } })} ended />);
    expect(screen.getByText("No longer current")).toBeTruthy();
    cleanup();
    render(<EnginePlanReview item={plan()} ended />);
    expect(screen.getByRole("button", { name: "Approve" })).toBeTruthy();
    cleanup();
    render(<EnginePlanReview item={plan({ review: { state: "approved" } })} />);
    expect(screen.getByText("Approved")).toBeTruthy();
  });
});
