import { act, renderHook } from "@testing-library/react";
import type { KeyboardEvent } from "react";
import { expect, it, vi } from "vitest";
import { useMenuChoice } from "./composerMenu";

it("moves over what is off, takes what is picked and closes", () => {
  const onChoose = vi.fn();
  const onClose = vi.fn();
  const items = [
    { id: "a", disabled: true },
    { id: "b" },
    { id: "c", disabled: true },
    { id: "d" },
  ];
  const { result } = renderHook(() =>
    useMenuChoice({ items, restartOn: "query", onChoose, onClose }),
  );
  const press = (key: string) => {
    const preventDefault = vi.fn();
    act(() =>
      result.current.onKeyDown({
        key,
        preventDefault,
      } as unknown as KeyboardEvent<HTMLTextAreaElement>),
    );
    return preventDefault.mock.calls.length;
  };
  expect(result.current.index).toBe(1);
  press("ArrowDown");
  expect(result.current.index).toBe(3);
  press("ArrowDown");
  expect(result.current.index).toBe(1);
  press("ArrowUp");
  press("Enter");
  expect(onChoose).toHaveBeenCalledWith(items[3]);
  expect(press("x")).toBe(0);
  press("Escape");
  expect(onClose).toHaveBeenCalledOnce();
});
