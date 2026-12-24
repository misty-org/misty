/** Why something failed, in words that can be shown. */
export const reasonOf = (reason: unknown) =>
  reason instanceof Error && reason.message ? reason.message : String(reason || "Something went wrong. Try again.");
