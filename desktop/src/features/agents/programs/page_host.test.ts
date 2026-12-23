import { beforeEach, describe, expect, it, vi } from "vitest";

type Tab = { scopeId: string; taskId: string; url: string; title: string; byPerson?: boolean };

const tabs = new Map<string, Tab>();
const executeBrowserJob = vi.fn();
const closeAgentTab = vi.fn(async (id: string) => void tabs.delete(id));
const keepAgentTab = vi.fn();
const removeHostedChildTab = vi.fn(() => true);
const addressWithoutHost = vi.fn<(url: string) => Promise<void>>(async () => undefined);

vi.mock("@/features/agents/tabs/browser_tab_capabilities", () => ({
  browserTabAgentFileCapabilities: ["read"],
}));
vi.mock("@/features/agents/runs/jobs/browser_job_run", () => ({
  executeBrowserJob: (...args: unknown[]) => executeBrowserJob(...args),
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: (id: string) => tabs.get(id),
  agentTabsForTask: (taskId: string) => [...tabs.values()].filter((tab) => tab.taskId === taskId),
  closeAgentTab: (id: string) => closeAgentTab(id),
  keepAgentTab: (id: string) => keepAgentTab(id),
}));
vi.mock("@/features/agents/runs/hosted-sessions/hosted_sessions_state", () => ({
  removeHostedChildTab: (...args: unknown[]) => removeHostedChildTab(...(args as [])),
}));
vi.mock("@/features/agents/tools/address_check", () => ({
  addressWithoutHost: (url: string) => addressWithoutHost(url),
}));

const { pageHost } = await import("./page_host");
type State = Parameters<typeof pageHost>[0];

function makeState(overrides: Partial<State> = {}): State {
  return {
    job: { id: "job-1", config: { agentId: "a1" } } as State["job"],
    taskId: () => "task-1",
    signal: new AbortController().signal,
    lease: () => "lease",
    openTab: vi.fn(async (url: string) => {
      tabs.set("tab-2", { scopeId: "tab-2", taskId: "task-1", url, title: "Opened" });
      return "tab-2";
    }),
    calls: 0,
    notes: [],
    kept: new Set(),
    documents: new Map(),
    ...overrides,
  };
}

beforeEach(() => {
  tabs.clear();
  tabs.set("tab-1", {
    scopeId: "tab-1",
    taskId: "task-1",
    url: "https://shop.test/",
    title: "Shop",
  });
  tabs.set("other", { scopeId: "other", taskId: "task-2", url: "https://x.test/", title: "X" });
  executeBrowserJob.mockReset();
  removeHostedChildTab.mockReturnValue(true);
  addressWithoutHost.mockClear();
});

