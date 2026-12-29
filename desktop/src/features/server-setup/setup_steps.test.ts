import { describe, expect, it } from "vitest";
import {
  blankSetup,
  finishStep,
  reachableServer,
  resumeSetup,
  setupPlace,
  stepBefore,
  unfinishedSetup,
  type SetupProgress,
} from "./setup_steps";

const installed: SetupProgress = {
  address: "root@203.0.113.5",
  hostname: "misty.example.com",
  ownerEmail: "",
  step: "calls",
  done: ["start", "server", "domain", "cloudflare", "install"],
  version: "1.4.0",
};

describe("the server checklist", () => {
  it("goes through the steps in order", () => {
    let progress = blankSetup();
    expect(setupPlace(progress)).toBe("Step 1 of 8");
    progress = finishStep(progress, "start");
    progress = finishStep(progress, "server", { address: "root@203.0.113.5" });
    expect(progress).toMatchObject({
      address: "root@203.0.113.5",
      step: "domain",
      done: ["start", "server"],
    });
    expect(stepBefore("start")).toBeUndefined();
  });

  it("keeps later steps checked when nothing changed", () => {
    const again = finishStep(installed, "domain", { hostname: "misty.example.com" });
    expect(again.done).toEqual(installed.done);
  });

  it("opens the later steps again for another address", () => {
    const moved = finishStep(installed, "domain", { hostname: "chat.example.com" });
    expect(moved.done).toEqual(["start", "server", "domain"]);
  });

  it("keeps the domain checked when only the server changed", () => {
    const moved = finishStep(installed, "server", { address: "root@203.0.113.9" });
    expect(moved.done).toEqual(["start", "server", "domain"]);
  });

  it("asks for the token again when a setup was left before the install", () => {
    const left: SetupProgress = {
      ...installed,
      step: "install",
      done: ["start", "server", "domain", "cloudflare"],
    };
    expect(resumeSetup(left).step).toBe("cloudflare");
    expect(resumeSetup({ ...left, done: installed.done }).step).toBe("install");
  });

  it("knows a setup that was left from one that is finished", () => {
    const finished: SetupProgress = { ...installed, done: [...installed.done, "owner"] };
    expect(unfinishedSetup([finished, installed])).toBe(installed);
    expect(unfinishedSetup([finished])).toBeUndefined();
  });

  it("reaches a server only once Misty is installed on it", () => {
    expect(reachableServer([installed], "misty.example.com")).toBe(installed);
    expect(reachableServer([installed], "other.example.com")).toBeUndefined();
    expect(
      reachableServer([{ ...installed, done: ["start", "server"] }], "misty.example.com"),
    ).toBeUndefined();
  });
});
