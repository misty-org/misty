import { invoke } from "@/shared/platform/native_invoke";
import type {
  BiometricAvailability,
  BotSiteStatus,
  BotWatchFrame,
  DeviceKeysSummary,
  SignedRecordOutput,
} from "@/shared/lib/agent_control_port";

export type {
  BiometricAvailability,
  BotSiteStatus,
  BotWatchFrame,
  DeviceKeysSummary,
  SignedRecordOutput,
};

export function checkBiometricAvailability(): Promise<BiometricAvailability> {
  return invoke<BiometricAvailability>("agent_control_biometric_status");
}

export function readLocalDeviceKeys(accountId: string): Promise<DeviceKeysSummary> {
  return invoke<DeviceKeysSummary>("agent_control_device_keys", { accountId });
}

export function signDeviceRecordWithBiometrics(params: {
  accountId: string;
  domain: string;
  payloadJson: string;
  version: number;
  reason: string;
  requireBiometric: boolean;
}): Promise<SignedRecordOutput> {
  return invoke<SignedRecordOutput>("agent_control_sign_record", params);
}

export function recordLocalDeviceRevocation(params: {
  accountId: string;
  deviceId: string;
}): Promise<void> {
  return invoke<void>("agent_control_revoke_device_local", params);
}

export function stopAllBotsLocal(accountId: string): Promise<{ stoppedRuns: number }> {
  return invoke<{ stoppedRuns: number }>("agent_control_stop_all_bots", { accountId });
}

export function listBotSitesLocal(params: {
  accountId: string;
  botId: string;
}): Promise<BotSiteStatus[]> {
  return invoke<BotSiteStatus[]>("bot_browser_sites_list", params);
}

export function openBotSiteSignIn(params: {
  accountId: string;
  botId: string;
  origin: string;
}): Promise<{ tabId: string }> {
  return invoke<{ tabId: string }>("bot_browser_open_signin", params);
}

/** Closes the page the owner signed in on and lets the Bot go on. Its password is never seen. */
export function finishBotSiteSignIn(params: {
  accountId: string;
  botId: string;
  tabId: string;
  done: boolean;
}): Promise<void> {
  return invoke<void>("bot_browser_finish_signin", params);
}

export function clearBotSiteSignIn(params: {
  accountId: string;
  botId: string;
  origin: string;
}): Promise<void> {
  return invoke<void>("bot_browser_clear_signin", params);
}

export function setBotSiteClickAllowed(params: {
  accountId: string;
  botId: string;
  origin: string;
  clickAllowed: boolean;
}): Promise<void> {
  return invoke<void>("bot_browser_set_click_allowed", params);
}

export function captureBotWatchFrame(params: {
  accountId: string;
  botId: string;
}): Promise<BotWatchFrame | null> {
  return invoke<BotWatchFrame | null>("bot_browser_watch_frame", params);
}

export function takeOverBotBrowser(params: {
  accountId: string;
  botId: string;
  paused: boolean;
}): Promise<void> {
  return invoke<void>("bot_browser_take_over", params);
}
