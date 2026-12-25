/** What was asked of a computer can't be done, and the person who asked should read why. */
export class Refused extends Error {
  /** What went wrong, for the app that asked. */
  readonly code: string;
  constructor(why: string, code = "failed") {
    super(why);
    this.code = code;
  }
}

/** The other computer answered no. A lost or slow connection isn't that: the work may have started there. */
export function refusedByHost(error: unknown): boolean {
  return error instanceof Refused && error.code !== "no_answer" && error.code !== "unavailable";
}
