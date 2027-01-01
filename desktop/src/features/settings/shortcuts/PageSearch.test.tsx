import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SearchField } from "@misty-ui/desktop";
import { useSettingsStore } from "@features/settings/preferences/useSettingsStore";
import { hydrateShortcutsSnapshot } from "@api/native/settingsPlugins";
import { dispatchShortcutEvent } from "./Runtime";

vi.mock("@api/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@shared/shortcuts/bindings", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  detectShortcutPlatform: () => "macos",
}));
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
beforeEach(() => {
  useSettingsStore.setState({ shortcuts: null });
  window.addEventListener("keydown", dispatch, true);
  vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
    new DOMRect(0, 0, 80, 24),
  ] as unknown as DOMRectList);
});
afterEach(() => {
  window.removeEventListener("keydown", dispatch, true);
  useSettingsStore.setState({ shortcuts: null });
  vi.restoreAllMocks();
  cleanup();
});

function find(target: Element, extra: KeyboardEventInit = {}) {
  return fireEvent.keyDown(target, { key: "f", code: "KeyF", metaKey: true, ...extra });
}
it("focuses and selects only the focused pane's visible page query", () => {
  render(
    <>
      <div data-workspace-pane="other">
        <SearchField findScope="page" aria-label="Other" />
      </div>
      <div data-workspace-pane="main" data-pane-focused="true">
        <div data-tab-kept="">
          <SearchField findScope="page" aria-label="Retained" />
        </div>
        <SearchField findScope="page" disabled aria-label="Disabled" />
        <SearchField findScope="page" defaultValue="abc" aria-label="Library" />
      </div>
    </>,
  );
  expect(find(document.body)).toBe(false);
  const input = screen.getByLabelText("Library") as HTMLInputElement;
  expect(document.activeElement).toBe(input);
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 3]);
  expect(find(input)).toBe(false);
});

it("leaves editable fields, nested controls, IME and ambiguous splits alone", () => {
  const { container } = render(
    <>
      <SearchField findScope="page" aria-label="Page" />
      <textarea />
      <div className="xterm" />
      <div data-browser-shortcuts="" />
      <div className="cm-editor" />
    </>,
  );
  for (const el of [...container.children].slice(1)) expect(find(el)).toBe(true);
  expect(find(document.body, { isComposing: true })).toBe(true);
  render(<SearchField findScope="page" aria-label="Other" />);
  expect(find(document.body)).toBe(true);
});

it("scopes Settings Find to its overlay and yields to a nested dialog", () => {
  render(
    <>
      <SearchField findScope="page" aria-label="Library" />
      <div role="dialog" data-slot="workspace-overlay-panel">
        <SearchField findScope="settings" aria-label="Search settings" />
        <button>Preferences</button>
      </div>
    </>,
  );
  const button = screen.getByText("Preferences");
  expect(find(button)).toBe(false);
  expect(document.activeElement).toBe(screen.getByLabelText("Search settings"));
  render(
    <div role="dialog">
      <button>Nested</button>
    </div>,
  );
  expect(find(screen.getByText("Nested"))).toBe(true);
});

it("uses the customized page shortcut without reassigning Settings", () => {
  useSettingsStore.setState({
    shortcuts: hydrateShortcutsSnapshot({
      path: "test",
      overrides: [{ commandId: "page.search", primary: "Cmd+K", alternate: null }],
    }),
  });
  render(<SearchField findScope="page" aria-label="Library" />);
  expect(find(document.body)).toBe(true);
  expect(find(document.body, { key: "k", code: "KeyK" })).toBe(false);
  expect(document.activeElement).toBe(screen.getByLabelText("Library"));
});
