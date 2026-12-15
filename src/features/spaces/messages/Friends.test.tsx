import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, expect, it, vi } from "vitest";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { People } from "./Friends";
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
  fireEvent.click(screen.getByText("Online"));
  expect(screen.queryByLabelText("Message Cam")).toBeNull();
  expect(screen.getByLabelText("Message Bo")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search friends"), { target: { value: " @aNA " } });
  expect(screen.queryByLabelText("Message Bo")).toBeNull();
  fireEvent.click(screen.getByLabelText("Message Ana"));
  expect(create).toHaveBeenCalledWith(["Ana"], "", false);
  fireEvent.click(screen.getByText("All"));
  expect(screen.getByLabelText("Message Cam")).toBeTruthy();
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

it("keeps Active Now and Start message available before the first friend", () => {
  show([], []);
  expect(screen.getByLabelText("Active Now")).toBeTruthy();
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
