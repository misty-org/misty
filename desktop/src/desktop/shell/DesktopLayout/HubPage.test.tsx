import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AddedExtensionRepo, ExtensionHubState } from "@/features/extensions/github_repos";

const hub = vi.hoisted(() => ({
  load: vi.fn(),
  scan: vi.fn(),
  saveRepo: vi.fn(async () => {}),
  saveInstall: vi.fn(async () => {}),
}));

vi.mock("@/features/extensions/github_repos", () => ({
  fetchAndScanGitHubRepo: hub.scan,
  loadExtensionHubState: hub.load,
  removeExtensionRepo: vi.fn(async () => {}),
  saveExtensionInstall: hub.saveInstall,
  saveExtensionRepo: hub.saveRepo,
}));
vi.mock("@/features/sessions/desktop_persistence", () => ({
  desktopBotsPersistence: { list: vi.fn(async () => []) },
}));

import { HubPage } from "./HubPage";

const repo: AddedExtensionRepo = {
  repoUrl: "https://github.com/acme/tools",
  owner: "acme",
  repo: "tools",
  defaultBranch: "main",
  commitSha: "1111111aaaa",
  digestSha256: "",
  description: null,
  detectedFormats: ["skill-markdown"],
  extensions: [
    {
      id: "acme/tools:review",
      kind: "skill",
      name: "Review",
      description: "Reviews a change",
      version: "1.2.0",
      sourceFormat: "skill-markdown",
      path: "review/SKILL.md",
    },
  ],
  security: { verdict: "safe", findings: [] },
  truncated: false,
  fetchedAt: 0,
};

function open(state: Partial<ExtensionHubState>, tab: string) {
  hub.load.mockResolvedValue({ repos: [], installedIds: [], bindings: {}, ...state });
  render(
    <MemoryRouter>
      <HubPage scope="personal" route={`?tab=${tab}`} />
    </MemoryRouter>,
  );
}

beforeEach(() => vi.clearAllMocks());
afterEach(cleanup);

it("installs an extension from its row without opening its details", async () => {
  open({ repos: [repo] }, "all");
  await screen.findByText("Review");
  fireEvent.click(screen.getByRole("button", { name: "Install" }));

  await waitFor(() => expect(hub.saveInstall).toHaveBeenCalledTimes(1));
  expect(hub.saveInstall).toHaveBeenCalledWith(
    expect.objectContaining({ extensionId: "acme/tools:review", installed: true }),
  );
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("turns an installed extension off for one engine", async () => {
  open(
    {
      repos: [repo],
      installedIds: ["acme/tools:review"],
      bindings: { "acme/tools:review": { engines: ["claude", "codex"], bots: [] } },
    },
    "installed",
  );
  fireEvent.click(await screen.findByRole("button", { name: "Review" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("switch", { name: "Enable Review for Codex" }));

  expect(hub.saveInstall).toHaveBeenCalledWith({
    extensionId: "acme/tools:review",
    installed: true,
    engines: ["claude"],
    bots: [],
  });
});

it("won't add a repo the scan blocks", async () => {
  hub.scan.mockResolvedValue({
    ...repo,
    security: {
      verdict: "blocked",
      findings: [{ severity: "critical", code: "binary_file", message: "Ships a binary" }],
    },
  });
  open({}, "installed");
  fireEvent.click(screen.getByRole("button", { name: "Add GitHub repo" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "acme/tools" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Scan repo" }));

  await within(dialog).findByText("Ships a binary");
  expect(within(dialog).queryByRole("button", { name: /^Add/ })).toBeNull();
});
