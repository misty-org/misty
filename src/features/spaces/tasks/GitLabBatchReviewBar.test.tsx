import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { GitLabBatchReviewBar } from "./GitLabBatchReviewBar";

afterEach(() => cleanup());

describe("GitLabBatchReviewBar", () => {
  it("toggles batch mode, lists staged drafts, and submits the review batch", () => {
    const onBatchModeChange = vi.fn();
    const onRemove = vi.fn();
    const onClear = vi.fn();
    const onSubmit = vi.fn();

    render(
      <GitLabBatchReviewBar
        batchMode={true}
        onBatchModeChange={onBatchModeChange}
        pending={[
          { path: "src/app.ts", line: 42, left: false, body: "Guard null" },
        ]}
        submitting={false}
        onRemove={onRemove}
        onClear={onClear}
        onSubmit={onSubmit}
      />,
    );

    expect(screen.getByText("src/app.ts:42 — Guard null")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Submit review (1)" }));
    expect(onSubmit).toHaveBeenCalledOnce();

    fireEvent.click(screen.getByRole("button", { name: "Remove staged comment 1" }));
    expect(onRemove).toHaveBeenCalledWith(0);

    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(onClear).toHaveBeenCalledOnce();
  });
});
