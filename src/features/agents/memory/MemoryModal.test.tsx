import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryModal } from "./MemoryModal";
import { memoryAPI, type ChannelMemoryFile } from "./memory_api";

vi.mock("./memory_api", () => ({
  memoryAPI: {
    list: vi.fn(),
    put: vi.fn(),
    remove: vi.fn(),
  },
}));

vi.mock("./memory_v2_api", () => ({
  memoryV2API: {
    listSpacePublications: vi.fn().mockResolvedValue([]),
    listPrivateMemory: vi.fn().mockResolvedValue([]),
    putEncryptedBlob: vi.fn(),
    createPrivateMemory: vi.fn(),
    deletePrivateMemory: vi.fn(),
    publishSpaceMemory: vi.fn(),
    correctSpaceMemory: vi.fn(),
    withdrawSpaceMemory: vi.fn(),
  },
  importWorkspaceMarkdownToPrivateMemory: vi.fn().mockResolvedValue({
    imported: 0,
    skipped: 0,
    items: [],
    sourceRefs: [],
  }),
}));

vi.mock("@/features/account/core", () => ({
  useUserStore: (selector: (state: { me?: { username?: string } }) => unknown) =>
    selector({ me: { username: "ana" } }),
}));

const sampleFiles: ChannelMemoryFile[] = [
  {
    id: "m1",
    space_id: "space-1",
    channel_id: "chan-1",
    owner_handle: "",
    name: "SPACE.md",
    path: "memory/SPACE.md",
    content: "# Space notes\n\nShared context.",
    updated_by: "u1",
    updated_by_name: "Ana",
    updated_by_agent: "Codex",
    version: 1,
    updated_at: new Date().toISOString(),
  },
  {
    id: "m2",
    space_id: "space-1",
    channel_id: "chan-1",
    owner_handle: "ana",
    name: "native-editors.md",
    path: "memory/ana/native-editors.md",
    content: "# Native editors\n\nAll editors use @misty/ui.",
    updated_by: "u1",
    updated_by_name: "Ana",
    updated_by_agent: "",
    version: 2,
    updated_at: new Date().toISOString(),
  },
];

describe("MemoryModal", () => {
  beforeEach(() => {
    vi.mocked(memoryAPI.list).mockResolvedValue(sampleFiles);
    vi.mocked(memoryAPI.put).mockImplementation(async (_s, _c, body) => ({
      id: "m1",
      space_id: "space-1",
      channel_id: "chan-1",
      owner_handle: body.owner_handle,
      name: body.name,
      path: body.owner_handle ? `memory/${body.owner_handle}/${body.name}` : `memory/${body.name}`,
      content: body.content,
      updated_by: "u1",
      updated_by_name: "Ana",
      updated_by_agent: "",
      version: (body.expected_version ?? 0) + 1,
      updated_at: new Date().toISOString(),
    }));
    vi.mocked(memoryAPI.remove).mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("renders aligned Space root files and per-user folders, and only shows Discard/Save when dirty", async () => {
    render(
      <MemoryModal
        open
        onOpenChange={() => {}}
        spaceId="space-1"
        channelId="chan-1"
        channelName="engineering"
      />,
    );

    await waitFor(() => {
      expect(screen.getAllByText("SPACE.md").length).toBeGreaterThan(0);
    });
    expect(screen.getByText("ana")).toBeTruthy();
    expect(screen.getByText("native-editors.md")).toBeTruthy();
    expect(screen.getByText("Auto memory is on.")).toBeTruthy();
    expect(screen.getByText("2 files")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();

    const editor = screen.getByLabelText("Contents of SPACE.md") as HTMLTextAreaElement;
    fireEvent.change(editor, { target: { value: "# Space notes\n\nUpdated context." } });

    expect(screen.getByRole("button", { name: "Discard" })).toBeTruthy();
    const saveBtn = screen.getByRole("button", { name: "Save changes" });
    fireEvent.click(saveBtn);

    await waitFor(() => {
      expect(memoryAPI.put).toHaveBeenCalledWith("space-1", "chan-1", {
        owner_handle: "",
        name: "SPACE.md",
        content: "# Space notes\n\nUpdated context.",
        expected_version: 1,
      });
    });

    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();
    });
  });

  it("switches files and confirms before deleting", async () => {
    render(<MemoryModal open onOpenChange={() => {}} spaceId="space-1" channelId="chan-1" />);

    await waitFor(() => {
      expect(screen.getByText("native-editors.md")).toBeTruthy();
    });

    fireEvent.click(screen.getByText("native-editors.md"));
    expect(screen.getByText("memory/ana/native-editors.md")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Delete native-editors.md" }));
    await waitFor(() => {
      expect(screen.getByText("Delete native-editors.md?")).toBeTruthy();
    });
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));

    await waitFor(() => {
      expect(memoryAPI.remove).toHaveBeenCalledWith(
        "space-1",
        "chan-1",
        "ana",
        "native-editors.md",
      );
    });
  });
});
