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
    removePicture?: () => Promise<void>;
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
import { X } from "lucide-react";
import type { ReactNode } from "react";
import { IconButton } from "@misty/ui";
import { useSettingsDraftsHost } from "@/features/spaces/components/SettingsDrafts";
import { SpaceDangerSection, SpaceGeneralSection } from "./OverviewPage";

const team: Space = {
  id: "s1",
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
const other: Space = {
  ...team,
  id: "home",
  name: "Home",
  is_personal: true,
  is_shared: false,
  avatar_version: 0,
};

const renameSpace = vi.fn();
const deleteSpace = vi.fn();
const load = vi.fn(async () => undefined);
const clearError = vi.fn();
const onClose = vi.fn();

function Preferences({ children }: { children: ReactNode }) {
  const drafts = useSettingsDraftsHost(onClose);
  return drafts.provide(
    <div>
      <IconButton label="Close" onClick={drafts.close}>
        <X />
      </IconButton>
      {children}
      {drafts.bar}
    </div>,
  );
}

function Where() {
  return <span data-testid="where">{useLocation().pathname}</span>;
}

function show(space: Space = team) {
  return render(
    <MemoryRouter initialEntries={["/spaces/s1/home"]}>
      <TooltipProvider>
        <Routes>
          <Route
            path="*"
            element={
              <Preferences>
                <SpaceGeneralSection space={space} />
                <SpaceDangerSection space={space} />
              </Preferences>
            }
          />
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
  onClose.mockClear();
  editor.open.mockClear();
  editor.options = null;
  useSpacesStore.setState({
    spaces: [other, team],
    error: "",
    renameSpace,
    deleteSpace,
    load,
    clearError,
  } as never);
});

afterEach(cleanup);

describe("a Space's overview", () => {
  it("shows Save changes only once the name is edited, and renames on save", async () => {
    renameSpace.mockResolvedValue(team);
    show();
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();
    const field = screen.getByRole("textbox", { name: "Space name" });
    fireEvent.change(field, { target: { value: "  Crew  " } });
    fireEvent.blur(field);
    expect(renameSpace).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(renameSpace).toHaveBeenCalledWith("s1", "Crew"));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull());
  });

  it("puts the name back on Discard, and saves nothing when emptied", async () => {
    show();
    const field = screen.getByRole("textbox", { name: "Space name" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "Other" } });
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(field.value).toBe("Team");
    fireEvent.change(field, { target: { value: "  " } });
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(field.value).toBe("Team"));
    expect(renameSpace).not.toHaveBeenCalled();
  });

  it("keeps the edit and says so when the rename fails", async () => {
    renameSpace.mockRejectedValue(new Error("no"));
    show();
    const field = screen.getByRole("textbox", { name: "Space name" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "Crew" } });
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "Your changes weren't saved. Try again.",
        tone: "error",
      }),
    );
    expect(field.value).toBe("Crew");
  });

  it("closes from its close button, but not over unsaved changes", () => {
    show();
    const field = screen.getByRole("textbox", { name: "Space name" });
    fireEvent.change(field, { target: { value: "Crew" } });
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByText("Save or discard your changes before leaving.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("opens the picture editor, which removes the picture", async () => {
    api.removeSpacePicture.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Edit Space picture" }));
    expect(editor.open).toHaveBeenCalled();
    await editor.options!.removePicture!();
    expect(api.removeSpacePicture).toHaveBeenCalledWith("s1");
    expect(load).toHaveBeenCalledWith({ force: true });
  });

  it("hands the editor the reason the picture wasn't removed", async () => {
    api.removeSpacePicture.mockRejectedValue(new Error("Too busy"));
    show();
    await expect(editor.options!.removePicture!()).rejects.toThrow("Too busy");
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
    deleteSpace.mockImplementation(async (_spaceId: string, _name: string, deleted?: () => void) =>
      deleted?.(),
    );
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog", { name: "Delete Team?" });
    const remove = within(dialog).getByRole("button", { name: "Delete" }) as HTMLButtonElement;
    expect(remove.disabled).toBe(true);
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Team" } });
    expect(remove.disabled).toBe(false);
    fireEvent.click(remove);
    await waitFor(() =>
      expect(deleteSpace).toHaveBeenCalledWith("s1", "Team", expect.any(Function)),
    );
    await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/spaces/home/tasks"));
  });

  it("stays put and shows the error when deleting fails", async () => {
    deleteSpace.mockImplementation(async () => {
      useSpacesStore.setState({ error: "Only the owner can delete it" } as never);
      throw new Error("no");
    });
    show();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog", { name: "Delete Team?" });
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Team" } });
    fireEvent.submit(within(dialog).getByRole("textbox").closest("form")!);
    expect(await within(dialog).findByText("Only the owner can delete it")).toBeTruthy();
    expect(screen.getByTestId("where").textContent).toBe("/spaces/s1/home");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Delete Team?" })).toBeNull());
  });

  it("never offers to edit or delete a Space the person can't", () => {
    show({ ...team, role: "member", permissions: ["messages.read"] });
    expect(screen.queryByRole("textbox", { name: "Space name" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete" })).toBeNull();
  });
});
