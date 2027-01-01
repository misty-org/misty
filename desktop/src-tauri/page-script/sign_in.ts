// Whether a page asks someone to sign in.
import { attr, every } from "./dom";
import { P } from "./page";

const SIGN_IN_PLACES = [
  [/(^|\.)accounts\.google\.com$/],
  [/(^|\.)login\.microsoftonline\.com$/],
  [/(^|\.)login\.live\.com$/],
  [/(^|\.)(appleid|idmsa)\.apple\.com$/],
  [/(^|\.)signin\.aws\.amazon\.com$/],
  [/(^|\.)okta\.com$/],
  [/(^|\.)auth0\.com$/],
  [/(^|\.)login\.yahoo\.com$/],
  [/(^|\.)id\.atlassian\.com$/],
  [/(^|\.)amazon\.[a-z.]+$/, /^\/ap\/(signin|mfa|cvf)/],
  [/(^|\.)github\.com$/, /^\/(login|session)\b/],
  [/(^|\.)linkedin\.com$/, /^\/(login|uas\/login|checkpoint)/],
];
const SIGN_IN_PATH =
  /\/(sign[-_]?in|log[-_]?in|signon|sso|session\/new|users\/sign_in|oauth2?\/authorize|auth\/(login|signin))\b/i;
const USER_FIELD = /^(user(name)?|login|email|e-mail|identifier|account|loginfmt)$/i;

/**
 * Whether the page asks someone to sign in: a password or one-time code field, or, on a known
 * sign-in address, the email-first step (Google, Microsoft, Apple and Amazon ask for the email
 * on one page and the password on the next). The person's saved sessions did not cover it.
 */
P.signIn = () => {
  const shown = every("input").filter((el) => !el.disabled && !P.hidden(el));
  const users = shown.filter((el) => {
    const auto = (attr(el, "autocomplete") || "").toLowerCase().split(/\s+/).pop();
    return (
      auto === "username" ||
      auto === "email" ||
      el.type === "email" ||
      USER_FIELD.test(attr(el, "name") || attr(el, "id") || "")
    );
  });
  const place = SIGN_IN_PLACES.some(
    ([host, path]) => host.test(location.hostname) && (!path || path.test(location.pathname)),
  );
  const secret = shown.some((el) => ["password", "one-time code"].includes(P.secret(el)));
  return {
    ok: true,
    signIn: secret || place || (users.length === 1 && SIGN_IN_PATH.test(location.pathname)),
  };
};
