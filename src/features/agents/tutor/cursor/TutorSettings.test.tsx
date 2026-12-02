import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  available: true,
  on: true as boolean | undefined,
  ready: true as boolean | undefined,
  agents: [] as { id: string; name: string }[],
  cursor: undefined as { id: string } | undefined,
  style: [] as string[],
  setOn: [] as boolean[],
  setAgent: [] as string[],
  forgot: 0,
  opened: [] as string[],
}));

vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({
    label,
    description,
    children,
  }: {
    label: string;
    description?: string;
    children?: ReactNode;
  }) => (
    <div role="group" aria-label={label}>
      <span>{label}</span>
      {description ? <span>{description}</span> : null}
      {children}
    </div>
  ),
  openSettings: (page: string) => host.opened.push(page),
}));
vi.mock("./companion_on", () => ({
  companionAvailable: () => host.available,
  useCompanionOn: () => host.on,
  setCompanionOn: vi.fn(async (on: boolean) => {
    host.setOn.push(on);
  }),
}));
vi.mock("./tutor_setup", () => ({
  useTutorSetup: () => ({ engine: "claude", ready: host.ready }),
}));
vi.mock("./cursor_agent", () => ({
  cursorAgents: (agents: unknown[]) => agents,
  useCursorAgent: () => host.cursor,
  setCursorAgent: vi.fn(async (id: string) => {
    host.setAgent.push(id);
  }),
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: (select: (state: { agents: unknown[] }) => unknown) =>
    select({ agents: host.agents }),
}));
vi.mock("./tutor_style", () => ({
  useTutorStyle: () => host.style,
  forgetTutorStyle: vi.fn(async () => {
    host.forgot++;
  }),
}));

import { useCompanionState } from "./companion_state";
import {
  TutorBehaviorSection,
  TutorSettings,
  TutorTalkingSection,
  TutorTourSection,
  tutorStatus,
} from "./TutorSettings";

const controls: unknown[] = [];
const mount = (node: ReactNode) => render(<TooltipProvider>{node}</TooltipProvider>);

beforeEach(() => {
  host.available = true;
  host.on = true;
  host.ready = true;
  host.agents = [];
  host.cursor = undefined;
  host.style = [];
  host.setOn = [];
  host.setAgent = [];
  host.forgot = 0;
  host.opened = [];
  controls.length = 0;
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
  useCompanionState.setState({
    presentation: {
      generation: 0,
      phase: "idle",
      visible: false,
      size: 100,
      enabled: true,
      mode: "auto",
      ask: false,
    },
    control: async (control) => {
      controls.push(control);
    },
  });
});
afterEach(cleanup);

describe("tutorStatus", () => {
  it("says what the cursor is doing", () => {
    const base = { ready: true, on: true, phase: "idle", talkKeys: "⌃ ⌥" };
    expect(tutorStatus({ ...base, ready: undefined })).toBe("");
    expect(tutorStatus({ ...base, ready: false })).toBe("Needs a default engine.");
    expect(tutorStatus({ ...base, on: false })).toBe("Off. Turn it on here or from the menu bar.");
    expect(tutorStatus({ ...base, phase: "listening" })).toBe("Listening");
    expect(tutorStatus({ ...base, phase: "responding" })).toBe("Talking");
    expect(tutorStatus(base)).toBe("Ready. Hold ⌃ ⌥ anywhere to talk.");
  });
});

describe("TutorSettings", () => {
  it("turns the cursor off and on", () => {
    mount(<TutorSettings />);
    expect(screen.getByText("Ready. Hold ⌃ ⌥ anywhere to talk.")).toBeTruthy();
    fireEvent.click(screen.getByRole("switch", { name: "Cursor" }));
    expect(host.setOn).toEqual([false]);
  });

  it("asks for a default engine first", () => {
    host.ready = false;
    mount(<TutorSettings />);
    expect(screen.queryByRole("switch", { name: "Cursor" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Pick an engine" }));
    expect(host.opened).toEqual(["models"]);
  });

  it("picks the agent on the cursor and forgets how it was asked to answer", () => {
    host.agents = [
      { id: "ada", name: "Ada" },
      { id: "alan", name: "Alan" },
    ];
    host.cursor = { id: "ada" };
    host.style = ["shorter", "with drawings"];
    mount(<TutorSettings />);
    expect(screen.getByRole("group", { name: "Agent on the cursor" })).toBeTruthy();
    expect(screen.getByText("shorter. with drawings")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Forget" }));
    expect(host.forgot).toBe(1);
  });

  it("says where the cursor runs when it can't here", () => {
    host.available = false;
    mount(<TutorSettings />);
    expect(screen.getByText("The cursor runs in Misty for macOS and Windows.")).toBeTruthy();
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

describe("TutorTalkingSection", () => {
  it("shows the talk keys and turns captions on", () => {
    mount(<TutorTalkingSection />);
    expect(screen.getByText("⌃ ⌥")).toBeTruthy();
    fireEvent.click(screen.getByRole("switch", { name: "Captions while it talks" }));
    expect(controls).toEqual([{ kind: "captions", captions: true }]);
  });

  it("names Windows' keys", () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
    mount(<TutorTalkingSection />);
    expect(screen.getByText("Ctrl + Alt")).toBeTruthy();
  });

  it("disables its controls until the companion is running", () => {
    useCompanionState.setState({ control: undefined });
    mount(<TutorTalkingSection />);
    expect(
      (screen.getByRole("switch", { name: "Captions while it talks" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
  });
});

describe("TutorTourSection", () => {
  it("starts the tour", () => {
    mount(<TutorTourSection />);
    fireEvent.click(screen.getByRole("button", { name: "Take the tour" }));
    expect(controls).toEqual([{ kind: "tour", start: true }]);
  });

  it("offers no tour while the cursor is off", () => {
    host.on = false;
    mount(<TutorTourSection />);
    expect(screen.queryByRole("button", { name: "Take the tour" })).toBeNull();
  });
});

describe("TutorBehaviorSection", () => {
  it("changes how the cursor behaves and looks", () => {
    useCompanionState.setState((state) => ({ presentation: { ...state.presentation, size: 150 } }));
    mount(<TutorBehaviorSection />);
    fireEvent.click(screen.getByRole("switch", { name: "Show at the cursor" }));
    fireEvent.click(screen.getByRole("switch", { name: "Teach mode" }));
    fireEvent.click(screen.getByRole("switch", { name: "Ask before taking control" }));
    fireEvent.click(screen.getByRole("radio", { name: "Blue" }));
    fireEvent.click(screen.getByRole("button", { name: "Reset size" }));
    expect(controls).toEqual([
      { kind: "sprite", sprite: false },
      { kind: "teach", teach: true },
      { kind: "ask", ask: true },
      { kind: "tint", tint: "blue" },
      { kind: "size", size: 100 },
    ]);
    expect(screen.getByText("150%")).toBeTruthy();
  });

  it("shows nothing where the cursor isn't available", () => {
    host.available = false;
    const view = mount(<TutorBehaviorSection />);
    expect(view.container.textContent).toBe("");
  });
});
