// A sign-in code has only consonants. The code that confirms a device has these too, but no I, O, 0 or 1.
const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const codeLength = 8;

export const deviceCodePlaceholder = "XXXX-XXXX";

function letters(value: string): string {
  return [...value.toUpperCase()]
    .filter((letter) => alphabet.includes(letter))
    .join("")
    .slice(0, codeLength);
}

export function formatDeviceCode(value: string): string {
  const typed = letters(value);
  return typed.length > codeLength / 2
    ? `${typed.slice(0, codeLength / 2)}-${typed.slice(codeLength / 2)}`
    : typed;
}

export function isDeviceCode(value: string): boolean {
  return letters(value).length === codeLength && formatDeviceCode(value) === value;
}

// A link may fill in one Misty sign-in code. Never accept a host, pairing
// credential, environment, decision or second code from a link. A code that
// confirms a device is only ever typed by the person who reads it there.
const linkedCode = /^[bcdfghjklmnpqrstvwxz]{4}[- ]?[bcdfghjklmnpqrstvwxz]{4}$/i;

export function deviceCodeFromLink(url: URL): string | null {
  if (url.hash || url.username || url.password || url.port) return null;
  if (!url.search) return "";
  const values = Array.from(url.searchParams);
  const code = url.searchParams.get("code") ?? "";
  if (values.length !== 1 || !linkedCode.test(code)) return null;
  const formatted = formatDeviceCode(code);
  return isDeviceCode(formatted) ? formatted : null;
}
