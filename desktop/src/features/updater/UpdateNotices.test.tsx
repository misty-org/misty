import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty-ui/desktop";
import { MemoryRouter } from "react-router-dom";
import { UpdateNotices as Notices } from "./UpdateNotices";

const UpdateNotices = ({ accountScope }: { accountScope: string }) => (
  <MemoryRouter>
    <Notices accountScope={accountScope} />
  </MemoryRouter>
);

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), enabled: true, native: true }));
vi.mock("@/features/settings", () => ({
  settingsBoolean: () => mocks.enabled,
  useSettingsStore: (selector: (s: object) => unknown) => selector({}),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.0.0" }));
vi.mock("@/features/app-windows", () => ({ reserveMistyUpdate: () => () => {} }));
vi.mock("@/features/agents", () => ({
  MistyMarkdown: ({ children }: { children: string }) => <div>{children}</div>,
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ listen: async () => () => {} }),
}));
const checks = () =>
  mocks.invoke.mock.calls.filter(([command]) => command === "app_self_update_check").length;
beforeEach(() => {
  mocks.enabled = true;
  mocks.native = true;
  mocks.invoke.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

it("looks for a Misty release and opens nothing until one is found", async () => {
  render(<UpdateNotices accountScope="account" />);
  await waitFor(() => expect(checks()).toBe(1));
  expect(screen.queryByRole("dialog")).toBeNull();
});
it("preserves unsaved-work notices independently of update checks", async () => {
  mocks.enabled = false;
  render(
    <>
      <NoticeViewport />
      <UpdateNotices accountScope="account" />
    </>,
  );
  act(() =>
    window.dispatchEvent(
      new CustomEvent("misty:workspace-notice", {
        detail: "Save your changes before closing this tab.",
      }),
    ),
  );
  expect(screen.getByRole("status").textContent).toContain("Save your changes");
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  expect(checks()).toBe(0);
});
it("does not check without an account or outside the native app", () => {
  const view = render(<UpdateNotices accountScope="" />);
  expect(checks()).toBe(0);
  mocks.native = false;
  view.rerender(<UpdateNotices accountScope="account" />);
  expect(checks()).toBe(0);
});
