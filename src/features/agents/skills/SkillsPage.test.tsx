import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SkillsPage } from "./SkillsPage";

const host = vi.hoisted(() => ({ invoke: vi.fn(), reveal: vi.fn(), pick: vi.fn(), copy: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({ revealInSystem: host.reveal }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: host.pick }));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["claude", "codex", "agy", "grok"],
  ENGINE_NAMES: { claude: "Claude Code", codex: "Codex", agy: "Antigravity", grok: "Grok CLI" },
}));

const path = "/home/me/.agents/skills/build/SKILL.md";
const skill = {
  id: "build",
  name: "build",
  description: "Compile the project",
  scope: "user",
  path,
  updatedAt: 123,
  insert: "$build ",
};
beforeEach(() => {
  vi.clearAllMocks();
  host.reveal.mockResolvedValue(undefined);
  host.pick.mockResolvedValue(["/project"]);
  host.invoke.mockImplementation(
    async (_method: string, { engine, folder }: { engine: string; folder: string | null }) => {
      if (engine === "codex")
        return [
          skill,
          {
            ...skill,
            name: "Cafe\u0301",
            scope: "plugin",
            path: "/plugins/Filter/SKILL.md",
            insert: "$cafe ",
          },
          ...(folder
            ? [
                {
                  ...skill,
                  name: "workspace",
                  scope: "project",
                  path: folder + "/.agents/skills/workspace/SKILL.md",
                  insert: "$workspace ",
                },
              ]
            : []),
        ];
      if (engine === "agy") return [{ ...skill, insert: "/build " }];
      return [];
    },
  );
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: host.copy } });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it("loads the four local catalogs and opens the exact manifest with both CLI spellings", async () => {
  render(<SkillsPage />);
  fireEvent.click(await screen.findByRole("option", { name: "build" }));
  expect(host.invoke).toHaveBeenCalledTimes(4);
  for (const engine of ["codex", "claude", "grok", "agy"])
    expect(host.invoke).toHaveBeenCalledWith("skills_discover", { engine, folder: null });
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByText(path)).toBeTruthy();
  expect(dialog.getByText("$build")).toBeTruthy();
  expect(dialog.getByText("/build")).toBeTruthy();
  fireEvent.click(dialog.getByRole("button", { name: "Copy Codex invocation" }));
  await waitFor(() => expect(host.copy).toHaveBeenCalledWith("$build"));
  fireEvent.click(dialog.getByRole("button", { name: "Copy path" }));
  expect(host.copy).toHaveBeenCalledWith(path);
  fireEvent.click(dialog.getByRole("button", { name: "Reveal file" }));
  expect(host.reveal).toHaveBeenCalledWith(path);
  fireEvent.click(dialog.getByRole("button", { name: "Done" }));
  fireEvent.click(screen.getByRole("button", { name: "Refresh skills" }));
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(8));
});

