import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@features/settings", () => ({
  DesktopSettingsRow: ({ label, children }: { label: string; children: React.ReactNode }) => (
    <label>
      {label}
      {children}
    </label>
  ),
}));
vi.mock("@features/settings/SettingsControls", () => ({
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
vi.mock("@features/settings/SettingsTextControls", () => ({
  TextControl: (props: { value: string; onCommit(value: string): void }) => (
    <input
      defaultValue={props.value}
      onBlur={(event) => event.target.value !== props.value && props.onCommit(event.target.value)}
    />
  ),
}));
vi.mock("@features/spaces/presence/api", () => ({ presenceAPI: { setMyStatus: vi.fn() } }));

import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";
import { presenceAPI, type ChosenStatus } from "@features/spaces/presence/api";
import { useStatusStore } from "@features/spaces/presence/statusStore";
import { StatusSection } from "./StatusSection";

const api = vi.mocked(presenceAPI);

function show() {
  render(
    <TooltipProvider>
      <StatusSection />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-11-30T12:00:00Z"));
  api.setMyStatus.mockReset();
  api.setMyStatus.mockImplementation(async (status: ChosenStatus) => status);
  useStatusStore.setState({ mine: { chosen: "online" } });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("changes what I show as", async () => {
  show();
  fireEvent.change(screen.getByLabelText("Show as"), { target: { value: "dnd" } });
  await waitFor(() => expect(useStatusStore.getState().mine.chosen).toBe("dnd"));
  expect(api.setMyStatus).toHaveBeenCalledWith({ chosen: "dnd" }, ["chosen"]);
});

it("sets a custom status that never clears, and Clear after waits for one", () => {
  show();
  expect((screen.getByLabelText("Clear after") as HTMLSelectElement).disabled).toBe(true);
  const field = screen.getByLabelText("Custom status");
  fireEvent.change(field, { target: { value: "  Lunch  " } });
  fireEvent.blur(field);
  expect(useStatusStore.getState().mine.custom_text).toBe("Lunch");
  expect(useStatusStore.getState().mine.custom_expires_at ?? null).toBeNull();
});

it("clears a custom status after the time picked", async () => {
  useStatusStore.setState({ mine: { chosen: "online", custom_text: "Lunch" } });
  show();
  fireEvent.change(screen.getByLabelText("Clear after"), { target: { value: "1h" } });
  await waitFor(() =>
    expect(useStatusStore.getState().mine.custom_expires_at).toBe("2026-11-30T13:00:00.000Z"),
  );
  fireEvent.change(screen.getByLabelText("Clear after"), { target: { value: "4h" } });
  await waitFor(() =>
    expect(useStatusStore.getState().mine.custom_expires_at).toBe("2026-11-30T16:00:00.000Z"),
  );
  fireEvent.change(screen.getByLabelText("Clear after"), { target: { value: "today" } });
  await waitFor(() => {
    const at = new Date(useStatusStore.getState().mine.custom_expires_at!);
    expect([at.getHours(), at.getMinutes()]).toEqual([23, 59]);
  });
});

it("says when the status couldn't change", async () => {
  api.setMyStatus.mockRejectedValue(new Error("offline"));
  show();
  fireEvent.change(screen.getByLabelText("Show as"), { target: { value: "invisible" } });
  expect(await screen.findByText("Your status couldn't be changed. Try again.")).toBeTruthy();
  expect(useStatusStore.getState().mine.chosen).toBe("online");
});
