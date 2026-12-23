import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RenderErrorBoundary } from "./RenderErrorBoundary";

function Broken({ message }: { message: string }): never {
  throw new Error(message);
}

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  localStorage.clear();
  sessionStorage.clear();
});
afterEach(cleanup);

describe("RenderErrorBoundary", () => {
  it("shows its children while nothing fails", () => {
    render(
      <RenderErrorBoundary>
        <span>All good</span>
      </RenderErrorBoundary>,
    );
    expect(screen.getByText("All good")).toBeTruthy();
  });

  it("says the workspace failed, with the reason and Try again", () => {
    render(
      <RenderErrorBoundary>
        <Broken message="Cannot read the layout" />
      </RenderErrorBoundary>,
    );
    expect(screen.getByRole("heading", { name: "Workspace render failed" })).toBeTruthy();
    expect(screen.getByText("Cannot read the layout")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("says a tab failed and offers to reload Misty", () => {
    render(
      <RenderErrorBoundary scope="tab">
        <Broken message="Rendered more hooks than during the previous render." />
      </RenderErrorBoundary>,
    );
    expect(screen.getByRole("heading", { name: "This tab could not be loaded" })).toBeTruthy();
    expect(sessionStorage.getItem("misty.renderRecovery.hookOrder.v1")).toBeNull();
    localStorage.setItem("misty.providers.multipanel.v1", "{}");
    sessionStorage.setItem("misty.renderRecovery.hookOrder.v1", "1");
    fireEvent.click(screen.getByRole("button", { name: "Reload Misty" }));
    expect(localStorage.getItem("misty.providers.multipanel.v1")).toBeNull();
    expect(localStorage.getItem("misty.explorer.resetWorkspaceOnNextLoad.v1")).toBe("1");
    expect(sessionStorage.getItem("misty.renderRecovery.hookOrder.v1")).toBeNull();
  });

  it("recovers once from a hook order mismatch by clearing saved layouts", () => {
    localStorage.setItem("misty.explorer.fileTable.columnWidths", "[1,2]");
    render(
      <RenderErrorBoundary>
        <Broken message="Rendered fewer hooks than expected." />
      </RenderErrorBoundary>,
    );
    expect(sessionStorage.getItem("misty.renderRecovery.hookOrder.v1")).toBe("1");
    expect(localStorage.getItem("misty.explorer.fileTable.columnWidths")).toBeNull();
    cleanup();
    localStorage.setItem("misty.explorer.fileTable.columnWidths", "[3]");
    render(
      <RenderErrorBoundary>
        <Broken message="Rendered fewer hooks than expected." />
      </RenderErrorBoundary>,
    );
    expect(localStorage.getItem("misty.explorer.fileTable.columnWidths")).toBe("[3]");
  });
});
