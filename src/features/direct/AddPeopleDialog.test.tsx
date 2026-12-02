import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const navigate = vi.hoisted(() => vi.fn());
vi.mock("react-router-dom", async (original) => ({
  ...(await original<object>()),
  useNavigate: () => navigate,
}));
vi.mock("./api", () => ({
  directAPI: { addDmMembers: vi.fn(), createGroupDm: vi.fn() },
}));
const data = vi.hoisted(() => ({
  friends: { data: undefined as unknown, loading: false },
  useFriends: vi.fn(),
  reloadDms: vi.fn(() => Promise.resolve()),
  reloadFriends: vi.fn(() => Promise.resolve()),
  dmPath: (id: string) => `/dms/${id}`,
}));
vi.mock("./direct_data", () => ({ ...data, useFriends: () => data.friends }));

import { TooltipProvider } from "@misty/ui";
import { directAPI, type DirectConversation, type Person } from "./api";
import { AddPeopleDialog } from "./AddPeopleDialog";
import { useStatusStore } from "./status_store";

const api = vi.mocked(directAPI);

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 0,
  since: "2026-11-01T00:00:00Z",
});

const ana = person("ana", "Ana");
const ben = person("ben", "Ben");
const cy = person("cy", "Cy");

const friendsList = (friends: Person[]) => ({
  data: { friends, incoming: [], outgoing: [], blocked: [] },
  loading: false,
});

function show(props: Partial<Parameters<typeof AddPeopleDialog>[0]> = {}) {
  const onOpenChange = vi.fn();
  render(
    <TooltipProvider>
      <AddPeopleDialog open onOpenChange={onOpenChange} {...props} />
    </TooltipProvider>,
  );
  return onOpenChange;
}

beforeEach(() => {
  navigate.mockReset();
  api.addDmMembers.mockReset();
  api.createGroupDm.mockReset();
  data.reloadFriends.mockClear();
  data.friends = friendsList([ana, ben, cy]);
  useStatusStore.setState({
    byUser: { cy: { user_id: "cy", status: "online", custom_text: "Painting" } },
  });
});

afterEach(() => {
  cleanup();
  useStatusStore.setState({ byUser: {} });
});

describe("starting a group", () => {
  it("lists online friends first and starts a group with those picked", async () => {
    api.createGroupDm.mockResolvedValue({ id: "group_9" } as DirectConversation);
    const onOpenChange = show({ startWith: "ana" });
    const names = screen.getAllByRole("checkbox").map((box) => box.getAttribute("aria-label"));
    expect(names).toEqual(["Add Cy", "Add Ana", "Add Ben"]);
    expect(screen.getByText("Painting")).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Add Ana" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Add Ben" }));
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/dms/group_9"));
    expect(api.createGroupDm).toHaveBeenCalledWith(["ana", "ben"]);
    expect(data.reloadDms).toHaveBeenCalled();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("can't start with no one picked, and narrows by search", () => {
    show();
    expect(screen.getByRole("button", { name: "Start" }).hasAttribute("disabled")).toBe(true);
    fireEvent.change(screen.getByRole("searchbox", { name: "Search friends" }), {
      target: { value: "be" },
    });
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
    fireEvent.change(screen.getByRole("searchbox", { name: "Search friends" }), {
      target: { value: "zed" },
    });
    expect(screen.getByText("No friends match")).toBeTruthy();
  });

  it("shows why the group couldn't start", async () => {
    api.createGroupDm.mockRejectedValue(new Error("Too many groups"));
    show({ startWith: "ben" });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByText("Too many groups")).toBeTruthy();
    expect(navigate).not.toHaveBeenCalled();
  });

  it("says so when there are no friends yet, or when they couldn't load", () => {
    data.friends = friendsList([]);
    show();
    expect(screen.getByText("No friends yet")).toBeTruthy();
    cleanup();
    data.friends = { data: undefined, loading: false };
    show();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(data.reloadFriends).toHaveBeenCalled();
  });
});

describe("adding people to a group", () => {
  const group = {
    id: "group_1",
    kind: "group",
    members: [person("me", "Me"), ana],
  } as DirectConversation;

  it("leaves out who is already in it and stays on the same group", async () => {
    api.addDmMembers.mockResolvedValue(group);
    const onOpenChange = show({ dm: group });
    expect(screen.queryByRole("checkbox", { name: "Add Ana" })).toBeNull();
    fireEvent.click(screen.getByRole("checkbox", { name: "Add Ben" }));
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(api.addDmMembers).toHaveBeenCalledWith("group_1", ["ben"]);
    expect(navigate).not.toHaveBeenCalled();
  });

  it("stops picking once the group is full", () => {
    const many = Array.from({ length: 9 }, (_, index) => person(`m${index}`, `M${index}`));
    show({ dm: { ...group, members: many } as DirectConversation });
    fireEvent.click(screen.getByRole("checkbox", { name: "Add Ben" }));
    expect(screen.getByRole("checkbox", { name: "Add Cy" }).hasAttribute("disabled")).toBe(true);
  });

  it("says there's no one left to add", () => {
    show({ dm: { ...group, members: [ana, ben, cy] } as DirectConversation });
    expect(screen.getByText("No one to add")).toBeTruthy();
  });
});
