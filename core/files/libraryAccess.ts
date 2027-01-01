/** A change of who can see something in the Library, as it is asked before it happens. */
interface AccessChange {
  title: string;
  notebook: boolean;
  /** Others will see it. Otherwise they lose it. */
  opens: boolean;
  /** The notebook it moves to, `null` when it moves out of one, left out when it stays. */
  to?: string | null;
  /** How many notes in a notebook this person keeps private. */
  kept: number;
  /** How many notes in a notebook someone else made. */
  theirs: number;
  space: string;
}

export interface AccessQuestion {
  title: string;
  body: string;
  confirm: string;
}

function titleOf({ title, opens, to }: AccessChange): string {
  if (to) return `Move "${title}" to ${to}?`;
  if (to === null) return `Move "${title}" out of its notebook?`;
  return opens ? `Share "${title}"?` : `Make "${title}" private?`;
}

function bodyOf({ notebook, opens, kept, theirs, space }: AccessChange): string {
  if (opens) {
    const stays = kept
      ? ` ${kept === 1 ? "The note" : `The ${kept} notes`} you made private ${kept === 1 ? "stays" : "stay"} private.`
      : "";
    return `Everyone in ${space} will be able to see and edit ${notebook ? "this notebook and its notes" : "this note"}.${stays}`;
  }
  const back = theirs
    ? ` ${theirs === 1 ? "The note someone else made" : `The ${theirs} notes others made`} in it ${theirs === 1 ? "goes" : "go"} back to their own Library.`
    : "";
  return `Only you will see ${notebook ? "this notebook" : "this note"}. Everyone else in ${space} loses access.${back}`;
}

export const askAccess = (change: AccessChange): AccessQuestion => ({
  title: titleOf(change),
  body: bodyOf(change),
  confirm: change.to !== undefined ? "Move" : change.opens ? "Share" : "Make private",
});
