import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MemoryModal } from "./MemoryModal";
import { memoryAPI, type OwnerMemoryItem, type SpaceMemoryPublication } from "./memory_api";

const mine = { id: "m1", title: "Tone", body: "Short replies", revision: 3 } as OwnerMemoryItem;
const shared = {
  id: "s1",
  title: "Launch",
  body: "May 4",
  revision: 2,
} as SpaceMemoryPublication;

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });

describe("MemoryModal", () => {
  beforeEach(() => {
    cleanup();
    vi.restoreAllMocks();
    vi.spyOn(memoryAPI, "listPrivateMemory").mockResolvedValue([mine]);
    vi.spyOn(memoryAPI, "listSpacePublications").mockResolvedValue([shared]);
  });

  it("saves new memory as private unless the person picks the Space", async () => {
    const keep = vi
      .spyOn(memoryAPI, "createPrivateMemory")
      .mockResolvedValue({ ...mine, id: "m2" });
    const publish = vi
      .spyOn(memoryAPI, "publishSpaceMemory")
      .mockResolvedValue({ ...shared, id: "s2" });
    render(<MemoryModal spaceId="space-1" onClose={() => {}} />);
    await screen.findByText("Tone");

    const add = async () => {
      fireEvent.click(screen.getAllByRole("button", { name: "New memory" })[0]!);
      type("Memory title", "Color");
      type("Memory text", "Teal");
    };
    await add();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(keep).toHaveBeenCalledWith({ title: "Color", body: "Teal" }));
    expect(publish).not.toHaveBeenCalled();

    await add();
    fireEvent.click(screen.getByText("This Space", { selector: "button, button *" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(publish).toHaveBeenCalledWith("space-1", { title: "Color", body: "Teal" }),
    );
  });

  it("changes Space memory against the version that was read", async () => {
    const correct = vi
      .spyOn(memoryAPI, "correctSpaceMemory")
      .mockResolvedValue({ ...shared, id: "s2", body: "May 5" });
    render(<MemoryModal spaceId="space-1" onClose={() => {}} />);
    fireEvent.click(await screen.findByText("Launch"));
    type("Memory text", "May 5");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(correct).toHaveBeenCalledWith("space-1", "s1", {
        title: "Launch",
        body: "May 5",
        expected_revision: 2,
      }),
    );
  });

  it("shows only private memory where there is no Space", async () => {
    render(<MemoryModal onClose={() => {}} />);
    expect(await screen.findByText("Tone")).toBeTruthy();
    expect(memoryAPI.listSpacePublications).not.toHaveBeenCalled();
    fireEvent.click(screen.getAllByRole("button", { name: "New memory" })[0]!);
    expect(screen.queryByText("Who can see it")).toBeNull();
  });
});
