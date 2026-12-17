import { useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ThreadsSection } from "./sections/ThreadsSection";
import type { SettingsContentProps } from "./settings_types";

function Fixture({ save }: { save: SettingsContentProps["onSettingChange"] }) {
  const [threads, setThreads] = useState<Record<string, unknown>>({});
  return (
    <ThreadsSection
      document={{ threads }}
      working={false}
      onSettingChange={(section, key, value) => {
        save(section, key, value);
        setThreads((previous) => ({ ...previous, [key]: value }));
      }}
    />
  );
}
afterEach(cleanup);
it("keeps auto-settle and automatic usage snooze opt-in and commits only valid idle days", () => {
  const save = vi.fn();
  render(<Fixture save={save} />);
  const days = screen.getByLabelText("Days of inactivity before auto-settle") as HTMLInputElement;
  expect(days.disabled).toBe(true);
  expect(
    screen.getByRole("switch", { name: "Snooze until limits reset" }).getAttribute("aria-checked"),
  ).toBe("false");
  fireEvent.click(screen.getByRole("switch", { name: "Auto-settle inactive threads" }));
  expect(save).toHaveBeenCalledWith("threads", "auto_settle", true);
  expect(days.disabled).toBe(false);
  fireEvent.change(days, { target: { value: "91" } });
  fireEvent.blur(days);
  expect(days.value).toBe("7");
  fireEvent.change(days, { target: { value: "16" } });
  fireEvent.keyDown(days, { key: "Escape" });
  expect(days.value).toBe("7");
  fireEvent.change(days, { target: { value: "90" } });
  fireEvent.keyDown(days, { key: "Enter" });
  expect(save.mock.calls).toEqual([
    ["threads", "auto_settle", true],
    ["threads", "days", 90],
  ]);
});
it("edits fixed times and durations, caps at eight rows and removes them", () => {
  const save = vi.fn();
  render(<Fixture save={save} />);
  const duration = screen.getByLabelText("Snooze duration 1");
  fireEvent.change(duration, { target: { value: "4" } });
  fireEvent.blur(duration);
  fireEvent.change(screen.getByLabelText("Wake time 3"), { target: { value: "16:30" } });
  const latest = () => JSON.parse(save.mock.calls.at(-1)![2]);
  expect(latest()[0]).toEqual({ kind: "after", minutes: 240 });
  expect(latest()[2]).toEqual({ kind: "at", day: "today", time: "16:30" });
  const add = screen.getByRole("button", { name: "Add snooze option" }) as HTMLButtonElement;
  for (let count = 0; count < 3; count++) fireEvent.click(add);
  expect(latest()).toHaveLength(8);
  expect(add.disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Remove snooze option 1" }));
  expect(latest()).toHaveLength(7);
  expect(latest()[0]).toEqual({ kind: "after", minutes: 180 });
  expect(add.disabled).toBe(false);
});
it("keeps the existing flat list by default and opts into Working or groups independently", () => {
  const save = vi.fn();
  render(<Fixture save={save} />);
  const working = screen.getByRole("switch", { name: "Working section" });
  const groups = screen.getByRole("switch", { name: "Thread groups" });
  expect(working.getAttribute("aria-checked")).toBe("false");
  expect(groups.getAttribute("aria-checked")).toBe("false");
  fireEvent.click(working);
  fireEvent.click(groups);
  fireEvent.click(working);
  expect(save.mock.calls).toEqual([
    ["threads", "working_shelf", true],
    ["threads", "group_sections", true],
    ["threads", "working_shelf", false],
  ]);
  expect(groups.getAttribute("aria-checked")).toBe("true");
});
