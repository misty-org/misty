import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({ label, children }: { label: string; children: React.ReactNode }) => (
    <label>
      {label}
      {children}
    </label>
  ),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: (props: {
    value: string;
    options: { value: string; label: string }[];
    disabled?: boolean;
    onValueChange(value: string): void;
  }) => (
    <select
      value={props.value}
      disabled={props.disabled}
      onChange={(event) => props.onValueChange(event.target.value)}
    >
      {props.options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
}));
const privacy = vi.hoisted(() => ({
  resource: { data: undefined as unknown, set: vi.fn() },
}));
vi.mock("@/features/spaces", () => ({ useSpaceResource: () => privacy.resource }));
vi.mock("@/features/direct/api", () => ({ directAPI: { privacy: vi.fn(), setPrivacy: vi.fn() } }));

import { NoticeViewport, TooltipProvider } from "@misty/ui";
import { directAPI } from "@/features/direct/api";
import { RequestsSection } from "./RequestsSection";

const api = vi.mocked(directAPI);

function show() {
  render(
    <TooltipProvider>
      <RequestsSection />
      <NoticeViewport />
    </TooltipProvider>,
  );
  return screen.getByLabelText("Who can send me friend requests") as HTMLSelectElement;
}

beforeEach(() => {
  api.setPrivacy.mockReset();
  privacy.resource = { data: { friend_requests: "everyone" }, set: vi.fn() };
});

afterEach(cleanup);

it("waits for the saved choice before it can be changed", () => {
  privacy.resource = { data: undefined, set: vi.fn() };
  expect(show().disabled).toBe(true);
});

it("saves who may send requests and shows what the server kept", async () => {
  api.setPrivacy.mockResolvedValue({ friend_requests: "shared_spaces" });
  const select = show();
  expect(select.value).toBe("everyone");
  fireEvent.change(select, { target: { value: "shared_spaces" } });
  await waitFor(() =>
    expect(privacy.resource.set).toHaveBeenCalledWith({ friend_requests: "shared_spaces" }),
  );
  expect(api.setPrivacy).toHaveBeenCalledWith({ friend_requests: "shared_spaces" });
});

it("says when the choice couldn't be saved", async () => {
  api.setPrivacy.mockRejectedValue(new Error("offline"));
  fireEvent.change(show(), { target: { value: "shared_spaces" } });
  expect(await screen.findByText("That couldn't be changed. Try again.")).toBeTruthy();
});
