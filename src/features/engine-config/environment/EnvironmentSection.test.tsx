import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const native = vi.hoisted(() => ({
  vars: [] as Array<{ name: string; secret: boolean; value: string | null }>,
  calls: [] as Array<[string, Record<string, unknown>]>,
  fail: {} as Record<string, string>,
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    if (native.fail[command]) throw new Error(native.fail[command]);
    if (command === "engine_env_list") return native.vars;
    if (command === "engine_env_set") {
      native.vars = [
        ...native.vars.filter((item) => item.name !== args.name),
        { name: args.name as string, secret: false, value: args.value as string },
      ];
      return native.vars;
    }
    if (command === "engine_env_remove") {
      native.vars = native.vars.filter((item) => item.name !== args.name);
      return native.vars;
    }
    return undefined;
  }),
}));

import { EnvironmentSection } from "./EnvironmentSection";
import { clearCachedResources } from "@/api/cache/cached_resource";

const sent = (command: string) => native.calls.filter(([name]) => name === command);

function show() {
  return render(
    <TooltipProvider>
      <EnvironmentSection />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  clearCachedResources();
  native.calls.length = 0;
  native.fail = {};
  native.vars = [
    { name: "HTTPS_PROXY", secret: false, value: "http://proxy" },
    { name: "ANTHROPIC_API_KEY", secret: true, value: null },
  ];
});

afterEach(cleanup);

describe("an engine's environment variables", () => {
  it("lists the engine's variables, a secret one only as saved in the keychain", async () => {
    show();
    expect(await screen.findByRole("textbox", { name: "HTTPS_PROXY value" })).toBeTruthy();
    expect(screen.getByText("ANTHROPIC_API_KEY")).toBeTruthy();
    expect(screen.getByText("Saved in keychain")).toBeTruthy();
    expect(sent("engine_env_list")[0]![1]).toEqual({ engine: "claude" });
  });

  it("saves a changed value when the field is left", async () => {
    show();
    const field = await screen.findByRole("textbox", { name: "HTTPS_PROXY value" });
    fireEvent.blur(field);
    expect(sent("engine_env_set")).toHaveLength(0);
    fireEvent.change(field, { target: { value: "http://other" } });
    fireEvent.keyDown(field, { key: "Enter" });
    await waitFor(() =>
      expect(sent("engine_env_set")[0]![1]).toMatchObject({
        engine: "claude",
        name: "HTTPS_PROXY",
        value: "http://other",
      }),
    );
  });

  it("shows why a value wasn't saved under its field", async () => {
    native.fail.engine_env_set = "Name is reserved";
    show();
    const field = await screen.findByRole("textbox", { name: "HTTPS_PROXY value" });
    fireEvent.change(field, { target: { value: "x" } });
    fireEvent.blur(field);
    expect(await screen.findByText("Name is reserved")).toBeTruthy();
  });

  it("removes a variable only after asking", async () => {
    show();
    const menu = await screen.findByRole("button", { name: "HTTPS_PROXY actions" });
    fireEvent.pointerDown(menu, { button: 0, pointerType: "mouse" });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove" }));
    const ask = await screen.findByRole("alertdialog");
    expect(within(ask).getByText("Remove HTTPS_PROXY?")).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(screen.queryByRole("textbox", { name: "HTTPS_PROXY value" })).toBeNull(),
    );
    expect(sent("engine_env_remove")[0]![1]).toEqual({ engine: "claude", name: "HTTPS_PROXY" });
  });

  it("says when the variables couldn't be read", async () => {
    native.fail.engine_env_list = "Config folder missing";
    show();
    expect(await screen.findByText("Config folder missing")).toBeTruthy();
  });
});
