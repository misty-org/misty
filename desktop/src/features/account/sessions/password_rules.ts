const MIN_CHARS = 8;
const MAX_BYTES = 72;

const longEnough = (password: string) => [...password].length >= MIN_CHARS;
const hasLowercase = (password: string) => /\p{Lowercase}/u.test(password);
const hasSpecial = (password: string) => /[^\p{Alphabetic}\p{N}]/u.test(password);
const tooLong = (password: string) => new TextEncoder().encode(password).length > MAX_BYTES;

export function passwordProblem(password: string): string | null {
  if (!longEnough(password)) return "Use at least 8 characters.";
  if (tooLong(password)) return "Use 72 bytes or fewer.";
  if (!hasLowercase(password)) return "Include a lowercase letter.";
  if (!hasSpecial(password)) return "Include a special character.";
  return null;
}

export const passwordTooLong = (password: string) =>
  tooLong(password) ? "This is too long. Use 72 characters or fewer." : undefined;

export const passwordRules = (password: string) => [
  { label: "At least 8 characters", met: longEnough(password) },
  { label: "A lowercase letter", met: hasLowercase(password) },
  { label: "A special character", met: hasSpecial(password) },
];
