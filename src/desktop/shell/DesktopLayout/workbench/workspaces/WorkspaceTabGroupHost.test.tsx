import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { openWorktreeTab, useWorktreeTabLayout } from "./workspace_tab_groups";
import { WorkspaceTabGroupHost } from "./WorkspaceTabGroupHost";

function Harness({ scope, workspaceId }: { scope: string; workspaceId: string }) {
  const layout = useWorktreeTabLayout(scope, workspaceId);
  return (
    <WorkspaceTabGroupHost
      scope={scope}
      workspaceId={workspaceId}
      workspaceName="App"
      layout={layout}
    />
  );
}

describe("WorkspaceTabGroupHost", () => {
  it("switches, pins, splits, and closes worktree tabs", () => {
    const scope = "acct:default:win:host-1";
    const workspaceId = "local-11111111-1111-1111-1111-111111111111";
    openWorktreeTab(scope, workspaceId, {
      kind: "editor",
      title: "index.ts",
      target: "src/index.ts",
    });
    openWorktreeTab(scope, workspaceId, { kind: "terminal", title: "Shell" });

    render(<Harness scope={scope} workspaceId={workspaceId} />);
    expect(screen.getByRole("tab", { name: /Shell/ }).getAttribute("aria-selected")).toBe("true");

    fireEvent.click(screen.getByRole("tab", { name: /index.ts/ }));
    expect(screen.getByRole("tab", { name: /index.ts/ }).getAttribute("aria-selected")).toBe(
      "true",
    );

    fireEvent.click(screen.getByRole("button", { name: "Pin tab" }));
    expect(screen.getByRole("button", { name: "Unpin tab" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Split right" }));
    expect(screen.getAllByRole("tablist")).toHaveLength(2);

    fireEvent.click(screen.getByRole("button", { name: "Close index.ts" }));
    expect(screen.getAllByRole("tablist")).toHaveLength(1);
  });
});
