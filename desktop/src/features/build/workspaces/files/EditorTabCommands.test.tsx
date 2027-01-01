import { cleanup, render, fireEvent } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { EditorTabCommands } from "./EditorTabCommands";

const owner = {
  account: "user",
  scope: "alpha",
  viewId: "editor",
  root: "/project",
  workspaceId: "root",
};
let source: unknown;
vi.mock("./workspaceFileTarget", () => ({
  useFileTarget: Object.assign(() => source, { getState: () => ({ source }) }),
}));
vi.mock("@features/settings/shortcuts", () => ({
  shortcutBindingMatches: (command: string, e: KeyboardEvent) =>
    command === "tab.closeAll" && e.metaKey && e.altKey && e.key === "w",
  useShortcutHandler: vi.fn(),
}));
afterEach(cleanup);
it("uses the editor's protected group close only in the original focused pane", () => {
  source = { ...owner, id: "root" };
  const close = vi.fn();
  function Example() {
    const anchor = useRef<HTMLDivElement>(null);
    return (
      <div ref={anchor} data-workspace-pane="">
        <EditorTabCommands owner={owner} anchor={anchor} closeGroup={close} />
        <div className="cm-editor">body</div>
        <div data-private-editor="">
          <div className="cm-editor">private</div>
        </div>
      </div>
    );
  }
  const { getByText } = render(<Example />);
  const key = { key: "w", altKey: true, metaKey: true };
  fireEvent.keyDown(getByText("body"), key);
  fireEvent.keyDown(getByText("body"), { ...key, repeat: true });
  fireEvent.keyDown(getByText("private"), key);
  source = undefined;
  fireEvent.keyDown(getByText("body"), key);
  expect(close).toHaveBeenCalledOnce();
});
