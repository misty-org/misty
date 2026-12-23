import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  hostListFolder: vi.fn(),
  hostReadFile: vi.fn(),
  hostGetChanges: vi.fn(),
}));

vi.mock("@/features/account", () => ({
  hostListFolder: mocks.hostListFolder,
  hostReadFile: mocks.hostReadFile,
  hostGetChanges: mocks.hostGetChanges,
}));

const { RemoteFolderScreen } = await import("./RemoteFolderScreen");

beforeEach(() => {
  vi.clearAllMocks();
  mocks.hostListFolder.mockResolvedValue({
    entries: [
      { name: "src", kind: "dir" },
      { name: "README.md", kind: "file" },
    ],
  });
  mocks.hostReadFile.mockResolvedValue({ text: "# Hello", truncated: false });
  mocks.hostGetChanges.mockResolvedValue({
    git: { repo_name: "misty", branch: "main", ahead: 0, behind: 0 },
    files: [{ status: "M", path: "README.md" }],
    diff: "+hello",
    truncated: false,
  });
});

afterEach(() => {
  cleanup();
});

describe("RemoteFolderScreen", () => {
  it("lists remote files and switches to git changes view", async () => {
    render(
      <FormFactorProvider value="touch">
        <TooltipProvider shortcutHints={false}>
          <StackNavigator
            label="Devices"
            initialRoutes={[
              {
                key: "folder",
                title: "misty",
                render: () => <RemoteFolderScreen hostId="mac-1" path="/Users/dev/misty" />,
              },
            ]}
          />
        </TooltipProvider>
      </FormFactorProvider>,
    );

    await waitFor(() => expect(screen.getByText("README.md")).toBeTruthy());
    fireEvent.click(screen.getByRole("radio", { name: "Git changes" }));
    await waitFor(() =>
      expect(mocks.hostGetChanges).toHaveBeenCalledWith("mac-1", "/Users/dev/misty"),
    );
    await waitFor(() => expect(screen.getByText("main")).toBeTruthy());
  });
});
