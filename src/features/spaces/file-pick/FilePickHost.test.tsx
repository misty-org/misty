import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useFilePickRequest } from "@/shared/lib/file_pick";
import { FilePickHost } from "./FilePickHost";

const mocks = vi.hoisted(() => ({
  stopListening: vi.fn(),
  dialog: vi.fn(),
  readItem: vi.fn(async (item: { name: string }) => new File(["x"], item.name)),
  localPath: vi.fn((item: { path?: string }) => item.path),
}));

vi.mock("@/shared/lib/file_pick", async (load) => ({
  ...(await load<object>()),
  listenForNativePicks: () => mocks.stopListening,
}));

vi.mock("@/features/spaces/file-manager/FilePickDialog", () => ({
  FilePickDialog: (props: {
    choice: unknown;
    onPick: (items: unknown[]) => Promise<void>;
    onPickFolder?: (path: string) => void;
    onCancel: () => void;
  }) => {
    mocks.dialog(props.choice);
    return (
      <div>
        <button
          onClick={() => void props.onPick([{ name: "a.png", path: "/a.png" }, { name: "b" }])}
        >
          Pick
        </button>
        {props.onPickFolder && (
          <button onClick={() => props.onPickFolder?.("/folder")}>Pick folder</button>
        )}
        <button onClick={props.onCancel}>Cancel</button>
      </div>
    );
  },
}));
vi.mock("@/features/spaces/file-manager/file_drag", () => ({ readItem: mocks.readItem }));
vi.mock("@/features/spaces/file-manager/model", () => ({ localPath: mocks.localPath }));

function ask(request: Record<string, unknown>) {
  const answer = vi.fn((_picked: unknown) => useFilePickRequest.setState({ request: null }));
  act(() => useFilePickRequest.setState({ request: { id: 1, answer, ...request } as never }));
  return answer;
}

describe("the file picker host", () => {
  beforeEach(() => {
    mocks.dialog.mockClear();
    mocks.stopListening.mockClear();
  });

  afterEach(() => {
    cleanup();
    useFilePickRequest.setState({ request: null });
  });

  it("listens for native picks while it is shown", () => {
    const { unmount, container } = render(<FilePickHost />);
    expect(container.textContent).toBe("");
    unmount();
    expect(mocks.stopListening).toHaveBeenCalled();
  });

  it("hands back the picked files", async () => {
    render(<FilePickHost />);
    const answer = ask({
      kind: "files",
      options: { title: "Add", accept: "Image/PNG, .jpg", multiple: true },
    });
    fireEvent.click(await screen.findByRole("button", { name: "Pick" }));
    await vi.waitFor(() => expect(answer).toHaveBeenCalled());
    expect(mocks.dialog).toHaveBeenCalledWith({
      title: "Add",
      accept: ["image/png", ".jpg"],
      multiple: true,
    });
    const files = answer.mock.calls[0][0] as File[];
    expect(files.map((file) => file.name)).toEqual(["a.png", "b"]);
  });

  it("hands back nothing when cancelled", async () => {
    render(<FilePickHost />);
    const answer = ask({ kind: "files", options: {} });
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(answer).toHaveBeenCalledWith([]);
  });

  it("hands back the local paths of what was picked on this computer", async () => {
    render(<FilePickHost />);
    const answer = ask({ kind: "paths", options: { folders: true, start: "/home" } });
    fireEvent.click(await screen.findByRole("button", { name: "Pick" }));
    await vi.waitFor(() => expect(answer).toHaveBeenCalledWith(["/a.png"]));
    expect(mocks.dialog).toHaveBeenCalledWith(
      expect.objectContaining({
        folders: true,
        local: true,
        start: { kind: "disk", path: "/home" },
      }),
    );
  });

  it("hands back a picked folder", async () => {
    render(<FilePickHost />);
    const answer = ask({ kind: "paths", options: {} });
    fireEvent.click(await screen.findByRole("button", { name: "Pick folder" }));
    expect(answer).toHaveBeenCalledWith(["/folder"]);
    expect(mocks.dialog).toHaveBeenCalledWith(expect.objectContaining({ start: undefined }));
  });
});
