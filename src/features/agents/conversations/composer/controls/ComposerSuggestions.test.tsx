import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { loadChannel, useThreadStore } from "@/features/agents/channel-threads/thread_store";
import { row, rows, place, scope } from "./thread_fixtures.test_helpers";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { threadAPI } from "@/features/agents/channel-threads/thread_api";
import { linkedThreadFor, linkedThreadLink } from "@/shared/lib/linked_thread_route";
import { matchComposerThreadItems } from "./mention_threads";

const m = vi.hoisted(() => ({
  catalogFor: vi.fn(),
  mentionIndex: vi.fn(),
  matchMention: vi.fn(),
  prompts: vi.fn(),
  matchPrompts: vi.fn(),
  desktop: vi.fn(),
  listEngines: vi.fn(),
  engineModels: vi.fn(),
  invoke: vi.fn(),
}));

const session = vi.hoisted(() => ({ account: "me", generation: 1, space: "personal" }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => session.account,
  readAPISessionGeneration: () => session.generation,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  spaceWindow: () => ({ spaceId: session.space }),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: m.desktop }));
vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  listEngines: m.listEngines,
  engineModels: m.engineModels,
}));
vi.mock("@/features/agents/conversations/composer/commands/command_icons", async () => {
  const { Terminal } = await import("lucide-react");
  return { commandIcon: () => Terminal };
});
vi.mock("@/features/agents/conversations/composer/commands/engine_commands", () => ({
  catalogFor: m.catalogFor,
}));
vi.mock("./mention_files", () => ({
  mentionIndex: m.mentionIndex,
  matchMentionEntries: m.matchMention,
  prefetchMentionIndex: () => undefined,
}));
vi.mock("@/features/engine-config/prompts", () => ({
  promptsFor: m.prompts,
  matchPrompts: m.matchPrompts,
}));

import { useComposerSuggestions } from "./ComposerSuggestions";

const onAction = vi.fn();

function Harness(props: {
  draftScope?: string;
  threadPlace?: ThreadPlace;
  engine?: string;
  folder?: string;
  showSkillsInSlashMenu?: boolean;
}) {
  const [text, setText] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);
  const suggestions = useComposerSuggestions({
    text,
    draftScope: props.draftScope,
    threadPlace: props.threadPlace,
    showSkillsInSlashMenu: props.showSkillsInSlashMenu,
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
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
});
afterEach(cleanup);

function desktopModels() {
  m.desktop.mockReturnValue(true);
  m.listEngines.mockResolvedValue([
    { id: "codex", name: "Codex", installed: true, supportsMcp: true },
    { id: "claude", name: "Claude Code", installed: true, supportsMcp: true },
    { id: "grok", name: "Grok CLI", installed: false, supportsMcp: true },
    { id: "agy", name: "Antigravity", installed: true, supportsMcp: false },
  ]);
  m.invoke.mockResolvedValue([
    { engine: "codex", enabled: true },
    { engine: "claude", enabled: false },
    { engine: "grok", enabled: true },
    { engine: "agy", enabled: true },
  ]);
  m.engineModels.mockResolvedValue([
    { id: "default", label: "GPT default" },
    { id: "--unsafe", label: "GPT unsafe" },
    { id: "bad model", label: "GPT invalid" },
    { id: "https://invalid.example", label: "GPT endpoint" },
    { id: "provider/gpt-5", label: "GPT-5" },
  ]);
}

describe("T3 model references", () => {
  it("inserts a CLI-qualified prompt hint without a folder, model change or submission", async () => {
    desktopModels();
    render(<Harness draftScope="me/personal" folder="" />);
    await type("Compare @g");
    expect(m.listEngines).not.toHaveBeenCalled();
    await type("Compare @gpt:codex");
    const model = await screen.findByRole("option", {
      name: "Reference GPT-5 from Codex (model:codex/provider/gpt-5)",
    });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(model.textContent).toContain("@GPT-5");
    expect(m.engineModels.mock.calls).toEqual([["codex"]]);
    expect(m.mentionIndex).not.toHaveBeenCalled();
    expect(fireEvent.keyDown(field(), { key: "Enter" })).toBe(false);
    expect(field().value).toBe("Compare model:codex/provider/gpt-5 ");
    expect(field().selectionStart).toBe(field().value.length);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(m.invoke.mock.calls).toEqual([["engine_channels_list"]]);
    expect(onAction).not.toHaveBeenCalled();
  });

  it("keeps a keyboard-selected file when the model list arrives late", async () => {
    desktopModels();
    let finish!: (value: unknown) => void;
    m.engineModels.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    render(<Harness draftScope="me/space" />);
    await type("@gpt");
    await screen.findByRole("option", { name: "src" });
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    await act(async () => finish([{ id: "gpt-5", label: "GPT-5" }]));
    expect(screen.getByRole("listbox", { name: "Models and files" })).toBeTruthy();
    expect(screen.getByRole("option", { selected: true }).textContent).toBe("my notes.md");
    fireEvent.keyDown(field(), { key: "Tab" });
    expect(field().value).toBe('@"my notes.md" ');
  });

  it("keeps file suggestions and rejects unavailable catalogs and stale Space results", async () => {
    desktopModels();
    let finish!: (value: unknown) => void;
    m.engineModels.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const view = render(<Harness draftScope="me/space-a" />);
    await type("@gpt");
    m.invoke.mockRejectedValueOnce(new Error("offline"));
    view.rerender(<Harness draftScope="other/space-b" />);
    await act(async () => finish([{ id: "gpt-5", label: "GPT-5" }]));
    expect(screen.queryByRole("option", { name: /GPT-5/ })).toBeNull();
    fireEvent.pointerDown(await screen.findByRole("option", { name: "src" }));
    expect(field().value).toBe("@src/ ");
  });

  it("refreshes enabled CLIs without requerying for every character", async () => {
    desktopModels();
    render(<Harness draftScope="me/space" />);
    await type("@gp");
    await screen.findByRole("option", { name: /GPT-5/ });
    await type("@gpt");
    expect(m.listEngines).toHaveBeenCalledOnce();
    m.invoke.mockResolvedValue([]);
    await act(async () => {
      window.dispatchEvent(new Event("misty:engine-channels-changed"));
    });
    expect(screen.queryByRole("option", { name: /GPT-5/ })).toBeNull();
    expect(m.engineModels).toHaveBeenCalledOnce();
  });
});

