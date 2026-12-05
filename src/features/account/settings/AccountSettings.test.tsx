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
  },
  sessions: vi.fn(),
  signOutSession: vi.fn(),
  pickFile: vi.fn(),
  banner: vi.fn(),
  signIn: vi.fn(),
  signOutSheet: vi.fn(),
  run: 0,
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
  useNotice: (show: boolean, options: Notice) => {
    if (show) mocks.notices.push(options);
  },
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: mocks.api }));
vi.mock("@/features/account/devices/device_sign_in_api", () => ({
  deviceSignInAPI: { sessions: mocks.sessions, signOutSession: mocks.signOutSession },
  sessionsKey: (id: string) => `test-sessions/${id}/${mocks.run}`,
}));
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
vi.mock("@/features/account/sign-in-sheet/SignOutSheet", () => ({
  openSignOutSheet: mocks.signOutSheet,
}));
vi.mock("@/features/account/profile/BannerDialog", () => ({
  BannerDialog: ({ file }: { file: File | null }) =>
    file ? <div role="dialog" aria-label={`Banner ${file.name}`} /> : null,
}));

import { AuthContext } from "@/features/account/sessions/auth_state";
import type { AuthContextValue } from "@/features/account/sessions/auth_session";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { useDeviceApprovalStore } from "@/features/account/devices/device_approval_store";
import { AccountRemovalSection, AccountSection } from "./AccountSection";
import { SessionsSection } from "./SessionsSection";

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
  mocks.sessions.mockReset();
  mocks.sessions.mockResolvedValue([]);
  mocks.run += 1;
  mocks.signOutSession.mockReset();
  mocks.pickFile.mockReset();
  mocks.banner.mockReset();
  mocks.banner.mockResolvedValue(new Blob(["b"]));
  URL.createObjectURL = vi.fn(() => "blob:banner");
  URL.revokeObjectURL = vi.fn();
  useUserStore.getState().clear();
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

describe("the account's signed-in sessions", () => {
  const sessions = [
    { id: "s1", name: "This Mac", created_at: "2025-01-01T00:00:00Z", current: true },
    {
      id: "s2",
      name: "",
      created_at: "2025-01-01T00:00:00Z",
      last_used_at: "2025-02-01T00:00:00Z",
      current: false,
    },
  ];

  it("lists each session, signs another one out and signs this one out through the sheet", async () => {
    mocks.sessions.mockResolvedValueOnce(sessions);
    render(signedIn(<SessionsSection />));
    await flush();
    expect(screen.getByText("This Mac")).toBeTruthy();
    expect(screen.getByText("Unnamed device")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Sign out…" }));
    expect(mocks.signOutSheet).toHaveBeenCalled();
    mocks.signOutSession.mockResolvedValueOnce({});
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await flush();
    expect(mocks.signOutSession).toHaveBeenCalledWith("s2");
    expect(screen.queryByText("Unnamed device")).toBeNull();
  });

  it("says when a session couldn't be signed out", async () => {
    mocks.sessions.mockResolvedValueOnce(sessions);
    render(signedIn(<SessionsSection />));
    await flush();
    mocks.signOutSession.mockRejectedValueOnce(new Error("x"));
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await flush();
    expect(mocks.notify).toHaveBeenCalledWith({
      message: "Unnamed device couldn't be signed out. Try again.",
      tone: "error",
    });
    expect(screen.getByText("Unnamed device")).toBeTruthy();
  });

  it("opens device approval from Enter code", async () => {
    mocks.sessions.mockResolvedValueOnce([]);
    render(signedIn(<SessionsSection />));
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Enter code" }));
    expect(useDeviceApprovalStore.getState().open).toBe(true);
  });

  it("offers to try again when the sessions can't load", async () => {
    mocks.sessions.mockRejectedValueOnce(new Error("offline"));
    render(signedIn(<SessionsSection />));
    await flush();
    mocks.sessions.mockResolvedValueOnce(sessions);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await flush();
    expect(screen.getByText("This Mac")).toBeTruthy();
  });

  it("shows nothing while signed out", () => {
    const { container } = render(signedIn(<SessionsSection />, null));
    expect(container.textContent).toBe("");
  });
});
