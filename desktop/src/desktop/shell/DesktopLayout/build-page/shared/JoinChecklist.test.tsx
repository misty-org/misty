import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { JoinChecklist } from "./JoinChecklist";
import { testMember, testWorkspace } from "./shared.testFixtures";
import type { SharedWorkspaceHere } from "./sharedNative";
import type { Joining } from "./useJoining";

const engine = vi.hoisted(() => ({ state: "get" }));
vi.mock("@/features/agents", () => ({
  EngineNextStep: ({ state }: { state: string }) => <button>{`Next: ${state}`}</button>,
  useEngineReadiness: () => ({ view: {}, state: engine.state }),
}));
vi.mock("@/features/agents/engineCatalog", () => ({ engineDisplayName: () => "Claude Code" }));
const devices = vi.hoisted(() => ({ list: [] as object[], load: vi.fn() }));
vi.mock("@/features/account", () => ({
  computerDevicesOf: (list: object[]) => list,
  useRemoteDevicesStore: (select: (state: object) => unknown) =>
    select({ devices: devices.list, load: devices.load }),
}));
const readText = vi.hoisted(() => vi.fn());
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspaceFilesHelpers", () => ({
  readWorkspaceText: readText,
}));

const here = (
  setup: Partial<SharedWorkspaceHere["setup"]> = {},
  project: SharedWorkspaceHere["project"] = { ready: true, problem: null },
): SharedWorkspaceHere => ({
  workspaceId: "w",
  folder: project.ready ? "/shop" : null,
  project,
  setup: {
    ready: false,
    version: 1,
    steps: [{ argv: ["npm", "run", "build all"], done: false }],
    reviewFiles: ["package.json"],
    changedFiles: [],
    changed: false,
    running: false,
    fingerprint: "seen",
    ...setup,
  },
});
const joiningWith = (over: Partial<Joining> = {}): Joining => ({
  currentDeviceId: "mac",
  onThisComputer: true,
  here: undefined,
  agent: undefined,
  busy: undefined,
  problems: {},
  output: new Map(),
  checkAgain: vi.fn(async () => {}),
  pick: vi.fn(async () => {}),
  getProject: vi.fn(async () => {}),
  runSetup: vi.fn(async () => {}),
  stopSetup: vi.fn(),
  ...over,
});
const started = testMember({
  project_ready: false,
  setup_version: 0,
  agent_ready: false,
  ready: false,
});
const show = (workspace: SharedWorkspace, joining: Joining) =>
  render(<JoinChecklist account="ana" userId="ana" workspace={workspace} joining={joining} />);

beforeEach(() => {
  engine.state = "get";
  devices.load.mockReset().mockResolvedValue([]);
  devices.list = [
    { id: "mac", name: "MacBook", confirmed_at: "today" },
    { id: "desk", name: "Desk", confirmed_at: "today" },
  ];
  readText.mockReset().mockResolvedValue('{ "scripts": {} }');
});
afterEach(cleanup);

it("starts with picking a computer, and nothing can be done before that", () => {
  const joining = joiningWith({ onThisComputer: false });
  show(testWorkspace({ members: [] }), joining);
  expect(screen.getAllByRole("img", { name: "Still to do" })).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Get" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Use this one" }));
  expect(joining.pick).toHaveBeenCalledExactlyOnceWith("mac");
});

it("sends someone who picked another computer there", () => {
  const elsewhere = testMember({ ...started, device_id: "desk", device_name: "Desk" });
  show(testWorkspace({ members: [elsewhere] }), joiningWith({ onThisComputer: false }));
  expect(screen.getByText("Open Misty on Desk to finish the other steps there.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Get" })).toBeNull();
});