describe("useComposerSuggestions", () => {
  it("does not insert a suggestion on backward Tab", async () => {
    render(<Harness />);
    await type("/rev");
    expect(screen.getByRole("listbox", { name: "Commands" })).toBeTruthy();
    expect(fireEvent.keyDown(field(), { key: "Tab", shiftKey: true })).toBe(true);
    expect(field().value).toBe("/rev");
  });

  it("offers the browser and the engine's own commands, and inserts a pick", async () => {
    render(<Harness />);
    await type("/");
    const list = screen.getByRole("listbox", { name: "Commands" });
    expect(list.textContent).toContain("/browser");
    expect(list.textContent).toContain("/computer");
    expect(list.textContent).toContain("/review[pr]Review the diff");
    expect(list.textContent).toContain("Project");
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

  it("offers skills and prompts", async () => {
    render(<Harness />);
    await type("$p");
    expect(screen.getByRole("listbox", { name: "Skills" }).textContent).toContain("$pdf");
    await type("!f");
    expect(screen.getByRole("listbox", { name: "Prompts" }).textContent).toContain("!fix");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(field().value).toBe("Fix the bug");
  });

  it("says when nothing matches, and offers no engine commands on Misty", async () => {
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
it("searches slash skills only with the opt-in, and inserts the real skill syntax", async () => {
  const view = render(<Harness />);
  await type("/pdf");
  expect(screen.queryByRole("option", { name: /pdf/ })).toBeNull();
  view.rerender(<Harness showSkillsInSlashMenu />);
  const skill = await screen.findByRole("option", { name: /pdf/ });
  expect(skill.textContent).toContain("$pdf");
  fireEvent.pointerDown(skill);
  expect(field().value).toBe("$pdf ");
  view.rerender(<Harness />);
  await type("/pdf");
  expect(screen.queryByRole("option", { name: /pdf/ })).toBeNull();
  await type("$pdf");
  expect(await screen.findByRole("option", { name: /pdf/ })).toBeTruthy();
});
it("discards a late skills lookup when a different Space takes over the composer", async () => {
  let finish!: (value: unknown) => void;
  m.catalogFor.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const view = render(<Harness draftScope="account-a/space-a" showSkillsInSlashMenu />);
  await type("/pdf");
  view.rerender(<Harness draftScope="account-b/space-b" showSkillsInSlashMenu />);
  await screen.findByRole("option", { name: /Read PDFs/ });
  await act(async () =>
    finish({
      skills: [
        { name: "pdf", description: "Old private skill", insert: "$pdf", source: "project" },
      ],
      commands: [],
    }),
  );
  expect(screen.queryByText("Old private skill")).toBeNull();
  expect(screen.getByRole("option", { name: /Read PDFs/ })).toBeTruthy();
});

// T3 Code packages/client-runtime/src/composerThreadItems.test.ts (3230a8a3,
// MIT, Copyright (c) 2026 T3 Tools Inc.). Misty's boundary is the current channel.
describe("T3 thread references", () => {
  beforeEach(() => {
    Object.assign(session, { account: "me", generation: 1, space: "personal" });
    desktopModels();
  });
  afterEach(() => useThreadStore.setState({ channels: {}, threads: {} }));

  it("inserts a readable owner-bound reference ahead of models and files without reading or sending", async () => {
    const list = vi.spyOn(threadAPI, "list").mockResolvedValue({ threads: rows });
    const messages = vi.spyOn(threadAPI, "messages");
    const send = vi.spyOn(threadAPI, "send");
    await loadChannel(place);
    render(<Harness draftScope={scope} threadPlace={place} />);
    await type("@");
    expect(screen.queryByRole("option", { name: /Reference thread/ })).toBeNull();
    await type("Compare @gpt");
    const item = await screen.findByRole("option", { name: "Reference thread GPT notes" });
    expect(screen.getAllByRole("option", { name: /Reference thread/ })).toHaveLength(1);
    expect(screen.getByRole("option", { selected: true })).toBe(item);
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    expect(screen.getByRole("option", { selected: true }).textContent).toContain("@GPT-5");
    fireEvent.keyDown(field(), { key: "ArrowDown" });
    expect(screen.getByRole("option", { selected: true }).textContent).toBe("src");
    fireEvent.keyDown(field(), { key: "ArrowUp" });
    fireEvent.keyDown(field(), { key: "ArrowUp" });
    expect(fireEvent.keyDown(field(), { key: "Enter" })).toBe(false);
    const link = linkedThreadLink(
      await linkedThreadFor("me", {
        spaceId: "personal",
        channelId: "chat",
        threadId: "notes",
      }),
    );
    expect(field().value).toBe(`Compare Thread “GPT notes” (${link}) `);
    expect(field().selectionStart).toBe(field().value.length);
    await type(field().value.replace("notes”", "outline”"));
    expect(field().value).toContain("GPT outline");
    expect(list).toHaveBeenCalledOnce();
    expect(messages).not.toHaveBeenCalled();
    expect(send).not.toHaveBeenCalled();
    expect(onAction).not.toHaveBeenCalled();
  });

  it("ranks title matches and recency, cleans labels and caps the list at five", async () => {
    vi.spyOn(threadAPI, "list").mockResolvedValue({
      threads: [
        ...rows,
        ...Array.from({ length: 6 }, (_, i) =>
          row(String(i), "GPT draft", { updated_at: `2026-02-0${i + 1}` }),
        ),
        row("exact", "GPT"),
        row("unsafe", "Launch\n@secret /computer [link]"),
      ],
    });
    await loadChannel(place);
    const channel = useThreadStore.getState().channels.chat;
    const match = (query: string) => matchComposerThreadItems(channel, place, query);
    expect(match("gpt").map(({ id }) => id)).toEqual(["exact", "5", "4", "3", "2"]);
    expect(match("launch")[0].name).toBe("Launch secret computer link");
    expect(match("")).toEqual([]);
    expect(matchComposerThreadItems(channel, { ...place, threadId: "gone" }, "gpt")).toEqual([]);
  });

  it("leaves the draft alone if the caret moved after the menu opened", async () => {
    vi.spyOn(threadAPI, "list").mockResolvedValue({ threads: rows });
    await loadChannel(place);
    render(<Harness draftScope={scope} threadPlace={place} />);
    await type("Before @gpt");
    const item = await screen.findByRole("option", { name: "Reference thread GPT notes" });
    field().setSelectionRange(0, 0);
    fireEvent.pointerDown(item);
    expect(field().value).toBe("Before @gpt");
  });

  it("replaces a mention in the middle without duplicating the existing space", async () => {
    vi.spyOn(threadAPI, "list").mockResolvedValue({ threads: rows });
    await loadChannel(place);
    render(<Harness draftScope={scope} threadPlace={place} folder="" />);
    fireEvent.change(field(), {
      target: { value: "@gpt after", selectionStart: 4, selectionEnd: 4 },
    });
    await screen.findByRole("option", { name: "Reference thread GPT notes" });
    // A browser runs this after React commits the longer textarea value.
    const frames: FrameRequestCallback[] = [];
    vi.mocked(window.requestAnimationFrame).mockImplementation((callback) => frames.push(callback));
    expect(fireEvent.keyDown(field(), { key: "Tab" })).toBe(false);
    act(() => frames.forEach((callback) => callback(performance.now())));
    expect(field().value).toMatch(/^Thread “GPT notes” \(misty:\/\/linked\/.*\) after$/);
    expect(field().selectionStart).toBe(field().value.indexOf("after"));
  });

  it("never offers cached titles or a previous account's list", async () => {
    let complete!: () => void;
    vi.spyOn(threadAPI, "list").mockImplementation((_space, _chat, cached) => {
      cached?.({ threads: rows });
      return new Promise((resolve) => {
        complete = () => resolve({ threads: rows });
      });
    });
    const loading = loadChannel(place);
    render(<Harness draftScope={scope} threadPlace={place} folder="" />);
    await type("@gpt");
    expect(screen.queryByRole("option", { name: /Reference thread/ })).toBeNull();
    session.account = "other";
    await act(async () => {
      complete();
      await loading;
    });
    await type("@gp");
    expect(screen.queryByRole("option", { name: /Reference thread/ })).toBeNull();
  });

  it.each(["account", "generation", "space"] as const)(
    "checks %s again on Tab before inserting",
    async (change) => {
      vi.spyOn(threadAPI, "list").mockResolvedValue({ threads: rows });
      await loadChannel(place);
      render(<Harness draftScope={scope} threadPlace={place} folder="" />);
      await type("@gpt");
      await screen.findByRole("option", { name: "Reference thread GPT notes" });
      if (change === "generation") session.generation++;
      else session[change] = "other";
      expect(fireEvent.keyDown(field(), { key: "Tab" })).toBe(false);
      expect(field().value).toBe("@gpt");
    },
  );
});
