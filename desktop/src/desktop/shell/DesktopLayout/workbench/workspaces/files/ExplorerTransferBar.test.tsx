import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  addLocalRepository,
  removeLocalRepository,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { ExplorerTransferBar, handleExplorerFileDrop } from "./ExplorerTransferBar";

const mocks = vi.hoisted(() => ({
  paste: vi.fn(),
  trash: vi.fn(),
  confirmAction: vi.fn(),
}));

vi.mock("@/features/agents/context-panel/files/files_api", () => ({
  filesAPI: {
    paste: (...args: unknown[]) => mocks.paste(...args),
    trash: (...args: unknown[]) => mocks.trash(...args),
  },
}));

vi.mock("@/shared/lib/confirm_action", () => ({
  confirmAction: (...args: unknown[]) => mocks.confirmAction(...args),
}));

describe("ExplorerTransferBar", () => {
  const scope = "explorer-transfer-bar-test";
  const createdIds: string[] = [];

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.confirmAction.mockResolvedValue(true);
    mocks.paste.mockResolvedValue({ path: "/target/a.ts" });
  });

  afterEach(() => {
    cleanup();
    for (const id of createdIds.splice(0)) {
      removeLocalRepository(scope, id);
    }
  });

  it("imports dropped file URIs after confirmation", async () => {
    const onDone = vi.fn();
    const dt = {
      files: [],
      getData: (type: string) => (type === "text/uri-list" ? "file:///Users/alice/doc.md\n" : ""),
    } as unknown as DataTransfer;

    await handleExplorerFileDrop(dt, "/Users/alice/repo", onDone);
    expect(mocks.confirmAction).toHaveBeenCalledOnce();
    expect(mocks.paste).toHaveBeenCalledWith("/Users/alice/doc.md", "/Users/alice/repo");
    expect(onDone).toHaveBeenCalledOnce();
  });

  it("previews and runs a cross-checkout transfer when multiple repositories exist", async () => {
    const a = addLocalRepository(scope, { path: "/Users/alice/repo-a", name: "Repo A" });
    const b = addLocalRepository(scope, { path: "/Users/alice/repo-b", name: "Repo B" });
    if (a) createdIds.push(a.id);
    if (b) createdIds.push(b.id);

    const onDone = vi.fn();
    render(
      <ExplorerTransferBar
        scope={scope}
        sourceRoot="/Users/alice/repo-a"
        defaultPath="src/index.ts"
        onDone={onDone}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Transfer" }));
    await waitFor(() =>
      expect(
        screen.getByText("/Users/alice/repo-a/src/index.ts -> /Users/alice/repo-b/src/index.ts"),
      ).toBeTruthy(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Confirm transfer" }));
    await waitFor(() => expect(onDone).toHaveBeenCalledOnce());
    expect(mocks.paste).toHaveBeenCalledWith(
      "/Users/alice/repo-a/src/index.ts",
      "/Users/alice/repo-b/src",
    );
  });
});
