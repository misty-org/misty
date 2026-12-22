import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const agents = vi.hoisted(() => ({ openSignInSheet: vi.fn() }));

vi.mock("@/features/account", () => ({
  openSignInSheet: agents.openSignInSheet,
  BannerDialog: () => null,
  useAccountPictureEditor: () => ({ open: vi.fn(), dialog: null }),
  useHostsStore: (select: (state: { devices: []; load: () => Promise<void> }) => unknown) =>
    select({ devices: [], load: () => Promise.resolve() }),
  useSessionsStore: (select: (state: { sessions: [] }) => unknown) => select({ sessions: [] }),
}));
vi.mock("@/features/settings", () => ({
  openSettings: vi.fn(),
  preloadSettingsWorkspace: () => Promise.resolve(),
}));
vi.mock("@/features/voice", () => ({
  CallAudioControls: ({ reverse }: { reverse?: boolean }) =>
    reverse ? (
      <>
        <button type="button">Deafen</button>
        <button type="button">Mute</button>
      </>
    ) : (
      <>
        <button type="button">Mute</button>
        <button type="button">Deafen</button>
      </>
    ),
}));
vi.mock("./NavRail", () => ({
  AccountNavButton: (props: object) => (
    <button type="button" {...props}>
      Account
    </button>
  ),
}));
vi.mock("./AccountMenu", () => ({ AccountMenu: () => null }));
vi.mock("@/features/presence", () => ({
  CustomStatusDialog: () => null,
  presenceLabel: { online: "Online" },
  useMyCustomStatus: () => "",
  useMyShownPresence: () => "online",
  useStatusMirror: () => undefined,
}));

import { NoticeViewport } from "@misty/ui";
import { RailAccount } from "./SidebarAccountBar";
import { AccountIsland } from "./AccountIsland";

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function renderRow(props: { sessionExpired?: boolean }) {
  const onSignIn = vi.fn();
  render(
    <>
      <NoticeViewport />
      <AccountIsland
        open={false}
        onOpenChange={vi.fn()}
        onOpenAccountSettings={vi.fn()}
        settingsOpen={false}
        onSettingsClick={vi.fn()}
        onSignIn={onSignIn}
        {...props}
      />
    </>,
  );
  return onSignIn;
}

it("shows the account button while signed in, and no Sync button", () => {
  renderRow({});
  expect(screen.getByRole("button", { name: "Account" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Sync" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(
    screen.getAllByRole("button").map((b) => b.textContent || b.getAttribute("aria-label")),
  ).toEqual(["Account", "Edit picture", "Mute", "Deafen", "Settings"]);
});

it("removes the account and says to sign in while the session is expired", async () => {
  const onSignIn = renderRow({ sessionExpired: true });
  expect(screen.queryByRole("button", { name: "Account" })).toBeNull();
  expect(await screen.findByText(/You've been signed out/)).toBeTruthy();
  const [rowButton, noticeButton] = screen.getAllByRole("button", { name: "Sign in" });
  fireEvent.click(rowButton);
  expect(onSignIn).toHaveBeenLastCalledWith(true);
  fireEvent.click(noticeButton);
  expect(onSignIn).toHaveBeenCalledTimes(2);
  await waitFor(() => expect(screen.queryByText(/You've been signed out/)).toBeNull());
});

it.each(["left", "right"] as const)(
  "shows audio and live call actions directly on the %s rail",
  (side) => {
    const open = vi.fn();
    render(
      <RailAccount
        side={side}
        call={
          <button type="button" onClick={open}>
            Return to call
          </button>
        }
      >
        <AccountIsland
          open={false}
          onOpenChange={vi.fn()}
          onOpenAccountSettings={vi.fn()}
          settingsOpen={false}
          onSettingsClick={vi.fn()}
          onSignIn={vi.fn()}
        />
      </RailAccount>,
    );
    expect(screen.getByRole("button", { name: "Settings" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Account" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Audio controls" })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Mute" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Deafen" })).toBeTruthy();
    expect(
      screen.getAllByRole("button").map((b) => b.textContent || b.getAttribute("aria-label")),
    ).toEqual(["Settings", "Return to call", "Deafen", "Mute", "Account"]);
    fireEvent.click(screen.getByRole("button", { name: "Return to call" }));
    expect(open).toHaveBeenCalledTimes(1);
  },
);
