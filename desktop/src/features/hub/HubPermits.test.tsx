// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  read: vi.fn(),
  set: vi.fn(),
  currency: vi.fn(),
  takeBack: vi.fn(),
  leaveOut: vi.fn(),
}));

vi.mock("@api/native/permit", async (original) => ({
  ...(await original<object>()),
  permitRead: mocks.read,
  permitSet: mocks.set,
  permitCurrencySet: mocks.currency,
  permitYesTakeBack: mocks.takeBack,
  permitOutsideTakeBack: mocks.leaveOut,
  permitRecord: () =>
    Promise.resolve([
      {
        at: 1_798_761_600,
        action: "files.write",
        title: "Write file",
        target: "notes.md",
        provider: "codex",
        by: "you",
        result: "done",
      },
    ]),
  permitProviderRules: () =>
    Promise.resolve([{ provider: "claude", rule: "Bash(git push *)", answer: "no" }]),
}));
vi.mock("@shared/platform/tauri", () => import("@/tests/mocks/tauriHost"));
vi.mock("@features/agents", () => ({
  GuardSection: () => null,
  shortAgo: () => "1d",
  useEnginesList: () => ({ data: [{ id: "claude", installed: true }] }),
}));
vi.mock("@features/agents/sessions", () => ({
  useBotsStore: (pick: (state: object) => unknown) => pick({ botsById: {} }),
}));
vi.mock("@shared/lib/threadFoldersPort", () => ({
  openThreads: () => [{ id: "chat-1", title: "Fix the login", folderPath: "/code/harbor" }],
}));
vi.mock("@features/spaces/permissions", () => ({ PagePermits: () => null }));
vi.mock("./HubSettings", () => ({ HubSettingsBlocks: () => null }));

import type { Permit } from "@api/native/permit";
import { clearCachedResources } from "@api/cache/cachedResource";
import { HubPermits } from "./HubPermits";

const part = { reach: {}, alone: null, monthCents: null, purchaseCents: null };
const permit = (change: Partial<Permit> = {}): Permit => ({
  everyone: part,
  exceptions: [],
  currency: "USD",
  spentCents: 0,
  yeses: [],
  outside: [],
  ...change,
});

beforeEach(() => {
  mocks.read.mockReset().mockResolvedValue(permit());
  for (const mock of [mocks.set, mocks.currency, mocks.takeBack, mocks.leaveOut])
    mock.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

const rowOf = (label: string) =>
  screen.getByText(label).closest<HTMLElement>('[data-slot="settings-row"]')!;

test("a place is changed for every agent, and the rest of the permit stays", async () => {
  mocks.read.mockResolvedValue(
    permit({ everyone: { ...part, reach: { websites: "ask" }, monthCents: 2000 } }),
  );
  render(<HubPermits />);
  await screen.findByText("Your open terminals");
  fireEvent.click(within(rowOf("Your open terminals")).getByText("No"));
  await waitFor(() =>
    expect(mocks.set).toHaveBeenCalledWith(null, "", {
      ...part,
      reach: { websites: "ask", terminals: "no" },
      monthCents: 2000,
    }),
  );
});

test("a limit is saved in hundredths, and what isn't an amount changes nothing", async () => {
  render(<HubPermits />);
  const field = await screen.findByRole("textbox", { name: "In 30 days, in USD" });
  fireEvent.blur(field, { target: { value: "lots" } });
  expect(mocks.set).not.toHaveBeenCalled();
  fireEvent.blur(field, { target: { value: "25.50" } });
  await waitFor(() =>
    expect(mocks.set).toHaveBeenCalledWith(null, "", { ...part, monthCents: 2550 }),
  );
});

test("a lasting yes and a folder can be taken back", async () => {
  mocks.read.mockResolvedValue(
    permit({
      yeses: [{ id: "q1", label: "Use your terminals", chat: "chat-1", since: 1, until: null }],
      outside: [{ folder: "/code/harbor", since: 1 }],
    }),
  );
  render(<HubPermits />);
  fireEvent.click(await screen.findByRole("button", { name: "Take back Use your terminals" }));
  await waitFor(() => expect(mocks.takeBack).toHaveBeenCalledWith("q1"));
  expect(screen.getByText(/In Fix the login/)).toBeTruthy();
  const folder = screen.getByRole("button", { name: "Take back /code/harbor" });
  await waitFor(() => expect(folder).toHaveProperty("disabled", false));
  fireEvent.click(folder);
  await waitFor(() => expect(mocks.leaveOut).toHaveBeenCalledWith("/code/harbor"));
});

test("an exception is removed, and agents' own rules are only shown", async () => {
  const whom = { kind: "provider" as const, id: "codex" };
  mocks.read.mockResolvedValue(
    permit({ exceptions: [{ for: whom, name: "Codex", part: { ...part, alone: "ask" } }] }),
  );
  render(<HubPermits />);
  fireEvent.click(await screen.findByRole("button", { name: "Codex (agent)" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(mocks.set).toHaveBeenCalledWith(whom, "Codex", null));
  fireEvent.click(await screen.findByRole("button", { name: /1 rule$/ }));
  expect(rowOf("Bash(git push *)").textContent).toContain("No");
});

test("a permit that can't be read says so", async () => {
  mocks.read.mockRejectedValue(new Error("broken"));
  render(<HubPermits />);
  await screen.findByText("Couldn't read the permit");
});
