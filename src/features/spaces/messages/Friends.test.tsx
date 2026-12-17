import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, expect, it, vi } from "vitest";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { People, StartGroup } from "./Friends";
import { socialAPI } from "./social_api";
import { refreshDirectory } from "./social_directory";

vi.mock("@/features/spaces/chat/components/ChatAvatar", () => ({ ChatAvatar: () => null }));
vi.mock("@/features/spaces/members/member_pictures", () => ({ useMemberPicture: () => null }));
vi.mock("./social_api", () => ({ socialAPI: { respond: vi.fn(), requestFriend: vi.fn() } }));
vi.mock("./social_directory", () => ({ refreshDirectory: vi.fn() }));

const friend = (username: string) => ({ username, user_id: username, avatar_version: 0 });
const create = vi.fn(async () => {});
function show(incoming: string[] = [], names = ["Ana", "Bo", "Cam"]) {
  render(
    <TooltipProvider>
      <People
        pending={false}
        create={create}
        friends={{
          friends: names.map(friend),
          incoming: incoming.map(friend),
          outgoing: [friend("Dee")],
        }}
      />
    </TooltipProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  useAccountPresence.setState({ byUser: {}, customByUser: {} });
});

it("keeps the Friends title visible without a leading icon", () => {
  show();
  const title = screen.getByText("Friends");
  expect(title.closest(".hidden")).toBeNull();
  expect(title.previousElementSibling).toBeNull();
});

it("filters online friends by username and opens the selected conversation", () => {
  useAccountPresence.setState({ byUser: { Ana: "idle", Bo: "dnd", Cam: "offline" } });
  show();
  fireEvent.click(screen.getByRole("radio", { name: "Online" }));
  expect(screen.queryByLabelText("Message Cam")).toBeNull();
  expect(screen.getByLabelText("Message Bo")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search friends"), { target: { value: " @aNA " } });
  expect(screen.queryByLabelText("Message Bo")).toBeNull();
  fireEvent.click(screen.getByLabelText("Message Ana"));
  expect(create).toHaveBeenCalledWith(["Ana"], "", false);
  fireEvent.click(screen.getByRole("radio", { name: "All" }));
  expect(screen.getByLabelText("Message Cam")).toBeTruthy();
});

it("keeps the compact filter synchronized with the active view and request count", async () => {
  show(["Eli"]);
  const compact = screen.getByRole("button", { name: "Friends view, Requests (1)" });
  fireEvent.keyDown(compact, { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "All" }));
  expect(screen.getByRole("button", { name: "Friends view, All" })).toBeTruthy();
  expect(screen.getByRole("radio", { name: "All", checked: true })).toBeTruthy();
  expect(create).not.toHaveBeenCalled();
});

it("opens incoming requests first and keeps sent requests separate", async () => {
  show(["Eli"]);
  fireEvent.click(screen.getByLabelText("Accept Eli"));
  expect(socialAPI.respond).toHaveBeenCalledWith("Eli", true);
  await waitFor(() => expect(refreshDirectory).toHaveBeenCalledOnce());
  fireEvent.click(screen.getByLabelText("Cancel request to Dee"));
  expect(socialAPI.respond).toHaveBeenCalledWith("Dee", false);
  await waitFor(() => expect(refreshDirectory).toHaveBeenCalledTimes(2));
});

it("keeps Active now and Start message available before the first friend", () => {
  show([], []);
  expect(screen.getByLabelText("Active now")).toBeTruthy();
  expect(screen.getByText("Add your first friend").parentElement?.querySelector("svg")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Start message" }));
  expect(screen.getByLabelText("Friend’s username")).toBeTruthy();
});

it("starts a conversation from the Friends toolbar", () => {
  show();
  fireEvent.click(screen.getByRole("button", { name: "Start message" }));
  const dialog = screen.getByRole("dialog");
  fireEvent.click(within(dialog).getByText("Ana"));
  fireEvent.click(within(dialog).getByText("Message"));
  expect(create).toHaveBeenCalledWith(["Ana"], "", false);
});

it("keeps recipients visible across searches and confirms group history before creating", () => {
  show();
  fireEvent.click(screen.getByRole("button", { name: "Start message" }));
  const picker = within(screen.getByRole("dialog"));
  const search = picker.getByLabelText("Search recipients");
  fireEvent.change(search, { target: { value: " @Ana " } });
  fireEvent.click(picker.getByRole("button", { name: "Ana", pressed: false }));
  fireEvent.change(search, { target: { value: "bo" } });
  expect(picker.getByRole("status").textContent).toContain("Ana");
  fireEvent.click(picker.getByRole("button", { name: "Bo" }));
  fireEvent.change(picker.getByLabelText("Group name"), { target: { value: "Launch" } });
  expect(picker.getByText(/see the full history/)).toBeTruthy();
  expect(create).not.toHaveBeenCalled();
  fireEvent.click(picker.getByRole("button", { name: "Create group" }));
  expect(create).toHaveBeenCalledWith(["Ana", "Bo"], "Launch", true);
});

it("excludes removed friends and drops group details for a direct conversation", () => {
  const picker = (names: string[]) => (
    <TooltipProvider>
      <StartGroup friends={names.map(friend)} busy={false} close={vi.fn()} create={create} />
    </TooltipProvider>
  );
  const { rerender } = render(picker(["Ana", "Bo"]));
  fireEvent.click(screen.getByText("Ana"));
  fireEvent.click(screen.getByText("Bo"));
  fireEvent.change(screen.getByLabelText("Group name"), { target: { value: "Launch" } });
  rerender(picker(["Bo"]));
  expect(screen.queryByLabelText("Group name")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Message" }));
  expect(create).toHaveBeenCalledWith(["Bo"], "", false);
});

it("lets a person deselect someone at the group limit", () => {
  const friends = Array.from({ length: 24 }, (_, i) => friend("User " + i));
  render(
    <TooltipProvider>
      <StartGroup friends={friends} busy={false} close={vi.fn()} create={create} />
    </TooltipProvider>,
  );
  for (const person of friends.slice(0, 23)) fireEvent.click(screen.getByText(person.username));
  const last = screen.getByRole("button", { name: "User 23" }) as HTMLButtonElement;
  expect(last.disabled).toBe(true);
  expect(screen.getByText(/Group limit reached/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "User 0", pressed: true }));
  expect(last.disabled).toBe(false);
});
