export const usernameOf = (text: string) => text.trim().toLowerCase();

export const usernameProblem = (text: string) =>
  /^[a-z0-9_]{3,30}$/.test(usernameOf(text))
    ? undefined
    : "Use 3–30 letters, numbers or underscores.";

export const emailProblem = (text: string) =>
  /^[^\s@]+@[^\s@]+$/.test(text.trim())
    ? undefined
    : "Enter an email address, such as you@example.com.";
