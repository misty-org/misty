import { act, cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

const drops = vi.hoisted(() => ({
  zones: [] as {
    element: HTMLElement;
    enabled(): boolean;
    hover(over: boolean): void;
    drop(files: File[]): void;
    error(message: string): void;
  }[],
  pointer: undefined as
    | undefined
    | {
        target: { current: HTMLElement | null };
        options: {
          hit: (x: number, y: number, drag: { id: string }) => unknown;
          drop: (drag: { id: string }) => void;
        };
      },
}));

vi.mock("@/shared/platform/native_file_drop", () => ({
  registerFileDropZone: (zone: (typeof drops.zones)[number]) => {
    drops.zones.push(zone);
    return () => {
      drops.zones = drops.zones.filter((other) => other !== zone);
    };
  },
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  usePointerDropTarget: (
    target: { current: HTMLElement | null },
    options: NonNullable<typeof drops.pointer>["options"],
  ) => {
    drops.pointer = { target, options };
  },
}));

import { holdDraggedFiles } from "@/shared/platform/dragged_files";
import { FILE_DROP_AREA_ATTRIBUTE, useFileDropZone } from "./use_file_drop_zone";

function Zone({
  onFiles,
  onError,
  disabled,
  area,
}: {
  onFiles: (files: File[]) => void;
  onError?: (message: string) => void;
  disabled?: boolean;
  area?: boolean;
}) {
  const { ref, dragging, handlers } = useFileDropZone<HTMLDivElement>(onFiles, {
    onError,
    disabled,
    area,
  });
  return (
    <div ref={ref} data-testid="zone" {...handlers}>
      {dragging ? "Drop to attach" : "Drag files here"}
    </div>
  );
}

const files = [new File(["a"], "a.txt", { type: "text/plain" })];
const carrying = { types: ["Files"], files };
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("a place files are dropped onto", () => {
  beforeEach(() => {
    drops.zones = [];
    drops.pointer = undefined;
  });
  afterEach(cleanup);

  it("shows it is ready while files are dragged over it and takes them when dropped", () => {
    const onFiles = vi.fn();
    render(<Zone onFiles={onFiles} />);
    const zone = screen.getByTestId("zone");
    fireEvent.dragEnter(zone, { dataTransfer: carrying });
    expect(screen.getByText("Drop to attach")).toBeTruthy();
    fireEvent.dragOver(zone, { dataTransfer: carrying });
    fireEvent.dragLeave(zone, { dataTransfer: carrying, relatedTarget: document.body });
    expect(screen.getByText("Drag files here")).toBeTruthy();
    fireEvent.dragEnter(zone, { dataTransfer: carrying });
    fireEvent.drop(zone, { dataTransfer: carrying });
    expect(onFiles).toHaveBeenCalledWith(files);
    expect(screen.getByText("Drag files here")).toBeTruthy();
  });

  it("pays no mind to a drag of something other than files", () => {
    const onFiles = vi.fn();
    render(<Zone onFiles={onFiles} />);
    const zone = screen.getByTestId("zone");
    fireEvent.dragEnter(zone, { dataTransfer: { types: ["text/plain"], files: [] } });
    fireEvent.drop(zone, { dataTransfer: { types: ["text/plain"], files: [] } });
    expect(screen.getByText("Drag files here")).toBeTruthy();
    expect(onFiles).not.toHaveBeenCalled();
  });

  it("takes nothing while it is turned off", () => {
    const onFiles = vi.fn();
    render(<Zone onFiles={onFiles} disabled />);
    const zone = screen.getByTestId("zone");
    fireEvent.dragEnter(zone, { dataTransfer: carrying });
    expect(screen.getByText("Drag files here")).toBeTruthy();
    fireEvent.drop(zone, { dataTransfer: carrying });
    expect(onFiles).not.toHaveBeenCalled();
    expect(drops.zones[0]!.enabled()).toBe(false);
  });

  it("hands files dropped from the system to the person's handler and shows the hover", () => {
    const onFiles = vi.fn();
    const onError = vi.fn();
    render(<Zone onFiles={onFiles} onError={onError} />);
    const zone = drops.zones[0]!;
    expect(zone.element).toBe(screen.getByTestId("zone"));
    act(() => zone.hover(true));
    expect(screen.getByText("Drop to attach")).toBeTruthy();
    act(() => zone.hover(false));
    zone.drop(files);
    expect(onFiles).toHaveBeenCalledWith(files);
    zone.error("Misty couldn't read b.pdf.");
    expect(onError).toHaveBeenCalledWith("Misty couldn't read b.pdf.");
  });

  it("takes files dragged out of Misty's own Files, saying which couldn't be read", async () => {
    const onFiles = vi.fn();
    const onError = vi.fn();
    render(<Zone onFiles={onFiles} onError={onError} />);
    const { options, target } = drops.pointer!;
    expect(target.current).toBe(screen.getByTestId("zone"));
    expect(options.hit(0, 0, { id: "nothing" })).toBeNull();
    const token = holdDraggedFiles([
      { name: "a.txt", read: async () => files[0]! },
      {
        name: "gone.txt",
        read: async () => {
          throw new Error("gone");
        },
      },
    ]);
    expect(options.hit(0, 0, { id: token })).toMatchObject({ id: token, box: true });
    options.drop({ id: token });
    await flush();
    expect(onError).toHaveBeenCalledWith("Misty couldn't read gone.txt.");
    expect(onFiles).toHaveBeenCalledWith([files[0]]);
  });

  it("lets a whole area around it take the drop and marks the area while files hover", () => {
    const onFiles = vi.fn();
    render(
      <section data-testid="area" {...{ [FILE_DROP_AREA_ATTRIBUTE]: "" }}>
        <p data-testid="elsewhere">Chat</p>
        <Zone onFiles={onFiles} area />
      </section>,
    );
    const area = screen.getByTestId("area");
    expect(drops.zones.at(-1)!.element).toBe(area);
    const zone = screen.getByTestId("zone");
    fireEvent.dragEnter(zone, { dataTransfer: carrying });
    fireEvent.dragEnter(area, { dataTransfer: carrying });
    expect(area.hasAttribute("data-file-dragging")).toBe(true);
    expect(screen.getByText("Drop to attach")).toBeTruthy();
    fireEvent.dragOver(area, { dataTransfer: carrying });
    const inside = createEvent.dragLeave(area);
    Object.defineProperty(inside, "relatedTarget", { value: screen.getByTestId("elsewhere") });
    fireEvent(area, inside);
    expect(area.hasAttribute("data-file-dragging")).toBe(true);
    fireEvent.dragLeave(area, { relatedTarget: document.body });
    expect(area.hasAttribute("data-file-dragging")).toBe(false);
    fireEvent.drop(area, { dataTransfer: { types: ["text/plain"], files: [] } });
    expect(onFiles).not.toHaveBeenCalled();
    fireEvent.drop(area, { dataTransfer: carrying });
    expect(onFiles).toHaveBeenCalledWith(files);
  });
});
