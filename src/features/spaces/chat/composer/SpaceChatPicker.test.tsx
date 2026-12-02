import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const dialogs = vi.hoisted(() => ({
  files: null as null | { onPick(items: unknown[]): void; onCancel(): void; choice: unknown },
  artifacts: null as null | {
    onPick(items: unknown[]): void;
    onCancel(): void;
    most: number;
    spaceId: string;
  },
}));

vi.mock("@/features/spaces/file-manager", () => ({
  FilePickDialog: (props: NonNullable<typeof dialogs.files>) => {
    dialogs.files = props;
    return <div>Files</div>;
  },
}));

vi.mock("@/features/spaces/artifacts/ArtifactPickerDialog", () => ({
  ArtifactPickerDialog: (props: NonNullable<typeof dialogs.artifacts>) => {
    dialogs.artifacts = props;
    return <div>Artifacts</div>;
  },
}));

import { SpaceChatPicker } from "./SpaceChatPicker";

const disk = (name: string, path: string) => ({
  name,
  source: { kind: "disk", entry: { path } },
});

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
  dialogs.files = null;
  dialogs.artifacts = null;
});

afterEach(cleanup);

describe("picking what goes with a chat message", () => {
  it("uploads the files picked on this computer and closes", () => {
    const props = open();
    dialogs.files!.onPick([
      disk("a.png", "/home/a.png"),
      {
        name: "b.txt",
        source: { kind: "project", path: "/repo/b.txt" },
      },
    ]);
    expect(props.onClose).toHaveBeenCalled();
    expect(props.onChooseFiles).toHaveBeenCalledWith(["/home/a.png", "/repo/b.txt"]);
  });

  it("refuses more files than the message has room for", () => {
    const props = open({ pendingAttachmentCount: 4 });
    expect(() => dialogs.files!.onPick([disk("a", "/a"), disk("b", "/b")])).toThrow(
      "Add up to 1 more file here.",
    );
    open({ pendingAttachmentCount: 3 });
    expect(() =>
      dialogs.files!.onPick([disk("a", "/a"), disk("b", "/b"), disk("c", "/c")]),
    ).toThrow("Add up to 2 more files here.");
    open({ pendingAttachmentCount: 5 });
    expect(() => dialogs.files!.onPick([disk("a", "/a")])).toThrow("This message is full.");
    expect(props.onChooseFiles).not.toHaveBeenCalled();
  });

  it("says which picked file isn't on this computer", () => {
    const props = open();
    expect(() =>
      dialogs.files!.onPick([{ name: "remote.pdf", source: { kind: "cloud" } }]),
    ).toThrow("remote.pdf isn't on this computer.");
    expect(props.onClose).not.toHaveBeenCalled();
  });

  it("only closes when the person may not upload or picked nothing", () => {
    const props = open({ canUploadAttachments: false });
    dialogs.files!.onPick([disk("a", "/a")]);
    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(props.onChooseFiles).not.toHaveBeenCalled();
    dialogs.files!.onPick([]);
    expect(props.onChooseFiles).not.toHaveBeenCalled();
    dialogs.files!.onCancel();
    expect(props.onClose).toHaveBeenCalledTimes(3);
  });

  it("adds the Space's artifacts with only what the message keeps of them", () => {
    const props = open({ source: "space", pendingAttachmentCount: 2 });
    expect(dialogs.files).toBeNull();
    expect(dialogs.artifacts!.most).toBe(3);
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

  it("falls back to this computer's files when artifacts can't be added", () => {
    open({ source: "space", canAttachArtifacts: false });
    expect(dialogs.artifacts).toBeNull();
    expect(dialogs.files).not.toBeNull();
  });
});
