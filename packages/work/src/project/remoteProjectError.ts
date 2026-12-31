/**
 * Why another computer didn't do something. `code` is one of a few names both sides know, so that
 * nothing has to be guessed from the words.
 */
export class RemoteProjectError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "RemoteProjectError";
    this.code = code;
  }
}

const OFFLINE = "offline";

export class RemoteHostOfflineError extends RemoteProjectError {
  constructor(label: string) {
    super(OFFLINE, `${label} is offline. Your edits stay here until it’s back.`);
  }
}

/** Only for a computer that can't be reached, never for one that is slow or said no. */
export function isOfflineError(error: unknown): boolean {
  return error instanceof RemoteProjectError && error.code === OFFLINE;
}

const codeOf = (error: unknown) =>
  error && typeof error === "object" && "code" in error && typeof error.code === "string"
    ? error.code
    : "";

const said = (error: unknown) => (error instanceof Error ? error.message : String(error ?? ""));

/** The other computer says "this computer" and means itself. */
const named = (label: string, words: string) =>
  words.replaceAll("on this computer", () => `on ${label}`);

/** A failure of a request to one of the person's other computers, or to a server that it reaches. */
export function deviceError(label: string, error: unknown, server?: string): RemoteProjectError {
  if (error instanceof RemoteProjectError) return error;
  const code = codeOf(error);
  if (code === "unavailable") return new RemoteHostOfflineError(label);
  if (code === "ssh_offline") return new RemoteHostOfflineError(server || "The server");
  if (code === "remote_control_off")
    return new RemoteProjectError(code, `Turn on remote control in Misty on ${label}.`);
  if (code === "folder_not_open")
    return new RemoteProjectError(
      code,
      `${label} doesn’t let your other devices open this folder. Link it in Misty there first.`,
    );
  if (code === "unsupported")
    return new RemoteProjectError(code, `Update Misty on ${label} to do this.`);
  return new RemoteProjectError(code || "failed", named(label, said(error)));
}

/** The app starts an SSH failure with its code, such as `ssh_offline: `. */
export function sshError(remote: string, error: unknown): RemoteProjectError {
  if (error instanceof RemoteProjectError) return error;
  const [, code, why] = /^([a-z_]{3,40}): (.*)$/s.exec(said(error)) ?? [];
  if (code === "ssh_offline") return new RemoteHostOfflineError(remote);
  if (code === "folder_not_open")
    return new RemoteProjectError(
      code,
      `Misty isn’t allowed to use this folder on ${remote}. Choose it again to allow it.`,
    );
  return new RemoteProjectError(code ?? "failed", named(remote, why ?? said(error)));
}