it("says why the project couldn't be fetched, and tries again", () => {
  const problem = "You can't push to this repository. Ask its owner for access.";
  const joining = joiningWith({ here: here({}, { ready: false, problem }) });
  show(testWorkspace({ members: [started] }), joining);
  expect(screen.getByText(problem)).toBeTruthy();
  expect(screen.getByRole("img", { name: "Didn’t work" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Run" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(joining.getProject).toHaveBeenCalledOnce();
});

it("shows the steps and the files they read, and runs exactly those", async () => {
  const joining = joiningWith({ here: here() });
  const { container } = show(testWorkspace({ members: [started] }), joining);
  expect(container.textContent).toContain('npm run "build all"');
  fireEvent.click(screen.getByRole("button", { name: "package.json" }));
  expect(await screen.findByText('{ "scripts": {} }')).toBeTruthy();
  expect(readText).toHaveBeenCalledWith({ account: "ana", root: "/shop" }, "package.json");
  fireEvent.click(screen.getByRole("button", { name: "Run" }));
  expect(joining.runSetup).toHaveBeenCalledExactlyOnceWith("seen");
});

it("asks again when what was approved changed", () => {
  const changed = here({ changed: true, changedFiles: ["package.json"] });
  show(testWorkspace({ members: [started] }), joiningWith({ here: changed }));
  expect(
    screen.getByText("They changed since you approved them, so look at them again."),
  ).toBeTruthy();
  expect(screen.getByRole("button", { name: "package.json (changed)" })).toBeTruthy();
});

it("shows what a step says while it runs, and can stop it", () => {
  const joining = joiningWith({
    here: here(),
    busy: "setup",
    output: new Map([[0, { state: "running", lines: ["added 12 packages"], exitCode: null }]]),
  });
  show(testWorkspace({ members: [started] }), joining);
  expect(screen.getByText("added 12 packages")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Run" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  expect(joining.stopSetup).toHaveBeenCalledOnce();
});

it("says that a step failed, and can run them again", () => {
  const joining = joiningWith({
    here: here(),
    output: new Map([[0, { state: "failed", lines: ["No such script"], exitCode: 1 }]]),
  });
  show(testWorkspace({ members: [started] }), joining);
  expect(screen.getByText("No such script")).toBeTruthy();
  expect(screen.getByRole("img", { name: "Failed with code 1" })).toBeTruthy();
  expect(screen.getByText(/A step failed/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Run" }));
  expect(joining.runSetup).toHaveBeenCalledExactlyOnceWith("seen");
});

it("says a project has no steps only once it is here", () => {
  const none = { steps: [], reviewFiles: [] };
  const view = show(
    testWorkspace({ members: [started] }),
    joiningWith({ here: here(none, { ready: false, problem: null }) }),
  );
  expect(screen.queryByText("This project has none.")).toBeNull();
  view.unmount();
  show(testWorkspace({ members: [started] }), joiningWith({ here: here(none) }));
  expect(screen.getByText("This project has none.")).toBeTruthy();
});

it("helps with an agent that isn't signed in, and looks again once it is", () => {
  engine.state = "sign-in";
  const agent = {
    engineId: "claude",
    name: "Claude Code",
    installed: true,
    signedIn: false,
    ready: false,
    version: "2",
    problem: "Claude Code isn't signed in.",
    setupHint: null,
  };
  const joining = joiningWith({ here: here(), agent });
  const workspace = testWorkspace({ members: [started] });
  const view = show(workspace, joining);
  expect(screen.getByText("Claude Code isn't signed in.")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Next: sign-in" })).toBeTruthy();
  expect(joining.checkAgain).not.toHaveBeenCalled();
  engine.state = "ready";
  view.rerender(
    <JoinChecklist account="ana" userId="ana" workspace={workspace} joining={{ ...joining }} />,
  );
  expect(joining.checkAgain).toHaveBeenCalledOnce();
});

it("has nothing left to do once everything is ready", () => {
  show(testWorkspace(), joiningWith({ here: here({ ready: true }) }));
  expect(screen.getAllByRole("img", { name: "Done" })).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Run" })).toBeNull();
});
