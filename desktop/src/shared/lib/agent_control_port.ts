import { createPort } from "./seams";

export type BiometricAvailability = {
  available: boolean;
  platform: string;
  can_raise_bot_powers: boolean;
  reason: string;
};

export type SignedRecordOutput = {
  signature: string;
  signer_device_id: string;
  signer_jkt: string;
  issued_at: number;
};

export type DeviceKeysSummary = {
  device_id: string;
  user_present_jkt: string;
  user_present_jwk: Record<string, unknown>;
  background_jkt: string;
  background_jwk: Record<string, unknown>;
};

export type BotSiteStatus = {
  origin: string;
  mode: "my_sites" | "open_web";
  status: "signed_in" | "needs_you" | "never_signed_in";
  click_allowed: boolean;
  updated_at: number;
};

export type BotWatchFrame = {
  bot_id: string;
  tab_id: string;
  url: string;
  title: string;
  is_signin_page: boolean;
  png_base64: string;
  captured_at: number;
};

export interface AgentControlNative {
  checkBiometricAvailability: () => Promise<BiometricAvailability>;
  readLocalDeviceKeys: (accountId: string) => Promise<DeviceKeysSummary>;
  signDeviceRecordWithBiometrics: (params: {
    accountId: string;
    domain: string;
    payloadJson: string;
    version: number;
    reason: string;
    requireBiometric: boolean;
  }) => Promise<SignedRecordOutput>;
  recordLocalDeviceRevocation: (params: { accountId: string; deviceId: string }) => Promise<void>;
  stopAllBotsLocal: (accountId: string) => Promise<{ stopped_runs: number }>;
  listBotSitesLocal: (params: { accountId: string; botId: string }) => Promise<BotSiteStatus[]>;
  openBotSiteSignIn: (params: {
    accountId: string;
    botId: string;
    origin: string;
  }) => Promise<{ tab_id: string }>;
  clearBotSiteSignIn: (params: {
    accountId: string;
    botId: string;
    origin: string;
  }) => Promise<void>;
  setBotSiteClickAllowed: (params: {
    accountId: string;
    botId: string;
    origin: string;
    clickAllowed: boolean;
  }) => Promise<void>;
  captureBotWatchFrame: (params: {
    accountId: string;
    botId: string;
  }) => Promise<BotWatchFrame | null>;
  takeOverBotBrowser: (params: {
    accountId: string;
    botId: string;
    paused: boolean;
  }) => Promise<void>;
}

export const agentControlPort = createPort<AgentControlNative>("agentControl");

function requireDesktopAgentControl(): AgentControlNative {
  const impl = agentControlPort.maybe();
  if (!impl) {
    throw new Error("Desktop agent control is unavailable on this platform.");
  }
  return impl;
}

export function checkBiometricAvailability(): Promise<BiometricAvailability> {
  return requireDesktopAgentControl().checkBiometricAvailability();
}

export function readLocalDeviceKeys(accountId: string): Promise<DeviceKeysSummary> {
  return requireDesktopAgentControl().readLocalDeviceKeys(accountId);
}

export function signDeviceRecordWithBiometrics(params: {
  accountId: string;
  domain: string;
  payloadJson: string;
  version: number;
  reason: string;
  requireBiometric: boolean;
}): Promise<SignedRecordOutput> {
  return requireDesktopAgentControl().signDeviceRecordWithBiometrics(params);
}

export function recordLocalDeviceRevocation(params: {
  accountId: string;
  deviceId: string;
}): Promise<void> {
  return requireDesktopAgentControl().recordLocalDeviceRevocation(params);
}

export function stopAllBotsLocal(accountId: string): Promise<{ stopped_runs: number }> {
  return requireDesktopAgentControl().stopAllBotsLocal(accountId);
}
