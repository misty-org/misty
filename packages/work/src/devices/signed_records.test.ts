import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  DOMAIN_BOT_APPROVAL,
  DOMAIN_BOT_CARD,
  DOMAIN_DEVICE_CONFIRM,
  DOMAIN_DEVICE_REVOKE,
  automationScriptSignPayload,
  botApprovalSignPayload,
  botCardSignPayload,
  canonicalJson,
  computeAutomationScriptSha256,
  deviceConfirmSignPayload,
  deviceRevokeSignPayload,
} from "./signed_records";

describe("signed_records canonical JSON and 5 ES256 domains", () => {
  it("exports exact domain strings for all 5 signed record domains", () => {
    expect(DOMAIN_DEVICE_CONFIRM).toBe("misty.device.confirm.v1");
    expect(DOMAIN_DEVICE_REVOKE).toBe("misty.device.revoke.v1");
    expect(DOMAIN_BOT_CARD).toBe("misty.bot.card.v1");
    expect(DOMAIN_AUTOMATION_SCRIPT).toBe("misty.bot.automation.script.v1");
    expect(DOMAIN_BOT_APPROVAL).toBe("misty.bot.approval.v1");
  });

  it("canonicalJson recursively sorts keys, drops undefined values, preserves array order, and emits compact JSON", () => {
    const out = canonicalJson({
      z: 1,
      a: { d: true, b: null, c: undefined, a: "hi" },
      m: [{ y: 2, x: 1 }, "second", 3],
      dropMe: undefined,
    });
    expect(out).toBe('{"a":{"a":"hi","b":null,"d":true},"m":[{"x":1,"y":2},"second",3],"z":1}');
  });

  it("produces exact wire string for misty.bot.card.v1", () => {
    const card = {
      permission_mode: "ask",
      job: "Summarize PRs",
      sites: [{ origin: "https://github.com", label: "github.com" }],
      daily_minutes_limit: 60,
    };
    expect(botCardSignPayload("  bot_123  ", 3, card)).toBe(
      '{"bot_id":"bot_123","card":{"daily_minutes_limit":60,"job":"Summarize PRs","permission_mode":"ask","sites":[{"label":"github.com","origin":"https://github.com"}]},"card_version":3}',
    );
  });

  it("produces exact wire string for misty.device.confirm.v1 with and without background_jkt", () => {
    expect(
      deviceConfirmSignPayload({
        confirmationId: " dc_abc ",
        targetDeviceId: " dev_2 ",
        userPresentJkt: " jkt_up ",
        backgroundJkt: " jkt_bg ",
      }),
    ).toBe(
      '{"background_jkt":"jkt_bg","confirmation_id":"dc_abc","target_device_id":"dev_2","user_present_jkt":"jkt_up"}',
    );

    expect(
      deviceConfirmSignPayload({
        confirmationId: "dc_abc",
        targetDeviceId: "dev_2",
        userPresentJkt: "jkt_up",
      }),
    ).toBe(
      '{"background_jkt":"","confirmation_id":"dc_abc","target_device_id":"dev_2","user_present_jkt":"jkt_up"}',
    );
  });

  it("produces exact wire string for misty.device.revoke.v1", () => {
    expect(deviceRevokeSignPayload(" dev_old ")).toBe('{"target_device_id":"dev_old"}');
  });

  it("produces exact SHA-256 and wire string for misty.bot.automation.script.v1", async () => {
    const scriptText = "#!/usr/bin/env bash\necho hello";
    const tools = ["git", "curl"];
    const expectedSha = createHash("sha256").update(`${scriptText}\n["git","curl"]`).digest("hex");

    const actualSha = await computeAutomationScriptSha256(scriptText, tools);
    expect(actualSha).toBe(expectedSha);

    const emptyToolsSha = await computeAutomationScriptSha256("echo hi");
    expect(emptyToolsSha).toBe(createHash("sha256").update("echo hi\n[]").digest("hex"));

    expect(automationScriptSignPayload(`  ${actualSha.toUpperCase()}  `)).toBe(
      `{"script_sha256":"${expectedSha}"}`,
    );
  });

  it("produces exact wire string for misty.bot.approval.v1", () => {
    expect(botApprovalSignPayload(" bask_1 ", " allowed_once ")).toBe(
      '{"decision":"allowed_once","question_id":"bask_1"}',
    );
    expect(botApprovalSignPayload("bask_2", "refused")).toBe(
      '{"decision":"refused","question_id":"bask_2"}',
    );
  });
});
