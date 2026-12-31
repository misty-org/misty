import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  set: vi.fn(),
  notify: vi.fn(),
  openSettings: vi.fn(),
  secondFactor: true,
}));

vi.mock("./spaceSecurity", async (original) => ({
  ...(await original<object>()),
  spaceSecurityAPI: { get: mocks.get, set: mocks.set },
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@/features/settings", async (original) => ({
  ...(await original<object>()),
  openSettings: mocks.openSettings,
}));
vi.mock("@/features/account", () => ({
  useUserStore: (select: (state: { me: { second_factor: boolean } }) => unknown) =>
    select({ me: { second_factor: mocks.secondFactor } }),
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { APIRequestError } from "@/api/client/errors";
import { useSettingsDraftsHost } from "@/features/spaces/components/SettingsDrafts";
import { SpaceSecuritySection } from "./SpaceSecuritySection";

const team: Space = {
  id: "s1",
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 2,
  pending_count: 0,
  is_shared: true,
  avatar_version: 0,
  created_at: "",
  updated_at: "",
};

function Preferences({ children }: { children: ReactNode }) {
  const drafts = useSettingsDraftsHost(() => undefined);
  return drafts.provide(
    <div>
      {children}
      {drafts.bar}
    </div>,
  );
}

const flush = () => act(async () => new Promise((resolve) => setTimeout(resolve, 0)));

function show(space: Space = team) {
  return render(
    <TooltipProvider>
      <Preferences>
        <SpaceSecuritySection space={space} />
      </Preferences>
    </TooltipProvider>,
  );
}

const switchNamed = (name: string) => screen.getByRole("switch", { name }) as HTMLButtonElement;

beforeEach(() => {
  mocks.get.mockReset();
  mocks.set.mockReset();
  mocks.notify.mockReset();
  mocks.openSettings.mockReset();
  mocks.secondFactor = true;
  mocks.get.mockResolvedValue({ approve_joins: false, require_second_factor: false });
});
afterEach(cleanup);

describe("a Space's security", () => {
  it("is not shown to a member who isn't an admin", () => {
    const { container } = show({ ...team, role: "member", permissions: [] });
    expect(container.textContent).toBe("");
    expect(mocks.get).not.toHaveBeenCalled();
  });

  it("stages both switches and saves them together", async () => {
    mocks.set.mockImplementation(async (_space: string, settings: unknown) => settings);
    show();
    await flush();
    fireEvent.click(switchNamed("Require two-factor authentication"));
    fireEvent.click(switchNamed("Approve joins"));
    expect(mocks.set).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await flush();
    expect(mocks.set).toHaveBeenCalledWith("s1", {
      approve_joins: true,
      require_second_factor: true,
    });
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();
  });

  it("asks someone without two-factor to turn it on before requiring it", async () => {
    mocks.secondFactor = false;
    show();
    await flush();
    expect(switchNamed("Require two-factor authentication").disabled).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Turn on" }));
    expect(mocks.openSettings).toHaveBeenCalledWith("two-factor");
  });

  it("says why the server refused to require two-factor", async () => {
    mocks.set.mockRejectedValue(new APIRequestError("Conflict", 409, "second_factor_needed"));
    show();
    await flush();
    fireEvent.click(switchNamed("Require two-factor authentication"));
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await flush();
    expect(mocks.notify).toHaveBeenCalledWith(
      expect.objectContaining({
        message: "Turn on two-factor authentication for your account first.",
        action: expect.objectContaining({ label: "Turn on" }),
      }),
    );
  });
});
