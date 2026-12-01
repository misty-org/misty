import { describe, expect, it } from "vitest";
import type { RunStep } from "./activity_api";
import { describeSteps, fileLabel, offsetLabel, toolKey } from "./step_sentences";

let seq = 0;
const step = (tool: string, more: Partial<RunStep> = {}): RunStep => ({
  seq: (seq += 1),
  at: seq * 1000,
  tool,
  target: "",
  title: "",
  state: "completed",
  durationMs: 10,
  nested: false,
  picture: "",
  ...more,
});

describe("step sentences", () => {
  it("reads Misty's tools however an engine names them", () => {
    expect(toolKey("mcp__misty__browser_navigate")).toBe("browser.navigate");
    expect(toolKey("browser.fill_form")).toBe("browser.fill_form");
    expect(toolKey("Bash")).toBe("bash");
    expect(toolKey("mcp__misty__app_send")).toBe("app.send");
  });

  it("reads each engine's tools as the right kind of step, in a sentence", () => {
    const folder = "/Users/me/repo";
    const tools: [RunStep, string][] = [
      [step("Read", { target: "/Users/me/repo/src/app.ts" }), "read"],
      [step("Edit", { target: "/Users/me/repo/src/app.ts" }), "write"],
      [step("Bash"), "run"],
      [step("js"), "run"],
      [step("apply_patch"), "write"],
      [step("WebSearch"), "search"],
      [step("Task"), "delegate"],
      [step("TodoWrite"), "plan"],
      [step("mcp__misty__thread_post"), "write"],
      [step("mcp__misty__app_run"), "app"],
      [
        step("mcp__misty__browser_navigate", { target: "https://www.github.com/x", title: "" }),
        "open",
      ],
    ];
    const { steps } = describeSteps(
      tools.map(([tool]) => tool),
      { folder },
    );
    expect(steps.map((described) => described.verb)).toEqual(tools.map(([, verb]) => verb));
    for (const described of steps) {
      expect(described.sentence).not.toBe("");
      expect(described.sentence).not.toBe("Used a tool");
    }
    expect(steps[0]!.sentence).toContain("src/app.ts");
    expect(steps[1]!.sentence).toContain("src/app.ts");
    expect(steps[10]!.sentence).toContain("github.com");
  });

  it("keeps the page a browser step is on and folds checks and repeats into one step", () => {
    const { steps } = describeSteps([
      step("browser.navigate", { target: "https://flights.example.com", title: "Flights" }),
      step("browser.snapshot"),
      step("browser.act", { picture: "a.jpg" }),
      step("browser.snapshot", { picture: "b.jpg" }),
      step("browser.act"),
      step("browser.act"),
      step("browser.act", { state: "failed" }),
    ]);
    expect(steps.map((described) => [described.sentence, described.seqs.length])).toEqual([
      ["Opened Flights", 2],
      ["Clicked on Flights", 4],
      ["Clicked on Flights", 1],
    ]);
    expect(steps[1]!.picture).toBe("b.jpg");
    expect(steps[2]!.failed).toBe(true);
  });

  it("hides housekeeping unless asked, and counts it", () => {
    const steps = [step("Bash"), step("BashOutput"), step("mcp__misty__agent_wait")];
    expect(describeSteps(steps).steps).toHaveLength(1);
    expect(describeSteps(steps).hiddenCount).toBe(2);
    expect(
      describeSteps(steps, { includeHidden: true }).steps.map((described) => described.hidden),
    ).toEqual([false, true, true]);
  });

  it("names files and times briefly", () => {
    expect(fileLabel("/elsewhere/deep/name.md", "/Users/me/repo")).toBe("name.md");
    expect(fileLabel("src/a.ts")).toBe("src/a.ts");
    expect(offsetLabel(62_000, 0)).toBe("1:02");
    expect(offsetLabel(3_725_000, 0)).toBe("1:02:05");
  });
});
