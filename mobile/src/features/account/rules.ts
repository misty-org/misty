/** What the server accepts, checked here first so nobody waits to hear it. */

export const usernameOf = (text: string) => text.trim().toLowerCase();

export const usernameProblem = (text: string) =>
  /^[a-z0-9_]{3,30}$/.test(usernameOf(text)) ? undefined : "Use 3–30 letters, numbers or underscores.";

export const emailProblem = (text: string) =>
  /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(text.trim()) ? undefined : "Enter an email address, such as you@example.com.";

/** The server counts a password in bytes, so an accented letter or an emoji takes more than one. */
const bytesIn = (text: string) => encodeURIComponent(text).replace(/%[0-9A-F]{2}/g, "x").length;

export const passwordRules: readonly { label: string; met: (password: string) => boolean }[] = [
  { label: "At least 8 characters", met: (password) => password.length >= 8 && bytesIn(password) <= 72 },
  { label: "A lowercase letter", met: (password) => /\p{Ll}/u.test(password) },
  { label: "A special character", met: (password) => /[^\p{Alphabetic}\p{N}]/u.test(password) },
];
export const tooLong = (password: string) => (bytesIn(password) > 72 ? "This is too long. Use 72 characters or fewer." : undefined);
export const goodPassword = (password: string) => passwordRules.every((rule) => rule.met(password));

/** A server's address with its https://, or nothing if it isn't one. */
export function serverAddress(text: string) {
  const typed = text.trim().replace(/\/+$/, "");
  // A server being worked on runs on the same computer as the simulator.
  if (__DEV__ && /^(http:\/\/)?localhost:\d+$/i.test(typed)) return `http://${typed.replace(/^http:\/\//i, "")}`;
  const host = typed.replace(/^https:\/\//i, "");
  return /^[a-z0-9-]+(\.[a-z0-9-]+)+(:\d+)?$/i.test(host) ? `https://${host.toLowerCase()}` : undefined;
}

/** The token in an invite link, or one pasted by itself. */
export function inviteToken(text: string) {
  const typed = text.trim();
  const inLink = /\/invite\/([^/?#\s]+)/.exec(typed)?.[1];
  if (inLink) return decodeURIComponent(inLink);
  return /^[A-Za-z0-9_-]{16,}$/.test(typed) ? typed : undefined;
}

const codeLetters = "BCDFGHJKLMNPQRSTVWXZ";
/** A device code as it is shown, `XXXX-XXXX`, from however it is typed. */
export function deviceCode(text: string) {
  const letters = [...text.toUpperCase()].filter((letter) => codeLetters.includes(letter)).slice(0, 8).join("");
  return letters.length > 4 ? `${letters.slice(0, 4)}-${letters.slice(4)}` : letters;
}
/** The code a device shows to be confirmed with, `XXXX-XXXX`. It has other letters than a sign-in code, and digits. */
export function confirmationCode(text: string) {
  const typed = text.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 8);
  return typed.length > 4 ? `${typed.slice(0, 4)}-${typed.slice(4)}` : typed;
}
export const wholeDeviceCode = (code: string) => code.length === 9;
