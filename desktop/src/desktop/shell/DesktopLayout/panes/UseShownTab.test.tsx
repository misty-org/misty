import { act, cleanup, render } from "@testing-library/react";
import { useLayoutEffect, useRef } from "react";
import { afterEach, expect, it } from "vitest";
import { workspaceSurfaceFromRoute, type WorkspaceView } from "@/features/app-windows";
import { useShownTab } from "./use_shown_tab";

const view = (id: string, route = "/calendar") =>
  ({ ...workspaceSurfaceFromRoute(route)!, id }) as unknown as WorkspaceView;

/** Each page that was on screen, in order. */
let drawn: (string | undefined)[] = [];

function Pane({ open, views }: { open?: WorkspaceView; views: WorkspaceView[] }) {
  const pane = useRef<HTMLDivElement | null>(null);
  const shown = useShownTab(open, views, pane)?.id;
  useLayoutEffect(() => {
    drawn.push(shown);
  });
  return (
    <div ref={pane}>
      <textarea key={shown} aria-label={shown} />
    </div>
  );
}

afterEach(() => {
  cleanup();
  drawn = [];
});

const one = view("one");
const two = view("two");

it("keeps the page before up while the tabs already show the new one", async () => {
  const { rerender, getByLabelText } = render(<Pane open={one} views={[one]} />);
  act(() => getByLabelText("one").focus());
  drawn = [];
  await act(async () => rerender(<Pane open={two} views={[one, two]} />));
  expect(drawn[0]).toBe("one");
  expect(drawn.at(-1)).toBe("two");
  expect(document.activeElement).toBe(document.body);
});

it.each([
  ["its tab closed", view("two"), [two]],
  ["another page opened", view("two", "/build"), [one, view("two", "/build")]],
  ["nothing is open yet", { ...two, placeholder: true }, [one, two]],
])("shows the open tab at once when %s", async (_why, open, views) => {
  const { rerender } = render(<Pane open={one} views={[one]} />);
  drawn = [];
  await act(async () => rerender(<Pane open={open} views={views} />));
  expect(new Set(drawn)).toEqual(new Set(["two"]));
});
