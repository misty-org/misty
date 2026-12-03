import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider, resetNotices } from "@misty/ui";

const native = vi.hoisted(() => ({
  saved: { fontFamily: "", codeFontFamily: "", fontFile: "", codeFontFile: "" },
  calls: [] as Array<[string, Record<string, unknown>]>,
  fail: {} as Record<string, string>,
  picked: [] as string[],
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    if (native.fail[command]) throw new Error(native.fail[command]);
    if (command === "engine_fonts_get") return native.saved;
    if (command === "engine_fonts_set") {
      native.saved = args.preferences as typeof native.saved;
      return native.saved;
    }
    if (command === "engine_fonts_pick") return `/fonts/${args.role}.ttf`;
    if (command === "engine_fonts_read") return btoa("font");
    return undefined;
  }),
}));
vi.mock("@/shared/lib/file_pick", () => ({
  pickPaths: vi.fn(async () => native.picked),
}));

import { FontsSection } from "./FontsSection";

const sent = (command: string) => native.calls.filter(([name]) => name === command);

function show() {
  return render(
    <TooltipProvider>
      <FontsSection />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

async function pick(label: string, option: string) {
  const trigger = (await screen.findAllByRole("combobox"))[label === "Interface font" ? 0 : 1]!;
  fireEvent.keyDown(trigger, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: option }));
}

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  Element.prototype.hasPointerCapture ??= () => false;
  localStorage.clear();
  resetNotices();
  native.saved = { fontFamily: "", codeFontFamily: "", fontFile: "", codeFontFile: "" };
  native.calls.length = 0;
  native.fail = {};
  native.picked = [];
  document.documentElement.style.removeProperty("--font-sans");
  document.documentElement.style.removeProperty("--font-mono");
});

afterEach(cleanup);

describe("fonts in Settings", () => {
  it("uses an installed font for code once its name is typed", async () => {
    show();
    await pick("Code font", "Installed font");
    const field = await screen.findByRole("textbox", { name: "Code font family" });
    fireEvent.change(field, { target: { value: '"Maple Mono", monospace' } });
    fireEvent.blur(field);
    await waitFor(() => expect(sent("engine_fonts_set")).toHaveLength(1));
    expect(native.saved.codeFontFamily).toBe('"Maple Mono", monospace');
    expect(document.documentElement.style.getPropertyValue("--font-mono")).toContain("Maple Mono");
  });

  it("refuses a font name that isn't one and saves nothing", async () => {
    show();
    await pick("Interface font", "Installed font");
    const field = await screen.findByRole("textbox", { name: "Interface font family" });
    fireEvent.change(field, { target: { value: "x; color: red" } });
    fireEvent.blur(field);
    expect(await screen.findByText(/without font-family:/)).toBeTruthy();
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(sent("engine_fonts_set")).toHaveLength(0);
  });

  it("goes back to Misty's font", async () => {
    native.saved = { ...native.saved, fontFamily: "Georgia" };
    show();
    expect(await screen.findByRole("textbox", { name: "Interface font family" })).toBeTruthy();
    await pick("Interface font", "Misty's font");
    await waitFor(() => expect(native.saved.fontFamily).toBe(""));
    expect(screen.queryByRole("textbox", { name: "Interface font family" })).toBeNull();
    expect(document.documentElement.style.getPropertyValue("--font-sans")).toBe("");
  });

  it("uses a font file the person picks", async () => {
    native.picked = ["/Users/me/Downloads/Comic.ttf"];
    show();
    await pick("Interface font", "Font file");
    fireEvent.click(await screen.findByRole("button", { name: "Choose font file" }));
    await waitFor(() =>
      expect(native.saved).toMatchObject({ fontFamily: "custom", fontFile: "/fonts/ui.ttf" }),
    );
    expect(sent("engine_fonts_pick")[0]![1]).toEqual({
      role: "ui",
      path: "/Users/me/Downloads/Comic.ttf",
    });
    expect(await screen.findByRole("button", { name: "ui.ttf" })).toBeTruthy();
  });

  it("says why a font file was refused", async () => {
    native.picked = ["/huge.ttf"];
    native.fail.engine_fonts_pick = "font.err.too_large";
    show();
    await pick("Code font", "Font file");
    fireEvent.click(await screen.findByRole("button", { name: "Choose font file" }));
    expect(await screen.findByText("The font file is too large (64 MB at most).")).toBeTruthy();
  });

  it("shows the fonts it last used while it reads them, and says when it can't", async () => {
    localStorage.setItem("misty.fonts:v1", JSON.stringify({ codeFontFamily: "Menlo" }));
    native.fail.engine_fonts_get = "settings unreadable";
    show();
    expect(screen.getByRole("textbox", { name: "Code font family" })).toBeTruthy();
    expect(await screen.findByText("settings unreadable")).toBeTruthy();
    expect(within(document.body).getAllByRole("combobox")).toHaveLength(2);
  });
});
