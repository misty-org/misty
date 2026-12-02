import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  catalogFor: vi.fn(),
  mistyCommandsFor: vi.fn(),
  concepts: vi.fn(),
  mentionIndex: vi.fn(),
  matchMention: vi.fn(),
  prompts: vi.fn(),
  matchPrompts: vi.fn(),
  personas: vi.fn(),
}));

vi.mock("@/features/agents/engines/engines_api", () => ({ mistyEngine: "misty" }));
vi.mock("@/features/agents/conversations/composer/commands/command_icons", async () => {
  const { Terminal } = await import("lucide-react");
  return { commandIcon: () => Terminal };
});
vi.mock("@/features/agents/conversations/composer/commands/engine_commands", () => ({
  catalogFor: m.catalogFor,
  mistyCommandsFor: m.mistyCommandsFor,
}));
vi.mock("@/features/agents/engines/engine_concepts", () => ({ engineConceptsFor: m.concepts }));
vi.mock("./mention_files", () => ({
  mentionIndex: m.mentionIndex,
  matchMentionEntries: m.matchMention,
  prefetchMentionIndex: () => undefined,
}));
vi.mock("@/features/engine-config/prompts", () => ({
  promptsFor: m.prompts,
  matchPrompts: m.matchPrompts,
}));
vi.mock("@/features/agents/personas/PersonaSuggestions", () => ({
  personaSuggestions: m.personas,
  PersonaMakeAgent: (props: { id: string }) => <span>Make {props.id}</span>,
}));

import { useComposerSuggestions } from "./ComposerSuggestions";

const onAction = vi.fn();

function Harness(props: { engine?: string; folder?: string }) {
  const [text, setText] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);
  const suggestions = useComposerSuggestions({
    text,
    setText,
    textareaRef: ref,
    engine: props.engine ?? "claude",
    folder: props.folder ?? "/repo",
    onAction,
  });
  return (
    <div>
      {suggestions.popup}
      <textarea
        ref={ref}
        aria-label="Message"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (suggestions.onKeyDown(event)) event.preventDefault();
        }}
      />
      <p data-testid="open">{String(suggestions.open)}</p>
    </div>
  );
}

const field = () => screen.getByLabelText("Message") as HTMLTextAreaElement;
const type = async (text: string) => {
  fireEvent.change(field(), { target: { value: text, selectionStart: text.length } });
  await act(async () => new Promise((resolve) => setTimeout(resolve, 5)));
};

beforeEach(() => {
  for (const fn of Object.values(m)) fn.mockReset();
  onAction.mockReset();
  m.catalogFor.mockResolvedValue({
    commands: [
      {
        name: "review",
        description: "Review the diff",
        insert: "/review ",
        argumentHint: "[pr]",
        source: "builtin",
      },
      { name: "deploy", description: "Ship it", insert: "/deploy ", source: "project" },
      { name: "goal", description: "dup", insert: "/goal ", source: "user" },
    ],
    skills: [{ name: "pdf", description: "Read PDFs", insert: "$pdf ", source: "user" }],
  });
  m.mistyCommandsFor.mockReturnValue([{ name: "goal", description: "Keep going", hint: "[goal]" }]);
  m.concepts.mockResolvedValue({});
  m.mentionIndex.mockResolvedValue([]);
  m.matchMention.mockReturnValue([
    { rel: "src", isDir: true },
    { rel: "my notes.md", isDir: false },
  ]);
  m.prompts.mockResolvedValue([]);
  m.matchPrompts.mockReturnValue([
    {
      path: "/p/fix.md",
      name: "fix",
      description: "Fix bugs",
      content: "Fix the bug",
      scope: "workspace",
    },
  ]);
  m.personas.mockReturnValue([
    {
      key: "persona:designer",
      name: "designer",
      description: "Designs",
      insert: "#designer ",
      icon: "persona",
      persona: "designer",
    },
  ]);
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});
afterEach(cleanup);

describe("useComposerSuggestions", () => {
  it("offers Misty's commands, the browser and the engine's own, and inserts a pick", async () => {
    render(<Harness />);
    await type("/");
    const list = screen.getByRole("listbox", { name: "Commands" });
    expect(list.textContent).toContain("/browser");
    expect(list.textContent).toContain("/computer");
    expect(list.textContent).toContain("/goal[goal]Keep going");
    expect(list.textContent).toContain("/review[pr]Review the diff");
    expect(list.textContent).toContain("Project");
    expect(list.textContent).not.toContain("dup");
    await type("/rev");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(field().value).toBe("/review ");
  });

  it("runs the browser action and clears the trigger", async () => {
    render(<Harness />);
    await type("/brow");
    fireEvent.pointerDown(screen.getByRole("option", { name: /browser/ }));
    expect(onAction).toHaveBeenCalledWith("browser");
    expect(field().value).toBe("");
  });

  it("moves through the list with the arrows and dismisses it with Escape", async () => {
    render(<Harness />);
    await type("/");
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    fireEvent.keyDown(field(), { key: "ArrowUp" });
    fireEvent.keyDown(field(), { key: "ArrowUp" });
    fireEvent.keyDown(field(), { key: "Tab" });
    expect(field().value).toBe("/review ");
    await type("/x");
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.getByTestId("open").textContent).toBe("false");
  });

  it("mentions files and folders, quoting names with spaces", async () => {
    render(<Harness />);
    await type("look at @no");
    expect(screen.getByRole("listbox", { name: "Files" })).toBeTruthy();
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(field().value).toBe('look at @"my notes.md" ');
    await type("@s");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(field().value).toBe("@src/ ");
  });

  it("asks for a folder before mentioning files", async () => {
    render(<Harness folder="" />);
    await type("@a");
    expect(screen.getByText("Link a folder to this Space to mention its files")).toBeTruthy();
    fireEvent.keyDown(field(), { key: "Enter" });
  });

  it("offers skills, prompts and templates", async () => {
    render(<Harness />);
    await type("$p");
    expect(screen.getByRole("listbox", { name: "Skills" }).textContent).toContain("$pdf");
    await type("!f");
    expect(screen.getByRole("listbox", { name: "Prompts" }).textContent).toContain("!fix");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(field().value).toBe("Fix the bug");
    await type("#d");
    expect(screen.getByText("Make designer")).toBeTruthy();
  });

  it("says when nothing matches, and offers only Misty's commands on Misty", async () => {
    m.matchPrompts.mockReturnValue([]);
    render(<Harness engine="misty" />);
    await type("!zz");
    expect(screen.getByText("No prompts yet")).toBeTruthy();
    await type("$zz");
    expect(screen.getByText("No skills found for this engine")).toBeTruthy();
    await type("/");
    expect(screen.queryByText("/browser")).toBeNull();
    expect(m.catalogFor).not.toHaveBeenCalled();
  });

  it("ignores keys while no trigger is open", () => {
    render(<Harness />);
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(screen.getByTestId("open").textContent).toBe("false");
  });
});
