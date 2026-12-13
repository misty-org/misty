import { cleanup, render, screen } from "@testing-library/react";
import { FormFactorProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@/features/settings/mobile_push", () => ({
  getPushCapability: vi.fn().mockResolvedValue("not-asked"),
  requestPushPermission: vi.fn().mockResolvedValue("ready"),
}));

vi.mock("./PreferenceRow", () => ({
  PreferenceRow: () => null,
}));

import { NotificationsSection } from "./NotificationsSection";

describe("NotificationsSection", () => {
  afterEach(cleanup);

  it("uses device wording for Do not disturb on touch", () => {
    render(
      <FormFactorProvider value="touch">
        <NotificationsSection />
      </FormFactorProvider>,
    );
    expect(
      screen.getByText("Silence message, task, and agent notifications on this device."),
    ).toBeTruthy();
  });

  it("uses computer wording for Do not disturb on pointer", () => {
    render(
      <FormFactorProvider value="desktop">
        <NotificationsSection />
      </FormFactorProvider>,
    );
    expect(
      screen.getByText("Silence message, task, and agent notifications on this computer."),
    ).toBeTruthy();
  });
});
