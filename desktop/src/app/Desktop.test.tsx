import { act } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  calls: [] as string[],
}));

vi.mock("@app/setup/featureSeamsDesktop", () => ({}));
vi.mock("@app/setup/settingsEffects", () => ({}));
vi.mock("@app/setup/settingsSections", () => ({}));
vi.mock("@app/styles/styles.css", () => ({}));
vi.mock("@app/desktop-shell/DesktopLayout", () => ({}));
vi.mock("@features/agents/hostAgentsRuntime", () => ({
  initializeHostAgentsRuntime: () => host.calls.push("agents"),
}));
vi.mock("@shared/platform/openExternalLink", () => ({
  installExternalLinkRouting: () => host.calls.push("links"),
}));
vi.mock("@features/settings", () => ({ applyCachedAppTheme: () => host.calls.push("theme") }));
vi.mock("@shared/lib/uiStorage", () => ({ installUiStorage: () => host.calls.push("storage") }));
vi.mock("@api/deployment/serverChoice", () => ({
  loadServerChoice: async () => host.calls.push("server"),
}));
vi.mock("@app/setup/AppErrorBoundary", () => ({
  AppErrorBoundary: ({ children }: { children: ReactNode }) => <>{children}</>,
}));
vi.mock("@app/desktop-shell/DesktopApp", () => ({ App: () => <p>Misty is here</p> }));

describe("starting the desktop app", () => {
  it("sets the app up and draws the app once the server is chosen", async () => {
    const root = document.createElement("div");
    root.id = "root";
    document.body.append(root);
    const { startup } = await import("./Desktop");
    await act(async () => {
      await startup;
    });
    expect(host.calls).toEqual(
      expect.arrayContaining(["links", "agents", "theme", "storage", "server"]),
    );
    expect(root.textContent).toBe("Misty is here");
  });
});
