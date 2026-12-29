import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  automationScriptSignPayload,
  computeAutomationScriptSha256,
} from "@misty/work/devices/signed_records";
import { MemoryRouter, useLocation } from "react-router-dom";
import { TooltipProvider } from "@misty/ui";
import { useBotsStore } from "@/features/sessions";
import { makeBot } from "./bots.test_support";

const api = vi.hoisted(() => ({
  list: vi.fn(),
  save: vi.fn(),
  setEnabled: vi.fn(),
  approveScript: vi.fn(),
  trash: vi.fn(),
  restore: vi.fn(),
  runNow: vi.fn(),
  history: vi.fn(),
}));
const { sign, notify } = vi.hoisted(() => ({ sign: vi.fn(), notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify }));
vi.mock("@misty/work/bots/bot_automations_api", () => ({ createBotAutomationsApi: () => api }));
vi.mock("@/features/account", async (original) => ({
  ...(await original<object>()),
  useAuth: () => ({ user: { id: "me" } }),
}));
vi.mock("@/features/permissions", () => ({ AgentRulesButton: () => null }));
vi.mock("@/api/account_events", () => ({ subscribeAccountEvents: () => () => undefined }));
vi.mock("@/native/agent_control", () => ({ signDeviceRecordWithBiometrics: sign }));

const { AutomationsPage } = await import("./AutomationsPage");

const bot = makeBot({ card: { permission_mode: "bypass" } });
const automation = (more: Partial<BotAutomationRecord> = {}) =>
  ({
    id: "a1",
    bot_id: "b1",
    device_id: "mini",
    name: "Nightly check",
    cron_expr: "0 9 * * 1-5",
    timezone: "UTC",
    enabled: true,
    prompt: "Check the build",
    script_text: "",
    script_tools: [],
    script_sha256: "",
    script_approved_sha256: "",
    pending_script_text: "",
    pending_script_sha256: "",
    next_run_at: "2027-01-04T09:00:00Z",
    late_after: null,
    consecutive_failures: 0,
    revision: 2,
    deleted_at: null,
    created_at: "2026-12-20T00:00:00Z",
    ...more,
  }) as unknown as BotAutomationRecord;

function Page() {
  const { pathname, search } = useLocation();
  return <AutomationsPage route={pathname + search} />;
}
const show = (route = "/automations") =>
  render(
    <TooltipProvider>
      <MemoryRouter initialEntries={[route]}>
        <Page />
      </MemoryRouter>
    </TooltipProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  useBotsStore.setState({ account: "me", hydrated: true, botsById: { b1: bot } });
  sign.mockResolvedValue({ signature: "sig", signerDeviceId: "mini" });
  api.history.mockResolvedValue([]);
  api.setEnabled.mockImplementation(async (id: string, enabled: boolean) =>
    automation({ id, enabled }),
  );
});
afterEach(cleanup);

describe("Automations", () => {
  it("says to ask the Bot when there are none, and starts a new one paused", async () => {
    api.list.mockResolvedValue([]);
    api.save.mockImplementation(async (input: object) => automation({ ...input, id: "new" }));
    show();
    expect(await screen.findByText(/ask Scout for something/)).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "New automation" })[0]!);
    await waitFor(() =>
      expect(api.save).toHaveBeenCalledWith(
        expect.objectContaining({ bot_id: "b1", device_id: "mini", enabled: false }),
      ),
    );
  });

  it("shows what every Bot does, or only the one it was opened for", async () => {
    useBotsStore.setState({ botsById: { b1: bot, b2: makeBot({ botId: "b2", name: "Hawk" }) } });
    api.list.mockResolvedValue([
      automation(),
      automation({ id: "a2", bot_id: "b2", name: "Weekly digest" }),
    ]);
    const { unmount } = show();
    expect(await screen.findByText("Nightly check")).toBeTruthy();
    expect(screen.getByText("Weekly digest")).toBeTruthy();
    unmount();
    show("/automations?bot=b2");
    expect(await screen.findByText("Weekly digest")).toBeTruthy();
    expect(screen.queryByText("Nightly check")).toBeNull();
  });

  it("says so when they can’t be read, instead of looking empty", async () => {
    api.list.mockRejectedValue(new Error("No connection"));
    show();
    expect(await screen.findByText("Automations couldn’t load")).toBeTruthy();
    expect(screen.queryByText("Nothing scheduled")).toBeNull();
  });

  it("pauses with its switch", async () => {
    api.list.mockResolvedValue([automation()]);
    show();
    fireEvent.click(await screen.findByRole("switch", { name: "Run Nightly check" }));
    await waitFor(() => expect(api.setEnabled).toHaveBeenCalledWith("a1", false));
    expect(await screen.findByRole("region", { name: "Paused" })).toBeTruthy();
  });

  it("asks for the owner's finger before a changed script runs, in bypass too", async () => {
    const script = "echo fresh";
    api.list.mockResolvedValue([
      automation({ script_text: script, script_tools: ["git"], script_approved_sha256: "old" }),
    ]);
    api.approveScript.mockResolvedValue(automation());
    show("/automations?automation=a1");
    fireEvent.click(await screen.findByRole("button", { name: "Allow" }));
    const sha = await computeAutomationScriptSha256(script, ["git"]);
    await waitFor(() =>
      expect(sign).toHaveBeenCalledWith(
        expect.objectContaining({
          domain: DOMAIN_AUTOMATION_SCRIPT,
          payloadJson: automationScriptSignPayload(sha),
          requireBiometric: true,
        }),
      ),
    );
    expect(api.approveScript).toHaveBeenCalledWith("a1", {
      device_id: "mini",
      script_approval_sig: "sig",
    });
  });

  it("removes at once and can bring it back", async () => {
    api.list.mockResolvedValue([automation()]);
    api.trash.mockResolvedValue(undefined);
    api.restore.mockResolvedValue(automation());
    show("/automations?automation=a1");
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
    await waitFor(() => expect(notify).toHaveBeenCalled());
    expect(screen.queryAllByText("Nightly check")).toHaveLength(0);
    notify.mock.calls[0]![0].action.onSelect();
    expect((await screen.findAllByText("Nightly check")).length).toBeGreaterThan(0);
  });
});
