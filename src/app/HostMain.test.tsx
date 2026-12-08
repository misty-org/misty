import { act } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  calls: [] as string[],
}));

vi.mock("./feature_seams", () => ({}));
vi.mock("./settings_effects", () => ({}));
vi.mock("./settings_sections", () => ({}));
vi.mock("@/styles/styles.css", () => ({}));
vi.mock("./layouts/DesktopLayout", () => ({}));
vi.mock("@/features/agents/host_agents_runtime", () => ({
  initializeHostAgentsRuntime: () => host.calls.push("agents"),
}));
vi.mock("@/shared/platform/open_external_link", () => ({
  installExternalLinkRouting: () => host.calls.push("links"),
}));
vi.mock("@/features/settings", () => ({ applyCachedAppTheme: () => host.calls.push("theme") }));
vi.mock("@/shared/lib/ui_storage", () => ({ installUiStorage: () => host.calls.push("storage") }));
vi.mock("@/native/registry", () => ({ followRegistry: async () => host.calls.push("registry") }));
vi.mock("@/api/deployment/server_choice", () => ({
  loadServerChoice: async () => host.calls.push("server"),
}));
vi.mock("./AppErrorBoundary", () => ({
  AppErrorBoundary: ({ children }: { children: ReactNode }) => <>{children}</>,
}));
vi.mock("./App", () => ({ App: () => <p>Misty is here</p> }));

describe("starting the desktop app", () => {
  it("sets the app up, drops retired storage and draws the app once the server is chosen", async () => {
    const root = document.createElement("div");
    root.id = "root";
    document.body.append(root);
    localStorage.setItem("misty-password-pending", "1");
    localStorage.setItem("misty-keep", "1");
    const { startup } = await import("./HostMain");
    await act(async () => {
      await startup;
    });
    expect(host.calls).toEqual(
      expect.arrayContaining([
        "links",
        "agents",
        "theme",
        "storage",
        "registry",
        "server",
      ]),
    );
    expect(localStorage.getItem("misty-password-pending")).toBeNull();
    expect(localStorage.getItem("misty-keep")).toBe("1");
    expect(root.textContent).toBe("Misty is here");
  });
});