it("filters decomposed names, changes project scope explicitly, and copies only selected results", async () => {
  render(<SkillsPage />);
  const first = await screen.findByRole("option", { name: "build" });
  fireEvent.keyDown(first, { key: "End" });
  expect(document.activeElement).toBe(screen.getAllByRole("option").at(-1));
  const search = screen.getByRole("searchbox");
  fireEvent.change(search, { target: { value: "café" } });
  expect(screen.getAllByRole("option")).toHaveLength(1);
  expect(screen.queryByRole("option", { name: "build" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Choose workspace" }));
  await screen.findByRole("option", { name: "workspace" });
  expect(host.invoke).toHaveBeenCalledWith("skills_discover", {
    engine: "codex",
    folder: "/project",
  });
  fireEvent.click(screen.getByRole("button", { name: /^Workspace/ }));
  fireEvent.click(screen.getByRole("button", { name: "Select" }));
  fireEvent.click(screen.getByRole("button", { name: "Select results" }));
  fireEvent.click(screen.getByRole("button", { name: "Copy list" }));
  expect(host.copy).toHaveBeenCalledWith("/project/.agents/skills/workspace/SKILL.md");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  fireEvent.click(screen.getByRole("button", { name: "Clear workspace" }));
  await screen.findByRole("option", { name: "build" });
  expect(screen.queryByRole("option", { name: "workspace" })).toBeNull();
});

it("keeps the usable engines when one CLI scan fails and never displays raw native failure text", async () => {
  host.invoke.mockRejectedValueOnce(new Error("secret in stderr"));
  render(<SkillsPage />);
  expect((await screen.findByRole("alert")).textContent).toContain("Claude Code");
  expect(screen.queryByText(/secret in stderr/)).toBeNull();
  expect(screen.getByRole("option", { name: "build" })).toBeTruthy();
});

const scope = JSON.stringify(["a", "profile", "win", null]);
const action = (name: string) => screen.getByRole("button", { name });
const commands = (method: string) => host.invoke.mock.calls.filter(([name]) => name === method);

it("reads only on request, displays untrusted skill source as inert text and drops it on scope change", async () => {
  const view = render(<SkillsPage scope={scope} />);
  fireEvent.click(await screen.findByRole("option", { name: "build" }));
  const source =
    "---\nallowed-tools:\n  - Read\n  - 'Write'\nmodel: example\n---\n<img src='/untrusted' />\n!\u0060echo risky\u0060";
  expect(commands("skills_review")).toHaveLength(0);
  host.invoke.mockResolvedValueOnce(source);
  fireEvent.click(action("Review SKILL.md"));
  expect((await screen.findByLabelText("SKILL.md source")).textContent).toBe(source);
  expect(commands("skills_review")).toEqual([
    ["skills_review", { scope, folder: null, path, updatedAt: 123 }],
  ]);
  expect(screen.getByText("Read, Write")).toBeTruthy();
  expect(screen.queryByRole("img")).toBeNull();
  view.rerender(<SkillsPage scope={JSON.stringify(["a", "profile", "win", "space"])} />);
  expect(screen.queryByRole("dialog")).toBeNull();
  await screen.findByRole("option", { name: "build" });
});

it("binds a project review to the chosen root, masks stale errors and keeps plugins outside review", async () => {
  render(<SkillsPage scope={scope} />);
  fireEvent.click(await screen.findByRole("option", { name: "Cafe\u0301" }));
  expect(screen.queryByRole("button", { name: "Review SKILL.md" })).toBeNull();
  fireEvent.click(action("Done"));
  fireEvent.click(action("Choose workspace"));
  fireEvent.click(await screen.findByRole("option", { name: "workspace" }));
  host.invoke.mockRejectedValueOnce("sensitive path");
  fireEvent.click(action("Review SKILL.md"));
  expect((await screen.findByRole("alert")).textContent).toContain("Refresh Skills");
  expect(screen.queryByText(/sensitive path/)).toBeNull();
  expect(commands("skills_review")).toEqual([
    [
      "skills_review",
      {
        scope,
        folder: "/project",
        path: "/project/.agents/skills/workspace/SKILL.md",
        updatedAt: 123,
      },
    ],
  ]);
});

it("shows exact contents and saves only after explicit review, preserving the draft on refusal", async () => {
  render(<SkillsPage scope={scope} />);
  await screen.findByRole("option", { name: "build" });
  fireEvent.click(action("New skill"));
  const description = 'Explain "targets": #1';
  const instructions = "Check the project first.";
  const edit = (name: string, value: string) =>
    fireEvent.change(screen.getByLabelText(name), { target: { value } });
  await screen.findByLabelText("Skill name");
  edit("Skill name", "../oops");
  edit("Description", description);
  edit("Instructions", instructions);
  fireEvent.click(action("Review SKILL.md"));
  expect(screen.getByRole("alert").textContent).toContain("Choose a name");
  edit("Skill name", "project-check");
  fireEvent.click(action("Review SKILL.md"));
  expect(screen.getByText(".agents/skills/project-check/SKILL.md")).toBeTruthy();
  const preview =
    '---\nname: project-check\ndescription: "Explain \\"targets\\": #1"\ndisable-model-invocation: true\n---\n\nCheck the project first.\n';
  expect(screen.getByLabelText("SKILL.md source").textContent).toBe(preview);
  expect(commands("skills_create_project")).toHaveLength(0);
  host.invoke.mockRejectedValueOnce("private error");
  fireEvent.click(action("Create skill"));
  expect((await screen.findByRole("alert")).textContent).toContain("name is unused");
  expect(screen.queryByText(/private error/)).toBeNull();
  expect(commands("skills_create_project")).toEqual([
    [
      "skills_create_project",
      {
        scope,
        folder: "/project",
        request: {
          name: "project-check",
          description,
          instructions,
          destination: "agents",
          preview,
        },
      },
    ],
  ]);
  fireEvent.click(action("Back"));
  expect(screen.getByDisplayValue(instructions)).toBeTruthy();
  fireEvent.click(action("Review SKILL.md"));
  host.invoke.mockResolvedValueOnce(undefined);
  fireEvent.click(action("Create skill"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(commands("skills_discover")).toHaveLength(12);
  expect(new Set(host.invoke.mock.calls.map(([cmd]) => cmd))).toEqual(
    new Set(["skills_discover", "skills_create_project"]),
  );
});