describe("page host", () => {
  it("opens an http page in a new tab and refuses other schemes", async () => {
    const state = makeState();
    const call = pageHost(state);
    await expect(call("open", { url: "https://a.test/page" })).resolves.toEqual({
      id: "tab-2",
      url: "https://a.test/page",
      title: "Opened",
    });
    expect(addressWithoutHost).toHaveBeenCalledWith("https://a.test/page");
    await expect(call("open", { url: "file:///etc/passwd" })).rejects.toThrow("http or https");
  });

  it("lists only the run's own tabs and finds one by its address", async () => {
    tabs.get("tab-1")!.byPerson = true;
    const call = pageHost(makeState());
    await expect(call("tabs", {})).resolves.toEqual([
      { id: "tab-1", url: "https://shop.test/", title: "Shop", addedByPerson: true },
    ]);
    await expect(call("tab", { which: "shop.test" })).resolves.toMatchObject({ id: "tab-1" });
    await expect(call("tab", { which: "x.test" })).rejects.toThrow(
      'No tab of yours is or shows "x.test"',
    );
  });

  it("refuses to act on a tab that belongs to another run", async () => {
    const call = pageHost(makeState());
    await expect(call("read", { tab: "other" })).rejects.toThrow("No tab of yours is other");
    await expect(call("read", {})).rejects.toThrow("No tab of yours is named");
    expect(executeBrowserJob).not.toHaveBeenCalled();
  });

  it("reads a page, remembering its document and following the tab's address", async () => {
    executeBrowserJob.mockResolvedValue({
      url: "https://shop.test/cart",
      title: "Cart",
      tree: "- button [ref=e1]",
      truncated: false,
      documentId: "doc-9",
    });
    const state = makeState();
    const result = await pageHost(state)("read", { tab: "tab-1", maxChars: 50 });
    expect(result).toEqual({
      url: "https://shop.test/cart",
      title: "Cart",
      tree: "- button [ref=e1]",
      truncated: false,
    });
    expect(state.documents.get("tab-1")).toBe("doc-9");
    expect(tabs.get("tab-1")).toMatchObject({ url: "https://shop.test/cart", title: "Cart" });
    const [job, , lease] = executeBrowserJob.mock.calls[0]!;
    expect(job).toMatchObject({
      id: "job-1.1",
      operation: "browser.snapshot",
      scopeId: "tab-1",
      input: { maxChars: 1000, scopeId: "tab-1" },
      config: { agentId: "a1", taskId: "task-1" },
    });
    expect(lease).toBe("lease");
  });

  it("stops with a clear message at Google's robot check", async () => {
    executeBrowserJob.mockResolvedValue({ url: "https://www.google.com/sorry/index?x=1" });
    await expect(pageHost(makeState())("read", { tab: "tab-1" })).rejects.toThrow("robot check");
  });

  it("navigates back to the known address when a page reads as blank", async () => {
    vi.useFakeTimers();
    try {
      executeBrowserJob.mockImplementation(async (job: { operation: string }) =>
        job.operation === "browser.navigate" ? {} : { url: "about:blank" },
      );
      const done = pageHost(makeState())("text", { tab: "tab-1" });
      await vi.runAllTimersAsync();
      await done;
      const operations = executeBrowserJob.mock.calls.map(([job]) => job.operation);
      expect(operations).toEqual([
        "browser.extract",
        "browser.extract",
        "browser.extract",
        "browser.navigate",
        "browser.extract",
      ]);
      expect(executeBrowserJob.mock.calls[3]![0].input).toMatchObject({
        url: "https://shop.test/",
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it("returns a page's text with what is collapsed on it, clipped to the limit", async () => {
    executeBrowserJob.mockResolvedValue({
      url: "https://shop.test/",
      title: "Shop",
      markdown: "a".repeat(5_000),
      collapsed: "hidden text",
    });
    const result = (await pageHost(makeState())("text", { tab: "tab-1", maxChars: 1_000 })) as {
      text: string;
    };
    expect(result.text).toContain("## Collapsed on the page");
    expect(result.text).toContain("hidden text");
    expect(result.text.startsWith("a".repeat(100))).toBe(true);
    expect(result.text).toContain("…");
  });

  it("finds lines on a page with their refs", async () => {
    executeBrowserJob.mockResolvedValue({ matches: ["- link Buy [ref=e4]", "plain line"] });
    await expect(pageHost(makeState())("find", { tab: "tab-1", query: "Buy" })).resolves.toEqual([
      { ref: "e4", line: "- link Buy [ref=e4]" },
      { ref: "", line: "plain line" },
    ]);
    expect(executeBrowserJob.mock.calls[0]![0].input).toMatchObject({ query: "Buy", limit: 8 });
  });

  it("goes to an address and passes on the page's note", async () => {
    executeBrowserJob.mockResolvedValue({
      url: "https://b.test/",
      snapshot: { title: "B", tree: "- note: page is slow\n- main", loaded: false },
    });
    await expect(
      pageHost(makeState())("goto", { tab: "tab-1", url: "https://b.test/" }),
    ).resolves.toEqual({
      url: "https://b.test/",
      title: "B",
      note: "- note: page is slow",
    });
  });

  it("acts on a target found by its words, with the remembered document", async () => {
    executeBrowserJob.mockImplementation(async (job: { operation: string }) => {
      if (job.operation === "browser.find") return { matches: ["- button Add [ref=e7]"] };
      return {
        steps: [{ ok: true, note: "clicked" }],
        page: { url: "https://shop.test/cart", title: "Cart" },
      };
    });
    const state = makeState();
    state.documents.set("tab-1", "doc-1");
    const result = await pageHost(state)("act", {
      tab: "tab-1",
      action: "click",
      target: "Add to cart",
      submit: true,
    });
    expect(result).toEqual({
      ok: true,
      url: "https://shop.test/cart",
      title: "Cart",
      note: "clicked",
    });
    const steps = executeBrowserJob.mock.calls.find(
      ([job]) => job.operation === "browser.steps",
    )![0];
    expect(steps.input).toMatchObject({
      documentId: "doc-1",
      steps: [{ action: "click", submit: true, ref: "e7" }],
    });
  });

  it("reads the page again and retries once when the page changed under a step", async () => {
    let attempts = 0;
    executeBrowserJob.mockImplementation(async (job: { operation: string }) => {
      if (job.operation === "browser.find") return { matches: ["[ref=e2]"] };
      if (job.operation === "browser.snapshot")
        return { url: "https://shop.test/", documentId: "doc-new" };
      attempts++;
      if (attempts === 1)
        return { steps: [{ ok: false, error: "The page changed since it was read" }] };
      return { steps: [{ ok: true }], page: { url: "https://shop.test/", title: "Shop" } };
    });
    const state = makeState();
    state.documents.set("tab-1", "doc-old");
    await expect(
      pageHost(state)("act", { tab: "tab-1", action: "click", target: { text: "Go" } }),
    ).resolves.toMatchObject({ ok: true });
    expect(attempts).toBe(2);
    expect(state.documents.get("tab-1")).toBe("doc-new");
  });

  it("does not retry a failed step aimed at a ref", async () => {
    executeBrowserJob.mockResolvedValue({ steps: [{ ok: false, error: "stale ref" }] });
    const state = makeState();
    state.documents.set("tab-1", "doc");
    await expect(
      pageHost(state)("act", { tab: "tab-1", action: "click", target: "e3" }),
    ).rejects.toThrow("stale ref");
  });

  it("waits, keeps, notes and closes tabs", async () => {
    executeBrowserJob.mockResolvedValue({ met: true });
    const state = makeState();
    const call = pageHost(state);
    await expect(call("wait", { tab: "tab-1", text: "Done" })).resolves.toEqual({ met: true });
    await expect(call("keep", { tab: "tab-1" })).resolves.toEqual({ kept: true });
    expect(state.kept.has("tab-1")).toBe(true);
    expect(keepAgentTab).toHaveBeenCalledWith("tab-1");
    await expect(call("note", { row: { a: 1 } })).resolves.toEqual({ noted: 1 });
    expect(state.notes).toEqual([{ a: 1 }]);
    await expect(call("close", { tab: "tab-1" })).resolves.toEqual({ closed: true });
    expect(state.kept.has("tab-1")).toBe(false);
    expect(closeAgentTab).toHaveBeenCalledWith("tab-1");
  });

  it("keeps the run's first tab open", async () => {
    removeHostedChildTab.mockReturnValue(false);
    await expect(pageHost(makeState())("close", { tab: "tab-1" })).rejects.toThrow("first tab");
  });

  it("caps notes and page calls, and refuses unknown calls", async () => {
    const full = makeState({ notes: Array.from({ length: 500 }, () => 1) });
    await expect(pageHost(full)("note", { row: 1 })).rejects.toThrow("at most 500 notes");
    const busy = makeState({ calls: 80 });
    await expect(pageHost(busy)("read", { tab: "tab-1" })).rejects.toThrow("at most 80 page calls");
    await expect(
      pageHost(makeState({ calls: 80 }))("open", { url: "https://a.test" }),
    ).rejects.toThrow("at most 80");
    await expect(pageHost(makeState())("fly", {})).rejects.toThrow("Unknown page call fly.");
  });

  it("sleeps for at most ten seconds", async () => {
    vi.useFakeTimers();
    try {
      let done = false;
      const sleeping = pageHost(makeState())("sleep", { ms: 60_000 }).then(() => (done = true));
      await vi.advanceTimersByTimeAsync(9_999);
      expect(done).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      await sleeping;
      expect(done).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});
