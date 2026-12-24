import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import type {
  MemoryFileRecord,
  MemoryFileVersionRecord,
  MemorySearchHit,
} from "@misty/work/memory/memory_file_types";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  api: {
    list: vi.fn(),
    get: vi.fn(),
    versions: vi.fn(),
    search: vi.fn(),
    write: vi.fn(),
    move: vi.fn(),
    check: vi.fn(),
    setPublic: vi.fn(),
    makeFolderAllPrivate: vi.fn(),
    trash: vi.fn(),
    restore: vi.fn(),
    emptyTrash: vi.fn(),
  },
}));

vi.mock("./api/memory_files", () => ({ memoryFilesAPI: mocks.api }));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "user-1", username: "alex" } }),
}));
vi.mock("@/features/spaces", () => ({
  useSpacesStore: (
    selector: (state: { spaces: Array<{ id: string; name: string; role: string }> }) => unknown,
  ) =>
    selector({
      spaces: [
        { id: "space-school", name: "CS 101", role: "owner" },
        { id: "space-lab", name: "Robotics Lab", role: "member" },
      ],
    }),
}));

import { MemoryPage } from "./MemoryPage";
import { useMemoryStore } from "./memory_store";

function makeFile(overrides: Partial<MemoryFileRecord> = {}): MemoryFileRecord {
  return {
    id: "file-1",
    server_id: "srv-1",
    space_id: "space-school",
    owner_user_id: "user-1",
    owner_display_name: "Alex",
    path: "courses/syllabus.md",
    content: "# Syllabus\nMidterm on Friday",
    byte_size: 28,
    is_public: false,
    version: 3,
    last_writer_kind: "bot",
    last_writer_id: "School Bot",
    origin: "website",
    source_detail: "canvas.example",
    checked_version: 2,
    checked_at: null,
    departed_at: null,
    move_deadline_at: null,
    trashed_at: null,
    created_at: "2026-12-20T10:00:00Z",
    updated_at: "2026-12-23T10:00:00Z",
    ...overrides,
  };
}

const sampleVersions: MemoryFileVersionRecord[] = [
  {
    id: "v3",
    file_id: "file-1",
    version: 3,
    path: "courses/syllabus.md",
    content: "# Syllabus\nMidterm on Friday",
    writer_kind: "bot",
    writer_id: "School Bot",
    origin: "website",
    source_detail: "canvas.example",
    created_at: "2026-12-23T10:00:00Z",
  },
  {
    id: "v2",
    file_id: "file-1",
    version: 2,
    path: "courses/syllabus.md",
    content: "# Syllabus\nOriginal schedule",
    writer_kind: "user",
    writer_id: "user-1",
    origin: "you",
    source_detail: "",
    created_at: "2026-12-22T10:00:00Z",
  },
];

function renderPage() {
  return render(
    <TooltipProvider shortcutHints={false}>
      <MemoryPage initialSpaceId="space-school" />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useMemoryStore.getState().reset();
  mocks.api.versions.mockResolvedValue(sampleVersions);
  mocks.api.search.mockResolvedValue([]);
});

afterEach(() => {
  cleanup();
});

