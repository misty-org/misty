import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ tokens: true }));

vi.mock("./fileLinks/FileLink", () => ({
  FileLink: ({ path, children }: { path: string; children: ReactNode }) => (
    <span data-file={path}>{children}</span>
  ),
}));
vi.mock("./streaming/shiki_tokens", () => ({
  closedFence: (text: string) => /```\s*$/.test(text.trim()),
  useCodeTokens: (code: string) =>
    host.tokens ? code.split("\n").map((line) => [{ content: line, color: "rgb(1, 2, 3)" }]) : null,
}));
vi.mock("./use_math_plugin", () => ({ useMathPlugin: () => null }));
vi.mock("@/features/agents/tutor/cursor/SketchBlock", () => ({
  SketchBlock: ({ source }: { source: string }) => <div data-testid="sketch">{source}</div>,
}));

import { MistyMarkdown } from "./MistyMarkdownView";

const mount = (text: string, streaming = false) =>
  render(
    <TooltipProvider>
      <MistyMarkdown streaming={streaming}>{text}</MistyMarkdown>
    </TooltipProvider>,
  );

beforeEach(() => {
  host.tokens = true;
});
afterEach(cleanup);

describe("MistyMarkdown", () => {
  it("renders a reply's headings, lists, tables and links", () => {
    mount(
      "# Plan\n\n- one\n- two\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n[site](https://example.com)",
    );
    expect(screen.getByRole("heading", { name: "Plan" })).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByRole("table")).toBeTruthy();
    expect(screen.getByRole("link", { name: "site" }).getAttribute("href")).toBe(
      "https://example.com",
    );
  });

  it("turns GitHub callouts into labeled callouts and leaves plain quotes alone", () => {
    const view = mount("> [!WARNING]\n> Back up first.\n\n> Just a quote.");
    expect(screen.getByText("Warning")).toBeTruthy();
    expect(screen.getByText("Back up first.")).toBeTruthy();
    expect(view.container.querySelector("blockquote")?.textContent).toContain("Just a quote.");
  });

  it("links file paths in code and links to the file", () => {
    const view = mount("See `src/app/main.tsx` and [the notes](docs/notes.md), not `npm run dev`.");
    const files = [...view.container.querySelectorAll("[data-file]")].map((node) =>
      node.getAttribute("data-file"),
    );
    expect(files).toEqual(["src/app/main.tsx", "docs/notes.md"]);
  });

  it("shows code with its highlighting and a copy button", () => {
    const view = mount("```ts\nconst a = 1;\nconst b = 2;\n```");
    const code = view.container.querySelector("pre code")!;
    expect(code.textContent).toBe("const a = 1;\nconst b = 2;");
    expect(code.querySelector("span")?.getAttribute("style")).toContain("color");
    expect(screen.getByRole("button", { name: "Copy code" })).toBeTruthy();
    cleanup();
    host.tokens = false;
    const plain = mount("```\nplain\n```");
    expect(plain.container.querySelector("pre")?.textContent).toContain("plain");
  });

  it("asks before loading a picture from another site", () => {
    const view = mount(
      "![chart](https://images.example.com/c.png)\n\n![](https://images.example.com/d.png)\n\n![local](/logo.png)",
    );
    expect(view.container.querySelectorAll("img")).toHaveLength(1);
    fireEvent.click(
      screen.getByRole("button", { name: 'Show image "chart" from images.example.com' }),
    );
    expect(screen.getByRole("button", { name: "Show image from images.example.com" })).toBeTruthy();
    expect(view.container.querySelectorAll("img")).toHaveLength(2);
  });

  it("draws a sketch block with the sketch view", async () => {
    mount('```misty-sketch\n{"surface":"board"}\n```');
    expect((await screen.findByTestId("sketch")).textContent).toContain('"surface":"board"');
  });

  it("shows a reply as it streams, then settled", () => {
    const view = mount("Hello **wor", true);
    expect(view.container.textContent).toContain("Hello");
    view.rerender(
      <TooltipProvider>
        <MistyMarkdown streaming={false}>{"Hello **world** 🎉"}</MistyMarkdown>
      </TooltipProvider>,
    );
    expect(view.container.querySelector("strong")?.textContent).toBe("world");
  });

  it("lays out a very long reply in parts after the first paint", async () => {
    const text = Array.from(
      { length: 400 },
      (_, i) => `Paragraph ${i} ${"words ".repeat(10)}`,
    ).join("\n\n");
    const view = mount(text);
    expect(view.container.querySelector("p")).toBeNull();
    expect(view.container.textContent).toContain("Paragraph 0");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    await vi.waitFor(() => expect(view.container.querySelectorAll("[aria-busy]")).toHaveLength(0));
    expect(view.container.querySelectorAll("p").length).toBe(400);
  });

  it("reads JSON as readable text", () => {
    const view = mount('{"name":"Ada","role":"Writer"}');
    expect(view.container.textContent).toContain("Ada");
  });
});
