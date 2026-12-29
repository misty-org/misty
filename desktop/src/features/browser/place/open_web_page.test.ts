import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useBrowserTabs } from "./browser_tabs";
import { readOpenWebPage } from "./open_web_page";
import { useLivePages, type LivePage } from "./web_pages";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const live = { view: "page-1", loading: false } as LivePage;

function open(change: { private?: boolean } = {}) {
  const tab = { id: "t", url: "https://bank.example/a?token=s3", title: "Bank", usedAt: 1 };
  useBrowserTabs.setState({ tabs: [{ ...tab, ...change }], active: "t" });
  useLivePages.setState({ t: live }, true);
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

it("gives an agent the open page with its text and website", async () => {
  open();
  vi.mocked(invoke).mockResolvedValue({
    url: "https://news.example/a",
    title: "News",
    text: "Hello",
    truncated: false,
    signIn: false,
  });
  const page = await readOpenWebPage();
  expect(invoke).toHaveBeenCalledWith("browser_page_text", {
    request: { id: "page-1", scopeId: "web-page-1" },
  });
  expect(page).toMatchObject({ name: "Browser", site: "news.example", text: "Hello" });
  expect(page.facts).toContainEqual({ label: "Address", value: "https://news.example/a" });
});

it("never reads or names a private tab", async () => {
  open({ private: true });
  const page = await readOpenWebPage();
  expect(invoke).not.toHaveBeenCalled();
  expect(JSON.stringify(page)).not.toMatch(/bank/i);
});

it("leaves the full address out when the page couldn't be checked", async () => {
  open();
  vi.mocked(invoke).mockRejectedValue("This page can't be read.");
  const page = await readOpenWebPage();
  expect(JSON.stringify(page)).not.toContain("s3");
  expect(page.site).toBe("bank.example");
});
