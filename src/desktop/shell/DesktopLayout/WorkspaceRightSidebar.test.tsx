import { describe, expect, it } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import {
  RIGHT_SIDEBAR_PANELS,
  WorkspaceRightSidebar,
  openRightSidebar,
  toggleRightSidebar,
} from "./WorkspaceRightSidebar";
import { requestWorkspace } from "./workbench/workspaces/catalog";

describe("WorkspaceRightSidebar", () => {
  it("exposes all 8 unified panels and stays collapsed by default", () => {
    expect(RIGHT_SIDEBAR_PANELS.map((p) => p.id)).toEqual([
      "files",
      "source-control",
      "checks",
      "ports",
      "tasks",
      "activity",
      "ai-vault",
      "plugins",
    ]);
    const scope = "acct:default:win:rs-1";
    const { container } = render(<WorkspaceRightSidebar scope={scope} />);
    expect(container.firstChild).toBeNull();
  });

  it("opens on inspector request, switches panels, and toggles closed", () => {
    const scope = "acct:default:win:rs-2";
    render(<WorkspaceRightSidebar scope={scope} />);

    act(() => {
      requestWorkspace.run(scope, { kind: "inspector" });
    });
    expect(screen.getByRole("tabpanel", { name: "Ports" })).toBeTruthy();

    fireEvent.click(screen.getByRole("tab", { name: "AI Vault" }));
    expect(screen.getByRole("tabpanel", { name: "AI Vault" })).toBeTruthy();
    expect(screen.getByPlaceholderText("Search archived sessions...")).toBeTruthy();

    act(() => {
      toggleRightSidebar(scope);
    });
    expect(screen.queryByRole("tabpanel")).toBeNull();

    act(() => {
      openRightSidebar(scope, "checks");
    });
    expect(screen.getByRole("tabpanel", { name: "Checks" })).toBeTruthy();
  });
});
