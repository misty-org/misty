import { invoke } from "@shared/platform/nativeInvoke";

export type BiometricAvailability = {
  available: boolean;
  platform: string;
  canRaiseBotPowers: boolean;
  reason: string;
};

export type SignedRecordOutput = {
  signature: string;
  signerDeviceId: string;
  signerJkt: string;
  issuedAt: number;
};

export type DeviceKeysSummary = {
  deviceId: string;
  userPresentJkt: string;
  userPresentJwk: Record<string, unknown>;
  backgroundJkt: string;
  backgroundJwk: Record<string, unknown>;
};

export type BotSiteStatus = {
  origin: string;
  mode: "my_sites" | "open_web";
  status: "signed_in" | "needs_you" | "never_signed_in";
  clickAllowed: boolean;
  updatedAt: number;
};

export type BotWatchFrame = {
  botId: string;
  tabId: string;
  url: string;
  title: string;
  isSigninPage: boolean;
  pngBase64: string;
  capturedAt: number;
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
