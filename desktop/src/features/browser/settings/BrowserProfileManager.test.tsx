import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BrowserProfileManager } from "./BrowserProfileManager";
import { browserProfileScope, getBrowserProfiles, removeBrowserProfile } from "./browser_profiles";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/api/client/session", () => ({ readAPIAccountId: () => "acct-ui" }));
vi.mock("@/features/app-windows", () => ({
  accountScopeFor: (id?: string | null) => id?.trim() || "local",
  currentProfile: () => ({ id: "prof-ui" }),
}));

const scope = browserProfileScope("acct-ui", "prof-ui");

beforeEach(() => {
  vi.clearAllMocks();
  for (const p of getBrowserProfiles(scope)) removeBrowserProfile(scope, p.id);
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === "browser_cookies_sources") {
      return [
        {
          id: "chrome-default",
          browser: "Chrome",
          profileName: "Default",
          dbPath: "/tmp/Cookies",
          kind: "chromium",
          available: true,
        },
      ];
    }
    if (command === "browser_cookies_import") {
      return {
        sourceId: "chrome-default",
        browser: "Chrome",
        imported: 12,
        skipped: 0,
        domains: ["github.com"],
      };
    }
    return undefined;
  });
});

afterEach(() => {
  cleanup();
  for (const p of getBrowserProfiles(scope)) removeBrowserProfile(scope, p.id);
});

describe("BrowserProfileManager", () => {
  it("creates, clones, and runs user-confirmed cookie import for a named profile", async () => {
    render(<BrowserProfileManager account="acct-ui" profileId="prof-ui" />);

    fireEvent.change(screen.getByLabelText("New browser profile name"), {
      target: { value: "QA" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Add profile/i }));

    expect(screen.getByText("QA")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Clone QA" }));
    expect(screen.getByText("QA copy")).toBeTruthy();

    fireEvent.click(screen.getAllByRole("button", { name: /Import cookies/i })[0]);
    await waitFor(() => expect(screen.getByText("Import cookies into QA")).toBeTruthy());

    fireEvent.change(screen.getByLabelText("Domain filter"), {
      target: { value: "github.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Confirm import" }));

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith(
        "browser_cookies_import",
        expect.objectContaining({
          request: expect.objectContaining({
            sourceId: "chrome-default",
            domains: ["github.com"],
          }),
        }),
      ),
    );
    await waitFor(() => expect(screen.getByText("12 cookies from Chrome")).toBeTruthy());
  });
});
