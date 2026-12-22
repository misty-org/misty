import {
  disconnectByoProvider,
  getByoProviderStatus,
  setByoProviderToken,
  type OAuthKeyringStatus,
} from "./oauth_broker_client";

export interface TwilioByoCredentials {
  accountSid: string;
  authToken: string;
  fromNumber: string;
}

const E164_RE = /^\+[1-9]\d{6,14}$/;
const TWILIO_SID_RE = /^AC[a-fA-F0-9]{10,40}$/;

export function validateE164(phone: string): boolean {
  return E164_RE.test(phone.trim());
}

export async function saveTwilioByoCredentials(
  input: TwilioByoCredentials,
): Promise<OAuthKeyringStatus> {
  const accountSid = input.accountSid.trim();
  const authToken = input.authToken.trim();
  const fromNumber = input.fromNumber.trim();
  if (!TWILIO_SID_RE.test(accountSid)) {
    throw new Error("Twilio Account SID must start with AC followed by hex characters.");
  }
  if (!authToken) {
    throw new Error("Twilio Auth Token cannot be empty.");
  }
  if (!validateE164(fromNumber)) {
    throw new Error("From number must be in E.164 format (e.g. +15551234567).");
  }
  return setByoProviderToken("twilio", JSON.stringify({ accountSid, authToken, fromNumber }));
}

export function getTwilioByoStatus(): Promise<OAuthKeyringStatus> {
  return getByoProviderStatus("twilio");
}

export function disconnectTwilioByo(): Promise<void> {
  return disconnectByoProvider("twilio");
}
