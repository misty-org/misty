import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ patch: vi.fn(), scope: vi.fn(), request: vi.fn() }));
vi.mock("./folder_grants", () => ({
  patchFolderGrant: m.patch,
  folderGrantScope: m.scope,
  requestFolderGrant: m.request,
}));

import { GrantCards } from "./GrantCard";

const message = (grants: unknown[]) =>
  ({ id: "msg", role: "assistant", content: "", folderGrants: grants }) as never;

beforeEach(() => {
  m.patch.mockReset();
  m.scope.mockReset().mockResolvedValue("/Users/me/project");
  m.request.mockReset();
});
afterEach(cleanup);

describe("GrantCards", () => {
  it("asks for a folder, shows where it resolves, and allows it", async () => {
    m.request.mockResolvedValue("/Users/me/project");
    render(
      <GrantCards
        conversationId="c1"
        message={message([
          {
            id: "g1",
            path: "~/project",
            status: "pending",
            message: "The agent needs this folder.",
          },
        ])}
        working={false}
        onRetry={vi.fn()}
      />,
    );
    expect(screen.getByText("Folder access needed")).toBeTruthy();
    expect(screen.getByText("The agent needs this folder.")).toBeTruthy();
    await vi.waitFor(() =>
      expect(m.patch).toHaveBeenCalledWith("c1", "msg", "g1", { dir: "/Users/me/project" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Allow folder" }));
    await vi.waitFor(() =>
      expect(m.patch).toHaveBeenCalledWith("c1", "msg", "g1", {
        status: "granted",
        dir: "/Users/me/project",
      }),
    );
  });

  it("declines a folder and shows why allowing failed", async () => {
    m.request.mockRejectedValue(new Error("Folder is outside your home"));
    render(
      <GrantCards
        conversationId="c1"
        message={message([{ id: "g1", path: "/etc", dir: "/etc", status: "pending" }])}
        working={false}
        onRetry={vi.fn()}
      />,
    );
    expect(m.scope).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Allow folder" }));
    expect(await screen.findByText("Folder is outside your home")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Decline" }));
    expect(m.patch).toHaveBeenCalledWith("c1", "msg", "g1", { status: "declined" });
  });

  it("offers only Dismiss for access without a folder", () => {
    render(
      <GrantCards
        message={message([{ id: "g1", status: "pending" }])}
        working={false}
        onRetry={vi.fn()}
      />,
    );
    expect(screen.getByText("Access needed")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Allow folder" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(m.patch).not.toHaveBeenCalled();
  });

  it("offers to retry once a folder is allowed, and says when one was declined", () => {
    const onRetry = vi.fn();
    render(
      <GrantCards
        conversationId="c1"
        message={message([
          { id: "g1", path: "/a", status: "granted" },
          { id: "g2", path: "/b", status: "declined" },
        ])}
        working={false}
        retryPrompt="Try the build again"
        onRetry={onRetry}
      />,
    );
    expect(screen.getByText("Agents can now work in this folder.")).toBeTruthy();
    expect(screen.getByText("Not allowed")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(onRetry).toHaveBeenCalledWith("Try the build again");
  });
});
