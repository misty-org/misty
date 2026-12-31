import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const dialogs = vi.hoisted(() => ({
  artifacts: null as null | {
    onPick(items: unknown[]): void;
    onCancel(): void;
    most: number;
    spaceId: string;
  },
  picked: [] as string[],
  pickPaths: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@/shared/lib/filePick", () => ({ pickPaths: dialogs.pickPaths }));
vi.mock("@misty-ui/desktop", () => ({ notify: dialogs.notify }));

vi.mock("@/features/spaces/artifacts/ArtifactPickerDialog", () => ({
  ArtifactPickerDialog: (props: NonNullable<typeof dialogs.artifacts>) => {
    dialogs.artifacts = props;
    return <div>Artifacts</div>;
  },
}));

import { SpaceChatPicker } from "./SpaceChatPicker";

function open(overrides: Partial<Parameters<typeof SpaceChatPicker>[0]> = {}) {
  const props = {
    spaceId: "space-1",
    source: "files" as const,
    pendingAttachmentCount: 0,
    canAttachArtifacts: true,
    canUploadAttachments: true,
    onClose: vi.fn(),
    onChooseFiles: vi.fn(),
    onChooseArtifacts: vi.fn(),
    ...overrides,
  };
  render(<SpaceChatPicker {...props} />);
  return props;
}

beforeEach(() => {
  dialogs.artifacts = null;
  dialogs.picked = [];
  dialogs.pickPaths.mockReset();
  dialogs.pickPaths.mockImplementation(() => Promise.resolve(dialogs.picked));
  dialogs.notify.mockReset();
});

afterEach(cleanup);

describe("picking what goes with a chat message", () => {
  it("uploads the files picked in the system's dialog and closes", async () => {
    dialogs.picked = ["/home/a.png", "/repo/b.txt"];
    const props = open();
    await waitFor(() => expect(props.onClose).toHaveBeenCalled());
    expect(dialogs.pickPaths).toHaveBeenCalledWith({ title: "Add to this chat", multiple: true });
    expect(props.onChooseFiles).toHaveBeenCalledWith(["/home/a.png", "/repo/b.txt"]);
  });

  it("refuses more files than the message has room for", async () => {
    dialogs.picked = ["/a", "/b"];
    const props = open({ pendingAttachmentCount: 9 });
    await waitFor(() =>
      expect(dialogs.notify).toHaveBeenCalledWith({
        message: "Add up to 1 more file here.",
        tone: "error",
      }),
    );
    expect(props.onChooseFiles).not.toHaveBeenCalled();
  });

  it("only closes when the person may not upload or picked nothing", async () => {
    dialogs.picked = ["/a"];
    const props = open({ canUploadAttachments: false });
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(props.onChooseFiles).not.toHaveBeenCalled();
  });

  it("adds the Space's artifacts with only what the message keeps of them", () => {
    const props = open({ source: "space", pendingAttachmentCount: 2 });
    expect(dialogs.pickPaths).not.toHaveBeenCalled();
    expect(dialogs.artifacts!.most).toBe(8);
    expect(dialogs.artifacts!.spaceId).toBe("space-1");
    dialogs.artifacts!.onPick([
      { id: "a1", name: "Plan", mime: "text/plain", size: 4, current_version: 2, extra: true },
    ]);
    expect(props.onClose).toHaveBeenCalled();
    expect(props.onChooseArtifacts).toHaveBeenCalledWith([
      { id: "a1", name: "Plan", mime: "text/plain", size: 4, current_version: 2 },
    ]);
    dialogs.artifacts!.onCancel();
    expect(props.onClose).toHaveBeenCalledTimes(2);
  });

  it("falls back to this computer's files when artifacts can't be added", async () => {
    open({ source: "space", canAttachArtifacts: false });
    expect(dialogs.artifacts).toBeNull();
    await waitFor(() => expect(dialogs.pickPaths).toHaveBeenCalled());
  });
});
