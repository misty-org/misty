import { Linking } from "react-native";
import * as engine from "../../modules/session";
import type { GoogleTurn } from "./account_types";

// Google's sign-in, on its own page over the app. Misty's server hears from Google, and this phone asks the server until
// it has. The last page gives a code, so nobody else's phone can finish it: a link brings it here, or the person types it.

const lookAgainMs = 2500;
const field = (body: unknown, name: string) => (body && typeof body === "object" ? (body as Record<string, unknown>)[name] : undefined);

let bring: ((code: string) => void) | undefined;

/** Takes a code from the page or the person. False when it can't be one, or nobody waits for it. */
export function takeGoogleCode(typed: string): boolean {
  const code = typed.toUpperCase().replace(/[\s-]/g, "");
  if (!bring || !/^[A-HJKMNP-TV-Z2-9]{10}$/.test(code)) return false;
  bring(code);
  return true;
}

Linking.addEventListener("url", ({ url }) => {
  const code = /:\/\/auth\/google\/complete\?(?:.*&)?code=([^&#]+)/.exec(url)?.[1];
  if (code) takeGoogleCode(decodeURIComponent(code));
});

type Send = (path: string, options?: engine.Ask) => Promise<engine.Answer>;

/** The server's last word on it. With `prove` it is about the person who is signed in, and gives a proof instead. */
export async function googleSignIn(send: Send, refusal: (answer: engine.Answer) => Error, { signal, onAwaitingCode }: GoogleTurn, prove: boolean): Promise<engine.Answer> {
  // Signing in goes without anyone's session, also while one that ended is still on the screen.
  const whose = prove ? {} : { account: "" };
  const begun = await send("/auth/google", { ...whose, method: "POST", body: { reauthenticate: prove }, signal });
  if (begun.status >= 300) throw refusal(begun);
  const token = field(begun.body, "flow_token");
  const until = Date.now() + Math.min(Number(field(begun.body, "expires_in")) || 600, 600) * 1000;
  let code = "";
  let closed = false;
  let again: (() => void) | undefined;
  bring = (given) => {
    code = given;
    again?.();
  };
  const wait = () =>
    new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(timer);
        signal.removeEventListener("abort", done);
        resolve();
      };
      const timer = setTimeout(done, lookAgainMs);
      again = done;
      signal.addEventListener("abort", done);
    });
  let failed: unknown;
  void engine.openPage(String(field(begun.body, "url"))).then(
    () => {
      closed = true;
      again?.();
    },
    (cause: unknown) => {
      failed = cause;
      again?.();
    },
  );
  try {
    let asked = false;
    while (Date.now() < until) {
      if (failed) throw failed;
      if (signal.aborted) throw new engine.NoAnswer("aborted");
      const wasClosed = closed;
      const sent = code;
      const body = { flow_token: token, ...(sent ? { completion_code: sent } : {}) };
      // The page is in front, so a phone can lose its connection meanwhile. It is asked again.
      const answer = await send("/auth/google/complete", { ...whose, method: "POST", body, signal }).catch(() => undefined);
      const status = answer?.status === 202 ? field(answer.body, "status") : undefined;
      if (answer && !status) return answer;
      if (status === "confirm" && !asked) {
        asked = true;
        onAwaitingCode();
      }
      // They closed the page before Google was done with it.
      if (status === "pending" && wasClosed) throw new engine.NoAnswer("aborted");
      if (code === sent) await wait();
    }
    throw new Error("Google sign-in expired. Try again.");
  } finally {
    bring = undefined;
    engine.closePage();
  }
}
