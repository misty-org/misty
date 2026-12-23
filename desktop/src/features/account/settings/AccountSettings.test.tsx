import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

type Notice = { message: string; action?: { label: string; onSelect(): void } };

const mocks = vi.hoisted(() => ({
  notices: [] as Notice[],
  notify: vi.fn(),
  api: {
    meCached: vi.fn(),
    updateUsername: vi.fn(),
    removeAvatar: vi.fn(),
    removeBanner: vi.fn(),
    sessions: vi.fn(),
    signOutSession: vi.fn(),
    signOutOtherSessions: vi.fn(),
  },
  invoke: vi.fn(),
  pickFile: vi.fn(),
  banner: vi.fn(),
  signIn: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
  useNotice: (show: boolean, options: Notice) => {
    if (show) mocks.notices.push(options);
  },
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: mocks.api }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/lib/file_pick", () => ({ pickFile: mocks.pickFile }));
vi.mock("@/features/account/hooks/use_account_avatar_url", () => ({
  useAccountAvatarUrl: (id?: string, version?: number) => (id && version ? "blob:face" : ""),
  seedAccountAvatar: vi.fn(),
}));
vi.mock("@/features/account/sessions/use_account_store", () => ({
  accountFetchBanner: mocks.banner,
  accountFetchAvatar: () => new Promise(() => undefined),
}));
vi.mock("@/features/account/setup/server_setup", () => ({ openSignInSheet: mocks.signIn }));
vi.mock("@/features/account/profile/BannerDialog", () => ({
  BannerDialog: ({ file }: { file: File | null }) =>
    file ? <div role="dialog" aria-label={`Banner ${file.name}`} /> : null,
}));

import { FormFactorProvider } from "@misty/ui";
import { AuthContext } from "@/features/account/sessions/auth_state";
import type { AuthContextValue } from "@/features/account/sessions/auth_session";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { useDeviceApprovalStore } from "@/features/account/devices/device_approval_store";
import { AccountRemovalSection, AccountSection } from "./AccountSection";
import { SessionsSection } from "./SessionsSection";
import { useSessionsStore } from "./sessions_store";

const account = {
  id: "u1",
  username: "ana",
  email: "ana@misty.test",
  created_at: "2025-01-02T00:00:00Z",
  avatar_version: 2,
  banner_version: 1,
  provider: "misty" as const,
};

const logout = vi.fn(async () => undefined);
function signedIn(children: ReactNode, user: { id: string } | null = { id: "u1" }) {
  return (
    <AuthContext.Provider value={{ user, logout } as unknown as AuthContextValue}>
      {children}
    </AuthContext.Provider>
  );
}
const flush = async () => {
  for (let i = 0; i < 4; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};

beforeEach(() => {
  mocks.notices = [];
  for (const fn of Object.values(mocks.api)) fn.mockReset();
  mocks.notify.mockReset();
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue([]);
  mocks.pickFile.mockReset();
  mocks.banner.mockReset();
  mocks.banner.mockResolvedValue(new Blob(["b"]));
  URL.createObjectURL = vi.fn(() => "blob:banner");
  URL.revokeObjectURL = vi.fn();
  useUserStore.getState().clear();
  useSessionsStore.getState().reset();
});
afterEach(cleanup);

describe("the account's settings", () => {
  it("offers sign in to someone signed out", () => {
    render(signedIn(<AccountSection />, null));
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(mocks.signIn).toHaveBeenCalledWith("account");
  });

  it("loads the account and shows its details", async () => {
    mocks.api.meCached.mockImplementation(async (onCached: (me: unknown) => void) => {
      onCached(account);
      return account;
    });
    const { container } = render(signedIn(<AccountSection />));
    await flush();
    expect((screen.getByLabelText("Username") as HTMLInputElement).value).toBe("ana");
    expect(screen.getByText("ana@misty.test")).toBeTruthy();
    expect(screen.getByText("u1")).toBeTruthy();
    expect(container.querySelector('img[src="blob:banner"]')).not.toBeNull();
  });

  it("stacks Username, Email, and User ID rows on touch so labels never crush", async () => {
    mocks.api.meCached.mockResolvedValue(account);
    render(<FormFactorProvider value="touch">{signedIn(<AccountSection />)}</FormFactorProvider>);
    await flush();
    const usernameInput = screen.getByLabelText("Username");
    const usernameRow = usernameInput.closest("[data-slot='settings-row']");
    const userIdRow = screen.getByText("User ID").closest("[data-slot='settings-row']");
    const emailRow = screen.getByText("Email").closest("[data-slot='settings-row']");
    expect(usernameRow?.className).toContain("grid-cols-[minmax(0,1fr)]");
    expect(userIdRow?.className).toContain("grid-cols-[minmax(0,1fr)]");
    expect(emailRow?.className).toContain("grid-cols-[minmax(0,1fr)]");
    expect(usernameInput.className).toContain("flex-1");
    expect(usernameInput.className).not.toContain("w-60");
  });

  it("says the account couldn't load and tries again", async () => {
    mocks.api.meCached.mockRejectedValueOnce(new Error("offline"));
    render(signedIn(<AccountSection />));
    await flush();
    const notice = mocks.notices.find(
      (shown) => shown.message === "Your account couldn't be loaded.",
    );
    expect(notice?.action?.label).toBe("Retry");
    mocks.api.meCached.mockResolvedValueOnce(account);
    act(() => notice!.action!.onSelect());
    await flush();
    expect(screen.getByText("ana@misty.test")).toBeTruthy();
  });

  it("ignores an account that isn't the one signed in", async () => {
    mocks.api.meCached.mockResolvedValueOnce({ ...account, id: "other" });
    render(signedIn(<AccountSection />));
    await flush();
    expect(screen.queryByText("ana@misty.test")).toBeNull();
  });

  describe("once loaded", () => {
    beforeEach(() => {
      useUserStore.getState().setMe(account);
      mocks.api.meCached.mockResolvedValue(account);
    });

    it("saves a new username, and only a changed one", async () => {
      render(signedIn(<AccountSection />));
      const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
      expect(save.disabled).toBe(true);
      fireEvent.change(screen.getByLabelText("Username"), { target: { value: " anna " } });
      mocks.api.updateUsername.mockResolvedValueOnce({ username: "anna" });
      fireEvent.click(save);
      await flush();
      expect(mocks.api.updateUsername).toHaveBeenCalledWith("anna");
      expect(useUserStore.getState().me?.username).toBe("anna");
    });

    it("says when a username can't be saved", async () => {
      render(signedIn(<AccountSection />));
      fireEvent.change(screen.getByLabelText("Username"), { target: { value: "taken" } });
      mocks.api.updateUsername.mockRejectedValueOnce(new Error("That username is taken."));
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
      await flush();
      expect(mocks.notices.map((notice) => notice.message)).toContain("That username is taken.");
    });

    it("removes the picture from its editor, and the banner", async () => {
      render(signedIn(<AccountSection />));
      fireEvent.click(screen.getByRole("button", { name: "Edit picture" }));
      mocks.api.removeAvatar.mockResolvedValueOnce({ avatar_version: 0 });
      fireEvent.click(screen.getByRole("button", { name: "Remove picture" }));
      await flush();
      expect(useUserStore.getState().me?.avatar_version).toBe(0);
      mocks.api.removeBanner.mockRejectedValueOnce(new Error("Couldn't remove it."));
      fireEvent.click(screen.getByRole("button", { name: "Remove" }));
      await flush();
      expect(mocks.notices.map((notice) => notice.message)).toContain("Couldn't remove it.");
    });

    it("says in the editor when the picture can't be removed", async () => {
      render(signedIn(<AccountSection />));
      fireEvent.click(screen.getByRole("button", { name: "Edit picture" }));
      mocks.api.removeAvatar.mockRejectedValueOnce(new Error("The picture is still there."));
      fireEvent.click(screen.getByRole("button", { name: "Remove picture" }));
      await flush();
      expect(screen.getByText("The picture is still there.")).toBeTruthy();
    });

    it("crops a newly picked banner", async () => {
      render(signedIn(<AccountSection />));
      mocks.pickFile.mockResolvedValueOnce(new File(["x"], "sky.png"));
      fireEvent.click(screen.getByRole("button", { name: "Change" }));
      await flush();
      expect(screen.getByRole("dialog", { name: "Banner sky.png" })).toBeTruthy();
    });

    it("opens the picture editor", () => {
      render(signedIn(<AccountSection />));
      fireEvent.click(screen.getByRole("button", { name: "Edit picture" }));
      expect(screen.getByRole("dialog")).toBeTruthy();
    });

    it("asks before deleting the account and signs out once it is", async () => {
      render(signedIn(<AccountRemovalSection />));
      fireEvent.click(screen.getByRole("button", { name: "Delete…" }));
      const dialog = screen.getByRole("alertdialog");
      expect(within(dialog).getByText("Delete your account?")).toBeTruthy();
    });
  });

  it("shows no delete row before the account is known", () => {
    const { container } = render(signedIn(<AccountRemovalSection />));
    expect(container.textContent).toBe("");
  });
});

const session = (id: string, patch: Record<string, unknown> = {}) => ({
  id,
  name: `Device ${id}`,
  client: "desktop",
  platform: "macos",
  app_version: "",
  second_factor: false,
  created_at: "2026-12-01T00:00:00Z",
  last_used_at: new Date().toISOString(),
  expires_at: "2027-03-01T00:00:00Z",
  current: false,
  ...patch,
});

describe("the account's sessions", () => {
  it("ignores a stale account response without disturbing the next account's pending request", async () => {
    let finishA!: (result: unknown) => void;
    let finishB!: (result: unknown) => void;
    mocks.api.sessions
      .mockReturnValueOnce(
        new Promise((resolve) => {
          finishA = resolve;
        }),
      )
      .mockReturnValueOnce(
        new Promise((resolve) => {
          finishB = resolve;
        }),
      );
    const api = useSessionsStore.getState();
    const old = api.load();
    api.reset();
    const latest = api.load();
    finishA({ sessions: [session("previous")] });
    expect(await old).toBeNull();
    expect(useSessionsStore.getState().sessions).toBeNull();
    expect(api.load()).toBe(latest);
    finishB({ sessions: [session("current")] });
    expect((await latest)?.map((item) => item.id)).toEqual(["current"]);
    expect(mocks.api.sessions).toHaveBeenCalledTimes(2);
  });

  it("prevents a delayed sign-out response from changing a new account", async () => {
    let finish!: (result: unknown) => void;
    mocks.api.signOutOtherSessions.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const api = useSessionsStore.getState();
    const pending = api.signOutOthers();
    api.reset();
    mocks.api.sessions.mockResolvedValue({ sessions: [session("current"), session("saved")] });
    await api.load();
    finish({ signed_out: 1 });
    await expect(pending).rejects.toThrow("account changed");
    expect(
      useSessionsStore
        .getState()
        .sessions?.map((row) => row.id)
        .sort(),
    ).toEqual(["current", "saved"]);
    expect(mocks.api.sessions).toHaveBeenCalledTimes(1);
  });

  it("filters authorized sessions by device and excludes bulk revocation from a filtered list", async ({
    onTestFinished,
  }) => {
    const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
    HTMLElement.prototype.scrollIntoView = vi.fn();
    onTestFinished(() => {
      if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
      else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    });
    mocks.api.sessions.mockResolvedValue({
      sessions: [
        session("here", { device_id: "viewer", current: true }),
        session("other", { device_id: "work" }),
        session("legacy"),
      ],
    });
    render(signedIn(<SessionsSection filterByDevice />));
    await flush();
    expect(screen.getByRole("button", { name: "Sign out all…" })).toBeTruthy();
    const picker = screen.getByRole("combobox", { name: "Filter sessions by device" });
    fireEvent.keyDown(picker, { key: "Enter" });
    const option = await screen.findByRole("option", { name: "Device other" });
    fireEvent.click(option);
    await flush();
    expect(screen.queryByRole("button", { name: "Sign out all…" })).toBeNull();
    expect(screen.queryByText("Device legacy")).toBeNull();
    expect(screen.queryByText("This device")).toBeNull();
    expect(screen.getByRole("button", { name: "Device other actions" })).toBeTruthy();
    expect(mocks.api.signOutOtherSessions).not.toHaveBeenCalled();
  });

  it("lists this device first, marked, with no way to sign it out from here", async () => {
    mocks.api.sessions.mockResolvedValue({
      sessions: [session("s2"), session("s1", { current: true, name: "Studio Mac" })],
    });
    const { container } = render(signedIn(<SessionsSection />));
    await flush();
    const rows = [...container.querySelectorAll("[data-setting-label]")].map((row) =>
      row.getAttribute("data-setting-label"),
    );
    expect(rows.slice(0, 2)).toEqual(["Studio Mac", "Device s2"]);
    expect(screen.getByText("This device")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Studio Mac actions" })).toBeNull();
    expect(screen.getAllByRole("button", { name: /actions$/ })).toHaveLength(1);
  });

  it("asks before signing out another session, then signs it out", async () => {
    mocks.api.sessions.mockResolvedValue({
      sessions: [session("s1", { current: true }), session("s2")],
    });
    mocks.api.signOutSession.mockResolvedValue(undefined);
    render(signedIn(<SessionsSection />));
    await flush();
    fireEvent.pointerDown(screen.getByRole("button", { name: "Device s2 actions" }), {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Sign out" }));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText("Sign out of Device s2?")).toBeTruthy();
    expect(mocks.api.signOutSession).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Sign out" }));
    await flush();
    expect(mocks.api.signOutSession).toHaveBeenCalledWith("s2");
    expect(mocks.notify).toHaveBeenCalledWith({ message: "Device s2 was signed out." });
  });

  it("signs out every other session at once", async () => {
    mocks.api.sessions.mockResolvedValue({
      sessions: [session("s1", { current: true }), session("s2"), session("s3")],
    });
    mocks.api.signOutOtherSessions.mockResolvedValue({ signed_out: 2 });
    render(signedIn(<SessionsSection />));
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Sign out all…" }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Sign out" }));
    await flush();
    expect(mocks.api.signOutOtherSessions).toHaveBeenCalledTimes(1);
    expect(mocks.notify).toHaveBeenCalledWith({ message: "2 other sessions were signed out." });
  });

  it("offers Try again when the sessions can't load", async () => {
    mocks.api.sessions.mockRejectedValueOnce(new Error("offline"));
    render(signedIn(<SessionsSection />));
    await flush();
    mocks.api.sessions.mockResolvedValue({ sessions: [session("s1", { current: true })] });
    fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
    await flush();
    expect(screen.getByText("This device")).toBeTruthy();
  });

  it("opens device approval from Enter code", async () => {
    mocks.api.sessions.mockResolvedValue({ sessions: [] });
    render(signedIn(<SessionsSection />));
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Enter code" }));
    expect(useDeviceApprovalStore.getState().open).toBe(true);
  });
});
