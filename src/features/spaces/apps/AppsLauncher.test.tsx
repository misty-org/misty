import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const installed = vi.hoisted(() => ({ apps: [] as { app_id: string }[] | null }));
const entries: Record<string, { name: string; category?: string; logo: string }> = {
  sketch: { name: "Sketch", category: "design", logo: "sketch.png" },
  paint: { name: "Paint", category: "design", logo: "" },
  tunes: { name: "Tunes", category: "media", logo: "tunes.png" },
  odd: { name: "Oddity", category: "unknown-kind", logo: "" },
};

vi.mock("./use_installed_apps", () => ({ useInstalledApps: () => installed }));
vi.mock("./third_party_apps", () => ({
  appEntry: (app: { app_id: string }) => entries[app.app_id],
  catalogLogoUrl: (entry: { logo: string }) => entry.logo,
}));

import { TooltipProvider } from "@misty/ui";
import { useRegistry } from "@/native/registry";
import { AppsLauncher, useAppLauncher } from "./AppsLauncher";

function launcher() {
  const onOpen = vi.fn();
  render(
    <TooltipProvider>
      <AppsLauncher spaceId="s 1" onOpen={onOpen} />
    </TooltipProvider>,
  );
  return onOpen;
}

const categories = [
  { id: "design", name: "Design" },
  { id: "media", name: "Media" },
  { id: "general", name: "General" },
];

beforeEach(() => {
  installed.apps = [
    { app_id: "sketch" },
    { app_id: "paint" },
    { app_id: "tunes" },
    { app_id: "odd" },
    { app_id: "ghost" },
  ];
  useRegistry.setState({ categories: categories as never });
  useAppLauncher.setState({ open: true });
});

afterEach(cleanup);

describe("AppsLauncher", () => {
  it("shows every app by name and narrows to a category, offering only categories with apps", () => {
    useRegistry.setState({ categories: [...categories, { id: "games", name: "Games" }] as never });
    launcher();
    const text = document.body.textContent ?? "";
    expect(text.indexOf("Paint")).toBeLessThan(text.indexOf("Sketch"));
    expect(text.indexOf("Sketch")).toBeLessThan(text.indexOf("Tunes"));
    expect(text).toContain("Oddity");
    expect(text).toContain("ghost");
    expect(screen.queryByRole("button", { name: "Games" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Design" }));
    expect(screen.getByRole("button", { name: /Sketch/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Tunes/ })).toBeNull();
  });

  it("opens an app in the Space and closes", () => {
    const onOpen = launcher();
    fireEvent.click(screen.getByRole("button", { name: /Tunes/ }));
    expect(onOpen).toHaveBeenCalledWith("/spaces/s%201/app/tunes");
    expect(useAppLauncher.getState().open).toBe(false);
  });

  it("narrows the apps by what is typed and opens the first on Enter", () => {
    const onOpen = launcher();
    const search = screen.getByRole("textbox", { name: "Search apps" });
    fireEvent.change(search, { target: { value: "TUN" } });
    expect(screen.queryByRole("button", { name: /Sketch/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Add app/ })).toBeNull();
    fireEvent.keyDown(search, { key: "Enter" });
    expect(onOpen).toHaveBeenCalledWith("/spaces/s%201/app/tunes");
  });

  it("says nothing matches when the search finds no app", () => {
    launcher();
    fireEvent.change(screen.getByRole("textbox", { name: "Search apps" }), {
      target: { value: "zzz" },
    });
    expect(screen.getByText("No apps match")).toBeTruthy();
  });

  it("sends the person to Explore to add an app", () => {
    installed.apps = null;
    const onOpen = launcher();
    fireEvent.click(screen.getByRole("button", { name: /Add app/ }));
    expect(onOpen).toHaveBeenCalledWith("/spaces/s%201/explore?tab=apps");
  });

  it("lists every app before the registry's categories arrive", () => {
    useRegistry.setState({ categories: [] });
    const onOpen = launcher();
    expect(screen.getByRole("button", { name: /Sketch/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Design" })).toBeNull();
    fireEvent.change(screen.getByRole("textbox", { name: "Search apps" }), {
      target: { value: "ske" },
    });
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Search apps" }), { key: "Enter" });
    expect(onOpen).toHaveBeenCalledWith("/spaces/s%201/app/sketch");
  });

  it("closes and forgets the search on Escape", () => {
    launcher();
    const search = screen.getByRole("textbox", { name: "Search apps" });
    fireEvent.change(search, { target: { value: "x" } });
    act(() => {
      fireEvent.keyDown(search, { key: "Escape" });
    });
    expect(useAppLauncher.getState().open).toBe(false);
    act(() => useAppLauncher.getState().setOpen(true));
    expect((screen.getByRole("textbox", { name: "Search apps" }) as HTMLInputElement).value).toBe(
      "",
    );
  });
});
