import type * as ReactRouterDom from "react-router-dom";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/shell";
import { CreateSpaceDialog } from "./CreateSpaceDialog";
import { useCreateSpaceDialog } from "./use_create_space_dialog";

const mocks = vi.hoisted(() => ({
  people: vi.fn(),
  invite: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: { people: mocks.people, invite: mocks.invite },
}));
vi.mock("@/shared/platform/system_errors", () => ({ reportSystemError: vi.fn() }));
vi.mock("react-router-dom", async (load) => ({
  ...(await load<typeof ReactRouterDom>()),
  useNavigate: () => mocks.navigate,
}));

const createSpace = vi.fn(async () => ({ space: { id: "space-new" } }));

function Harness() {
  const dialog = useCreateSpaceDialog({
    createSpace: createSpace as never,
    clearError: () => undefined,
  });
  return (
    <>
      <button type="button" onClick={dialog.start}>
        Open
      </button>
      <CreateSpaceDialog dialog={dialog} />
    </>
  );
}

function open() {
  render(
    <MemoryRouter>
      <Harness />
    </MemoryRouter>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Open" }));
}

describe("Create a Space", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.people.mockResolvedValue({
      people: [{ user_id: "sam", name: "Sam Lee", email: "Sam@studio.dev" }],
    });
    mocks.invite.mockResolvedValue({});
  });
  afterEach(cleanup);

  it("creates an empty Space even when people can't load", async () => {
    mocks.people.mockRejectedValue(new Error("offline"));
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Ops" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(createSpace).toHaveBeenCalledWith({ name: "Ops" }));
    expect(mocks.navigate).toHaveBeenCalledWith("/spaces/space-new/chat");
  });

  it("invites picked people once the Space exists", async () => {
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Studio" } });
    fireEvent.click(await screen.findByRole("button", { name: /Sam/ }));
    const email = screen.getByLabelText("Invite people (optional)");
    fireEvent.change(email, { target: { value: "dana@studio.dev" } });
    fireEvent.keyDown(email, { key: "Enter" });
    expect(screen.getByRole("button", { name: "Remove dana@studio.dev" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(mocks.invite).toHaveBeenCalledTimes(2));
    expect(createSpace).toHaveBeenCalledWith({ name: "Studio" });
    expect(mocks.invite).toHaveBeenCalledWith("space-new", "sam@studio.dev");
    expect(mocks.invite).toHaveBeenCalledWith("space-new", "dana@studio.dev");
  });

  it("invites an email that was typed but never added, and refuses half of one", async () => {
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Studio" } });
    const email = screen.getByLabelText("Invite people (optional)");
    fireEvent.change(email, { target: { value: "dana@" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(screen.getByText("Enter a whole email address, or clear it.")).toBeTruthy();
    expect(createSpace).not.toHaveBeenCalled();
    fireEvent.change(email, { target: { value: "dana@studio.dev" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(mocks.invite).toHaveBeenCalledWith("space-new", "dana@studio.dev"));
  });

  it("shows why the Space wasn't created and keeps the dialog open", async () => {
    createSpace.mockRejectedValueOnce(new Error("Name taken"));
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Ops" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByText("Name taken")).toBeTruthy();
    expect(mocks.navigate).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByText("Create a Space")).toBeNull());
  });

  it("says how many invitations couldn't be made", async () => {
    const setMessage = vi.fn();
    useAppStore.setState({ setMessage } as never);
    mocks.invite.mockRejectedValue(new Error("no"));
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Studio" } });
    fireEvent.click(await screen.findByRole("button", { name: /Sam/ }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(setMessage).toHaveBeenCalledWith(
        "Space created. 1 invitation couldn't be made. Invite them from Members.",
      ),
    );
  });

  it("tells the person how to share links once invitations go out", async () => {
    const setMessage = vi.fn();
    useAppStore.setState({ setMessage } as never);
    open();
    fireEvent.change(screen.getByPlaceholderText("Design team"), { target: { value: "Studio" } });
    fireEvent.click(await screen.findByRole("button", { name: /Sam/ }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(setMessage).toHaveBeenCalledWith(
        "Space created. If they don't get an email, choose New link in Members to share each invitation.",
      ),
    );
  });
});
