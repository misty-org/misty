import { pluginFetch } from "./api/phone_transport";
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

export interface PhoneAdapter {
  id: string;
  label: string;
  isConfigured(): Promise<boolean>;
  sendSms(input: { to: string; body: string }): Promise<{ sid: string; status: string }>;
  placeCall(input: { to: string; twimlUrl: string }): Promise<{ sid: string; status: string }>;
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

export function createTwilioByoAdapter(deps?: {
  fetchImpl?: typeof fetch;
  readCredentials?: () => Promise<TwilioByoCredentials | null>;
}): PhoneAdapter {
  const fetchImpl = deps?.fetchImpl ?? pluginFetch;
  const readCredentials = deps?.readCredentials ?? (async () => null);

  return {
    id: "twilio",
    label: "Twilio (BYO)",
    async isConfigured() {
      const creds = await readCredentials();
      if (creds) return true;
      try {
        const status = await getTwilioByoStatus();
        return status.connected;
      } catch {
        return false;
      }
    },
    async sendSms(input) {
      const creds = await readCredentials();
      if (!creds) {
        throw new Error("Twilio BYO credentials are not configured.");
      }
      if (!validateE164(input.to)) {
        throw new Error("Destination phone number must be in E.164 format.");
      }
      const body = input.body.trim();
      if (!body || body.length > 1600) {
        throw new Error("SMS body must be between 1 and 1600 characters.");
      }
      const form = new URLSearchParams({
        To: input.to.trim(),
        From: creds.fromNumber,
        Body: body,
      });
      const res = await fetchImpl(
        `https://api.twilio.com/2010-04-01/Accounts/${encodeURIComponent(creds.accountSid)}/Messages.json`,
        {
          method: "POST",
          headers: {
            Authorization: `Basic ${btoa(`${creds.accountSid}:${creds.authToken}`)}`,
            "Content-Type": "application/x-www-form-urlencoded",
          },
          body: form.toString(),
        },
      );
      if (!res.ok) {
        throw new Error(`Twilio SMS request failed with status ${res.status}.`);
      }
      const json = (await res.json()) as { sid?: string; status?: string };
      return { sid: json.sid ?? "", status: json.status ?? "queued" };
    },
    async placeCall(input) {
      const creds = await readCredentials();
      if (!creds) {
        throw new Error("Twilio BYO credentials are not configured.");
      }
      if (!validateE164(input.to)) {
        throw new Error("Destination phone number must be in E.164 format.");
      }
      let parsed: URL;
      try {
        parsed = new URL(input.twimlUrl);
      } catch {
        throw new Error("TwiML URL must be a valid HTTPS URL.");
      }
      if (parsed.protocol !== "https:") {
        throw new Error("TwiML URL must use HTTPS.");
      }
      const form = new URLSearchParams({
        To: input.to.trim(),
        From: creds.fromNumber,
        Url: parsed.toString(),
      });
      const res = await fetchImpl(
        `https://api.twilio.com/2010-04-01/Accounts/${encodeURIComponent(creds.accountSid)}/Calls.json`,
        {
          method: "POST",
          headers: {
            Authorization: `Basic ${btoa(`${creds.accountSid}:${creds.authToken}`)}`,
            "Content-Type": "application/x-www-form-urlencoded",
          },
          body: form.toString(),
        },
      );
      if (!res.ok) {
        throw new Error(`Twilio call request failed with status ${res.status}.`);
      }
      const json = (await res.json()) as { sid?: string; status?: string };
      return { sid: json.sid ?? "", status: json.status ?? "queued" };
    },
  };
}
