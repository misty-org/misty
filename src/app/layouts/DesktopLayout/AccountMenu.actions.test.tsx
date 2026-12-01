import "@/app/feature_seams";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DropdownMenu, DropdownMenuTrigger, TooltipProvider } from "@misty/ui";

const host = vi.hoisted(() => {
  class SavedAccountSessionUnavailableError extends Error {}
  return {
    SavedAccountSessionUnavailableError,
    switchAccount: vi.fn(async (_id: string) => undefined),
    signIn: vi.fn(),
    signOut: vi.fn(),
    website: vi.fn(async (_path: string) => undefined),
    report: vi.fn(),
    openRoute: vi.fn(),
    cloud: false,
    transitioning: false,
    incoming: [] as unknown[],
  };
});

vi.mock("@/features/account", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  SavedAccountSessionUnavailableError: host.SavedAccountSessionUnavailableError,
  openSignInSheet: host.signIn,
  openSignOutSheet: host.signOut,
  openOnWebsite: host.website,
  useAccountBannerUrl: () => "",
  useAuth: () => ({
    user: { id: "me", email: "me@example.com", username: "" },
    accounts: [
      { id: "me", email: "me@example.com", username: "" },
      { id: "work", email: "work@example.com", username: "Work me" },
    ],
    transitioning: host.transitioning,
    switchAccount: host.switchAccount,
  }),
  useUserStore: (select: (state: { me: null }) => unknown) => select({ me: null }),
  useNativeSessionStore: (select: (state: { status: null }) => unknown) => select({ status: null }),
}));
vi.mock("@/features/direct", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  useFriends: () => ({ data: { incoming: host.incoming } }),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: host.openRoute }));
vi.mock("@/shared/platform/system_errors", () => ({ reportSystemError: host.report }));
vi.mock("@/api/deployment/server_choice", () => ({
  isMistyCloud: () => host.cloud,
  useServerChoice: (select: (state: { choice: null }) => unknown) => select({ choice: null }),
}));
vi.mock("./NavRail", () => ({ AccountAvatar: () => <span /> }));

const { AccountMenu } = await import("./AccountMenu");
const { useHelpDialog } = await import("./HelpDialog");

function Where() {
  const location = useLocation();
  return <output data-testid="where">{location.pathname}</output>;
}

function show(extra: { onOpenSettings?: () => void } = {}) {
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <MemoryRouter initialEntries={["/agents"]}>
        <DropdownMenu open modal={false}>
          <DropdownMenuTrigger>Account</DropdownMenuTrigger>
          <AccountMenu
            onClose={onClose}
            onOpenAccountSettings={vi.fn()}
            onOpenSettings={extra.onOpenSettings}
            onChangeBanner={vi.fn()}
            onChangePicture={vi.fn()}
            onCustomStatus={vi.fn()}
          />
        </DropdownMenu>
        <Where />
      </MemoryRouter>
    </TooltipProvider>,
  );
  return onClose;
}

const item = (name: RegExp) => screen.getByRole("menuitem", { name });

function submenu(name: RegExp) {
  fireEvent.keyDown(item(name), { key: "ArrowRight" });
  return screen.getAllByRole("menu").at(-1)!;
}

beforeEach(() => {
  host.cloud = false;
  host.transitioning = false;
  host.incoming = [];
  for (const fn of [
    host.switchAccount,
    host.signIn,
    host.signOut,
    host.website,
    host.report,
    host.openRoute,
  ])
    fn.mockClear();
  host.switchAccount.mockResolvedValue(undefined);
  host.website.mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("the account menu's actions", () => {
  it("names the person from their email and counts friend requests on Friends", () => {
    host.incoming = [{}, {}];
    show();
    expect(screen.getByRole("menu", { name: "Account" }).textContent).toContain("me");
    expect(screen.getByLabelText("2 friend requests")).toBeTruthy();
    fireEvent.click(item(/Friends/));
    expect(host.openRoute).toHaveBeenCalledWith("/friends");
  });

  it("switches to another saved account", async () => {
    const onClose = show();
    fireEvent.click(within(submenu(/Switch accounts/)).getByRole("menuitem", { name: /Work me/ }));
    await act(async () => undefined);
    expect(onClose).toHaveBeenCalled();
    expect(host.switchAccount).toHaveBeenCalledWith("work");
  });

  it("asks to sign in again when the saved session has expired", async () => {
    host.switchAccount.mockRejectedValue(new host.SavedAccountSessionUnavailableError("expired"));
    show();
    fireEvent.click(within(submenu(/Switch accounts/)).getByRole("menuitem", { name: /Work me/ }));
    await act(async () => undefined);
    expect(host.signIn).toHaveBeenCalledWith("expired", "work@example.com");
  });

  it("reports any other failure to switch", async () => {
    host.switchAccount.mockRejectedValue(new Error("network"));
    show();
    fireEvent.click(within(submenu(/Switch accounts/)).getByRole("menuitem", { name: /Work me/ }));
    await act(async () => undefined);
    expect(host.report).toHaveBeenCalledWith(
      expect.objectContaining({ scope: "account:switch", title: "Account could not be switched" }),
    );
  });

  it("adds another account from the welcome page", () => {
    show();
    fireEvent.click(
      within(submenu(/Switch accounts/)).getByRole("menuitem", { name: /Add another account/ }),
    );
    expect(screen.getByTestId("where").textContent).toBe("/welcome");
  });

  it("opens plan and billing on the website for Misty Cloud, reporting a failure", async () => {
    host.cloud = true;
    show();
    fireEvent.click(within(submenu(/Plan and billing/)).getByRole("menuitem", { name: /Get Pro/ }));
    expect(host.website).toHaveBeenCalledWith("/pricing?checkout=pro");
    host.website.mockRejectedValue(new Error("no browser"));
    fireEvent.click(
      within(submenu(/Plan and billing/)).getByRole("menuitem", { name: /Manage plan/ }),
    );
    await act(async () => undefined);
    expect(host.report).toHaveBeenCalledWith(expect.objectContaining({ scope: "account:plan" }));
  });

  it("opens Settings, Help and signing out", () => {
    vi.useFakeTimers();
    const onOpenSettings = vi.fn();
    const onClose = show({ onOpenSettings });
    fireEvent.click(item(/^Settings/));
    expect(onOpenSettings).toHaveBeenCalled();
    fireEvent.click(item(/Help/));
    act(() => void vi.runAllTimers());
    expect(useHelpDialog.getState().open).toBe(true);
    fireEvent.click(item(/Sign out/));
    expect(host.signOut).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
    vi.useRealTimers();
  });
});
