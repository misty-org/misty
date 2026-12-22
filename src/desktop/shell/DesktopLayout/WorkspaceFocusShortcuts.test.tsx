import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { dispatchShortcutEvent, claimShortcuts } from "@/features/shortcuts";
import { useWorkspaceFocusShortcuts } from "./use_workspace_focus_shortcuts";

vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
beforeEach(() => {
  window.addEventListener("keydown", dispatch, true);
  vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
    new DOMRect(0, 0, 120, 30),
  ] as unknown as DOMRectList);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  cleanup();
  vi.restoreAllMocks();
});
function Frame({ enabled = true }: { enabled?: boolean }) {
  useWorkspaceFocusShortcuts(enabled);
  return (
    <div data-misty-desktop-frame="">
      <aside data-sidebar-panel="">
        <button>Menu</button>
        <button aria-current="page">Agent threads</button>
      </aside>
      <section data-workspace-pane="one" tabIndex={0}>
        <div aria-hidden>
          <input aria-label="Hidden input" />
        </div>
        <button>Pane toolbar</button>
        <div data-workspace-thread-list="">
          <input aria-label="Search threads" />
        </div>
        <button>Open row</button>
        <div data-slot="message-composer">
          <button>Attach</button>
          <div data-slot="message-composer-text">
            <textarea aria-label="Draft" />
          </div>
        </div>
        <section data-workspace-side-panel="">
          <button>Files</button>
        </section>
        <div data-terminal-stage="">
          <textarea aria-label="Terminal stage" />
        </div>
        <div data-terminal-pane="">
          <textarea aria-label="Shell" />
        </div>
        <div className="xterm">
          <textarea aria-label="Terminal" />
        </div>
        <div className="cm-editor">
          <textarea aria-label="Editor" />
        </div>
        <div data-browser-shortcuts="guest">
          <input aria-label="Browser" />
        </div>
        <div role="dialog">
          <input aria-label="Dialog" />
        </div>
      </section>
      <section data-workspace-pane="hidden" data-tab-kept="">
        <button>Kept</button>
      </section>
      <section data-workspace-pane="two">
        <button>Neighbor</button>
      </section>
    </div>
  );
}
const key = (extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement!, { key: "F6", code: "F6", ...extra });
const button = (name: string) => screen.getByRole("button", { name });
it("cycles both ways through visible workspace areas and restores the prior control per pane", () => {
  render(<Frame />);
  key();
  expect(document.activeElement).toBe(button("Agent threads"));
  key();
  expect(document.activeElement).toBe(screen.getByLabelText("Search threads"));
  button("Open row").focus();
  key({ metaKey: true });
  expect(document.activeElement).toBe(screen.getByLabelText("Draft"));
  key();
  expect(document.activeElement).toBe(button("Files"));
  key();
  expect(document.activeElement).toBe(button("Neighbor"));
  key();
  expect(document.activeElement).toBe(button("Agent threads"));
  key({ shiftKey: true, metaKey: true });
  expect(document.activeElement).toBe(button("Neighbor"));
  key({ shiftKey: true });
  key({ shiftKey: true });
  key({ shiftKey: true });
  expect(document.activeElement).toBe(button("Open row"));
});
it("keeps editor, terminal, dialog, IME, claimed views and shortcut capture untouched", () => {
  const { rerender } = render(<Frame />);
  for (const label of ["Terminal", "Shell", "Terminal stage", "Editor", "Browser", "Dialog"]) {
    const target = screen.getByLabelText(label);
    target.focus();
    key();
    key({ metaKey: true });
    for (const code of ["KeyC", "KeyS", "BracketLeft", "BracketRight"]) {
      expect(fireEvent.keyDown(target, { key: code, code, ctrlKey: true, shiftKey: true })).toBe(
        true,
      );
    }
    expect(document.activeElement).toBe(target);
  }
  const input = screen.getByLabelText("Search threads");
  input.focus();
  key({ repeat: true });
  key({ isComposing: true });
  key({ keyCode: 229 });
  expect(document.activeElement).toBe(input);
  const release = claimShortcuts(input, () => true);
  key();
  release();
  expect(document.activeElement).toBe(input);
  document.documentElement.dataset.shortcutCapture = "true";
  try {
    key();
    expect(document.activeElement).toBe(input);
  } finally {
    delete document.documentElement.dataset.shortcutCapture;
  }
  rerender(<Frame enabled={false} />);
  key();
  expect(document.activeElement).toBe(input);
});
