import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";

vi.mock("./webviews/hostShown", () => ({ hostShown: () => true }));
vi.mock("./place/WebPage", () => ({ WebPage: ({ id }: { id: string }) => <p>Page {id}</p> }));

import { PersonBrowser } from "./PersonBrowser";
import { addFavorite } from "./place/browserActions";
import { addTab, openBrowserFor, webTab, useBrowserTabs } from "./place/browserTabs";

const show = (panels = 1) =>
  render(
    <TooltipProvider>
      {Array.from({ length: panels }, (_, index) => (
        <PersonBrowser key={index} />
      ))}
    </TooltipProvider>,
  );
const openMenu = () =>
  fireEvent.pointerDown(screen.getByRole("button", { name: "Browser menu" }), {
    button: 0,
    ctrlKey: false,
  });

beforeEach(() => openBrowserFor(JSON.stringify([crypto.randomUUID(), "default", "w1"])));
afterEach(cleanup);

it("shows the person's tab beside a chat", () => {
  const id = addTab("https://a.test/");
  show();
  expect(webTab(useBrowserTabs.getState().active)?.url).toBe("https://a.test/");
  expect(screen.getByText(`Page ${id}`)).toBeTruthy();
});

it("offers everything a browser has from its menu", async () => {
  addTab("https://a.test/");
  show();
  openMenu();
  const menu = await screen.findByRole("menu");
  for (const name of [
    "Profile",
    "Bookmark this page",
    "Extensions",
    "New tab",
    "New private tab",
    "Search tabs…",
    "History",
    "Favorites",
    "Bookmarks",
    "Downloads",
    "Clear browsing data…",
    "Find…",
    "More tools",
  ])
    expect(within(menu).getByText(name), name).toBeTruthy();
});

it("shows the tabs in one panel at a time, and moves them when asked", () => {
  const id = addTab("https://a.test/");
  show(2);
  const [first, second] = screen.getAllByRole("region", { name: "Browser" });
  expect(within(second!).getByText(`Page ${id}`)).toBeTruthy();
  expect(within(first!).queryByText(`Page ${id}`)).toBeNull();
  act(() => within(first!).getByRole("button", { name: "Show them here" }).click());
  expect(within(first!).getByText(`Page ${id}`)).toBeTruthy();
  expect(within(second!).queryByText(`Page ${id}`)).toBeNull();
});

it("keeps favorites over the page once there is one", () => {
  const id = addTab("https://a.test/", { title: "Alpha" });
  show();
  expect(screen.queryByRole("toolbar", { name: "Favorites" })).toBeNull();
  act(() => addFavorite(id));
  const bar = screen.getByRole("toolbar", { name: "Favorites" });
  act(() => within(bar).getByRole("button", { name: "Alpha" }).click());
  expect(useBrowserTabs.getState().tabs).toHaveLength(2);
});
