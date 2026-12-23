import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";
import type { SettingsContentProps } from "@/features/settings";

const mocks = vi.hoisted(() => ({ setVersionsLimit: vi.fn(async () => undefined) }));

vi.mock("@/features/files", () => ({ disk: { setVersionsLimit: mocks.setVersionsLimit } }));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: ({
    value,
    options,
    onValueChange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    onValueChange(value: string): void;
  }) => (
    <select
      aria-label="Choice"
      value={value}
      onChange={(event) => onValueChange(event.target.value)}
    >
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
}));

import { VersionsSection } from "./VersionsSection";

const GB = 1024 * 1024 * 1024;
const props = { working: false } as SettingsContentProps;

afterEach(cleanup);

describe("VersionsSection", () => {
  it("sets how much room earlier versions may take", async () => {
    render(
      <>
        <VersionsSection {...props} />
        <NoticeViewport />
      </>,
    );
    const choice = screen.getByRole("combobox", { name: "Choice" });
    fireEvent.change(choice, { target: { value: "25" } });
    await waitFor(() => expect((choice as HTMLSelectElement).value).toBe("25"));
    fireEvent.change(choice, { target: { value: "none" } });
    await waitFor(() => expect((choice as HTMLSelectElement).value).toBe("none"));
    expect(mocks.setVersionsLimit.mock.calls).toEqual([[25 * GB], [null]]);
    mocks.setVersionsLimit.mockRejectedValueOnce(new Error("no"));
    fireEvent.change(choice, { target: { value: "1" } });
    expect(await screen.findByText("The size couldn't be changed. Try again.")).toBeTruthy();
  });
});
