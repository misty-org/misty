import { act, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { usePreviewTarget } from "@features/agents/work/previewTarget";
import { useWorkspacePreview } from "./WorkspacePreview";

const host = vi.hoisted(() => ({ invoke: vi.fn(), openUrl: vi.fn(async () => undefined) }));
vi.mock("@api/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: host.openUrl }));
vi.mock("@app/windows", async () =>
  (await import("@/tests/mocks/viewFocus")).viewFocusMock(() => true),
);
vi.mock("@features/agents", () => ({}));
vi.mock("@features/browser", () => ({}));

function Workspace() {
  return useWorkspacePreview("scope", "workspace", "tab", "/one").surface ?? <p>Workspace</p>;
}

it("opens the system browser where Misty's Browser is off", () => {
  (window as { __MISTY_PLATFORM__?: unknown }).__MISTY_PLATFORM__ = { platform: "ios" };
  render(<Workspace />);
  const { target } = usePreviewTarget.getState();
  act(() => target!.open("mode-terminal-one", "http://localhost:4321"));
  expect(host.openUrl).toHaveBeenCalledWith("http://localhost:4321");
  expect(host.invoke).not.toHaveBeenCalled();
  expect(screen.getByText("Workspace")).toBeTruthy();
});
