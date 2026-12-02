import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  removeSpacePicture: vi.fn(),
  setSpacePicture: vi.fn(),
  setSpaceAvatarDecoration: vi.fn(),
  spacePicture: vi.fn(async () => null),
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));
const editor = vi.hoisted(() => ({
  options: null as null | {
    uploadPicture: (png: Blob, url: string) => Promise<void>;
    saveOutline: (outline: string | null) => Promise<void>;
    showOutline: (outline: string | null) => void;
  },
  open: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));
vi.mock("@/shared/hooks/UsePictureEditor", () => ({
  usePictureEditor: (options: typeof editor.options) => {
    editor.options = options;
    return { open: editor.open, dialog: null };
  },
}));

import { TooltipProvider } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { OverviewPage } from "./OverviewPage";

const team: Space = {
  id: "s1",
  is_default: false,
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 2,
  pending_count: 0,
  is_shared: true,
  avatar_version: 3,
  created_at: "",
  updated_at: "",
};
const personal: Space = {
  ...team,
  id: "home",
  name: "Personal",
  is_default: true,
  avatar_version: 0,
};

const renameSpace = vi.fn();
const deleteSpace = vi.fn();
const load = vi.fn(async () => undefined);
const clearError = vi.fn();

function Where() {
  return <span data-testid="where">{useLocation().pathname}</span>;
}

function show(space: Space = team) {
  const nav = { space, page: "overview" as const, onPage: vi.fn(), onClose: vi.fn() };
  return render(
    <MemoryRouter initialEntries={["/spaces/s1/home"]}>
      <TooltipProvider>
        <Routes>
          <Route path="*" element={<OverviewPage nav={nav} />} />
        </Routes>
        <Where />
      </TooltipProvider>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockClear());
  notices.notify.mockReset();
  renameSpace.mockReset();
  deleteSpace.mockReset();
  load.mockClear();
  clearError.mockClear();
  editor.open.mockClear();
  editor.options = null;
  useSpacesStore.setState({
    spaces: [personal, team],
    error: "",
    renameSpace,
    deleteSpace,
    load,
    clearError,
  } as never);
});

afterEach(cleanup);

describe("a Space's overview", () => {
  it("renames the Space when the name field is left", async () => {
    renameSpace.mockResolvedValue(team);
    show();
    const field = screen.getByRole("textbox", { name: "Space name" });
    fireEvent.change(field, { target: { value: "  Crew  " } });
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.blur(field);
    expect(renameSpace).toHaveBeenCalledWith("s1", "Crew");
  });

  it("puts the name back on Escape or when emptied", () => {
    show();
    const field = screen.getByRole("textbox", { name: "Space name" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "Other" } });
    fireEvent.keyDown(field, { key: "Escape" });
    expect(field.value).toBe("Team");
    fireEvent.change(field, { target: { value: "  " } });
    fireEvent.blur(field);
    expect(field.value).toBe("Team");
    expect(renameSpace).not.toHaveBeenCalled();
  });

  it("puts the name back and says so when the rename fails", async () => {
    renameSpace.mockRejectedValue(new Error("no"));
    show();
    const field = screen.getByRole("textbox", { name: "Space name" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "Crew" } });
    fireEvent.blur(field);
    await waitFor(() => expect(field.value).toBe("Team"));
    expect(notices.notify).toHaveBeenCalledWith({
      message: "The name wasn't saved. Try again.",
      tone: "error",
    });
  });

  it("opens the picture editor and removes the picture", async () => {
    api.removeSpacePicture.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    expect(editor.open).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(api.removeSpacePicture).toHaveBeenCalledWith("s1"));
    await waitFor(() => expect(load).toHaveBeenCalledWith({ force: true }));
  });

  it("says why the picture wasn't removed", async () => {
    api.removeSpacePicture.mockRejectedValue(new Error("Too busy"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({ message: "Too busy", tone: "error" }),
    );
  });

  it("saves a new picture and outline onto the Space", async () => {
    api.setSpacePicture.mockResolvedValue({ avatar_version: 9 });
    api.setSpaceAvatarDecoration.mockResolvedValue(undefined);
    show();
    await editor.options!.uploadPicture(new Blob(["x"]), "blob:pic");
    expect(api.setSpacePicture).toHaveBeenCalledWith("s1", expect.any(Blob));
    expect(useSpacesStore.getState().spaces.find((s) => s.id === "s1")?.avatar_version).toBe(9);
    editor.options!.showOutline("#ff0000");
    expect(useSpacesStore.getState().spaces.find((s) => s.id === "s1")?.avatar_decoration).toEqual({
      outline: "#ff0000",
    });
    editor.options!.showOutline(null);
    expect(useSpacesStore.getState().spaces.find((s) => s.id === "s1")?.avatar_decoration).toEqual(
      {},
    );
    await editor.options!.saveOutline("#00ff00");
    expect(api.setSpaceAvatarDecoration).toHaveBeenCalledWith("s1", { outline: "#00ff00" });
    await editor.options!.saveOutline(null);
    expect(api.setSpaceAvatarDecoration).toHaveBeenLastCalledWith("s1", {});
  });

  it("deletes the Space once its name is typed, then opens Personal", async () => {
    deleteSpace.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete Space" }));
    const dialog = await screen.findByRole("dialog", { name: "Delete Team?" });
    const remove = within(dialog).getByRole("button", { name: "Delete" }) as HTMLButtonElement;
    expect(remove.disabled).toBe(true);
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Team" } });
    expect(remove.disabled).toBe(false);
    fireEvent.click(remove);
    await waitFor(() => expect(deleteSpace).toHaveBeenCalledWith("s1", "Team"));
    await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/spaces/home/home"));
  });

  it("stays put and shows the error when deleting fails", async () => {
    deleteSpace.mockImplementation(async () => {
      useSpacesStore.setState({ error: "Only the owner can delete it" } as never);
      throw new Error("no");
    });
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete Space" }));
    const dialog = await screen.findByRole("dialog", { name: "Delete Team?" });
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Team" } });
    fireEvent.submit(within(dialog).getByRole("textbox").closest("form")!);
    expect(await within(dialog).findByText("Only the owner can delete it")).toBeTruthy();
    expect(screen.getByTestId("where").textContent).toBe("/spaces/s1/home");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Delete Team?" })).toBeNull());
  });

  it("never offers to delete Personal or edit a Space the person can't", () => {
    show(personal);
    expect(screen.queryByRole("button", { name: "Delete Space" })).toBeNull();
    cleanup();
    show({ ...team, role: "member", permissions: ["messages.read"] });
    expect(screen.queryByRole("textbox", { name: "Space name" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete Space" })).toBeNull();
  });
});
