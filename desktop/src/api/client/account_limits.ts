import { accountLimitMessages } from "@misty/work/account/account_limit_messages";
import { create } from "zustand";

export {
  accountClosingMessage,
  accountLimitMessages,
} from "@misty/work/account/account_limit_messages";

export function accountLimitMessage(code: string | null | undefined): string | null {
  return code ? (accountLimitMessages[code] ?? null) : null;
}

export const useAccountSuspension = create<{ suspended: boolean }>(() => ({ suspended: false }));

export const useAccountClosing = create<{ deleteAt: string | null }>(() => ({ deleteAt: null }));

export const useAccountNotSetUp = create<{ notSetUp: boolean; hasDevices: boolean }>(() => ({
  notSetUp: false,
  hasDevices: false,
}));

function noteClosing(deleteAt: unknown): void {
  const value = typeof deleteAt === "string" && deleteAt ? deleteAt : null;
  if (useAccountClosing.getState().deleteAt !== value)
    useAccountClosing.setState({ deleteAt: value });
}

const signedInPaths = /\/(?:me|login|register|setup-keys\/redeem|auth\/google\/complete)$/;

function requestPath(input: RequestInfo | URL): string {
  const raw = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
  try {
    return new URL(raw).pathname.replace(/\/+$/, "");
  } catch {
    return "";
  }
}

function readJson(response: Response): Promise<Record<string, unknown> | null> {
  let copy: Response;
  try {
    copy = response.clone();
  } catch {
    return Promise.resolve(null);
  }
  return copy
    .text()
    .then((text) => {
      const value: unknown = JSON.parse(text);
      return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
    })
    .catch(() => null);
}

export function noteAccountResponse(input: RequestInfo | URL, response: Response): void {
  const path = requestPath(input);
  if (response.status === 403) {
    void readJson(response).then((body) => {
      if (body?.code === "account_suspended") useAccountSuspension.setState({ suspended: true });
      if (body?.code === "account_closing") noteClosing(body.delete_at);
    });
    return;
  }
  if (!response.ok) return;
  if (useAccountSuspension.getState().suspended && signedInPaths.test(path))
    useAccountSuspension.setState({ suspended: false });
  if (/\/me$/.test(path))
    void readJson(response).then((body) => {
      if (!body) return;
      noteClosing(body.delete_at);
      useAccountNotSetUp.setState({
        notSetUp: body.devices_allowed === false,
        hasDevices: body.devices_allowed === true,
      });
    });
}