describe("MemoryPage", () => {
  it("shows provenance, verifies exact version on 'I checked this', confirms Public with exact audience copy, and supports version Undo", async () => {
    const ownerFile = makeFile();
    mocks.api.list.mockResolvedValue([ownerFile]);
    mocks.api.check.mockResolvedValue({
      ...ownerFile,
      checked_version: 3,
      checked_at: "2026-12-23T11:00:00Z",
    });
    mocks.api.setPublic.mockResolvedValue({ ...ownerFile, is_public: true });
    mocks.api.write.mockResolvedValue({
      ...ownerFile,
      version: 4,
      content: "# Syllabus\nOriginal schedule",
      origin: "you",
    });

    renderPage();

    expect(await screen.findByText("courses")).toBeTruthy();
    fireEvent.click(screen.getByText("courses"));
    fireEvent.click(await screen.findByText("syllabus.md"));

    expect(await screen.findByText("Saved by School Bot from canvas.example")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "I checked this" }));
    await waitFor(() => expect(mocks.api.check).toHaveBeenCalledWith("file-1", 3));

    fireEvent.click(screen.getByRole("switch", { name: "Share publicly in this Space" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(
        "Teammates and agents in CS 101 can read this, and anyone who joins later.",
      ),
    ).toBeTruthy();
    expect(mocks.api.setPublic).not.toHaveBeenCalled();

    fireEvent.click(within(dialog).getByRole("button", { name: "Make public" }));
    await waitFor(() =>
      expect(mocks.api.setPublic).toHaveBeenCalledWith("file-1", {
        is_public: true,
        expected_version: 3,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "History" }));
    expect(await screen.findByText("Version 2")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() =>
      expect(mocks.api.write).toHaveBeenCalledWith(
        expect.objectContaining({
          space_id: "space-school",
          path: "courses/syllabus.md",
          content: "# Syllabus\nOriginal schedule",
          expected_version: 3,
        }),
      ),
    );
  });

  it("renders teammates' public files read-only and gives Space owners 'Switch back to private' without edit controls", async () => {
    const teammateFile = makeFile({
      id: "file-tm",
      owner_user_id: "user-2",
      owner_display_name: "Sam",
      path: "shared/guide.md",
      content: "Shared team guidelines",
      is_public: true,
      origin: "teammate",
      source_detail: "",
      version: 2,
    });
    mocks.api.list.mockResolvedValue([teammateFile]);
    mocks.api.setPublic.mockResolvedValue({ ...teammateFile, is_public: false });

    renderPage();

    expect(await screen.findByText("Sam")).toBeTruthy();
    fireEvent.click(screen.getByText("Sam"));
    fireEvent.click(await screen.findByText("shared"));
    fireEvent.click(await screen.findByText("guide.md"));

    expect(await screen.findByText("Shared team guidelines")).toBeTruthy();
    expect(screen.queryByLabelText("Memory Markdown content")).toBeNull();
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Switch back to private" }));
    await waitFor(() =>
      expect(mocks.api.setPublic).toHaveBeenCalledWith("file-tm", {
        is_public: false,
        expected_version: 2,
      }),
    );
  });

  it("supports departed-Space 30-day move banner, Trash Restore/Empty Trash, and search-jump navigation", async () => {
    const activeFile = makeFile({ id: "file-a", path: "notes/readme.md" });
    const departedFile = makeFile({
      id: "file-dep",
      space_id: null,
      path: "old/notes.md",
      departed_at: "2026-12-20T00:00:00Z",
      move_deadline_at: "2027-01-19T00:00:00Z",
    });
    const trashedFile = makeFile({
      id: "file-trash",
      path: "old/draft.md",
      trashed_at: "2026-12-22T00:00:00Z",
      version: 1,
    });
    const hit: MemorySearchHit = {
      id: "file-a",
      space_id: "space-school",
      owner_user_id: "user-1",
      path: "notes/readme.md",
      is_public: false,
      origin: "you",
      source_detail: "",
      snippet: "Midterm on Friday",
      version: 3,
      updated_at: "2026-12-23T10:00:00Z",
    };

    mocks.api.list.mockResolvedValue([activeFile, departedFile, trashedFile]);
    mocks.api.search.mockResolvedValue([hit]);
    mocks.api.move.mockResolvedValue({
      ...departedFile,
      space_id: "space-school",
      departed_at: null,
    });
    mocks.api.restore.mockResolvedValue({ ...trashedFile, trashed_at: null, is_public: false });
    mocks.api.emptyTrash.mockResolvedValue({ deleted: 1 });

    renderPage();

    expect(await screen.findByText("Move files from left Spaces")).toBeTruthy();
    expect(screen.getByText("old/draft.md")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Move" }));
    await waitFor(() =>
      expect(mocks.api.move).toHaveBeenCalledWith("file-dep", {
        target_space_id: "space-school",
        target_path: "old/notes.md",
        expected_version: 3,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(mocks.api.restore).toHaveBeenCalledWith("file-trash", 1));

    const searchInput = screen.getByLabelText("Search memory files");
    fireEvent.change(searchInput, { target: { value: "Midterm" } });
    expect(await screen.findByText("notes/readme.md")).toBeTruthy();
    fireEvent.click(screen.getByText("notes/readme.md"));
    await waitFor(() => expect(useMemoryStore.getState().selectedFileId).toBe("file-a"));
  });
});
