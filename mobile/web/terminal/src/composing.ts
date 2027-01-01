/** What to type at the end of a text to make it another: a delete for each letter that goes, then the new ones. */
export function retyped(before: string, now: string) {
  const old = [...before];
  const next = [...now];
  let same = 0;
  while (same < old.length && old[same] === next[same]) same++;
  return "\x7f".repeat(old.length - same) + next.slice(same).join("").replace(/\r?\n/g, "\r");
}

const modifiers = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock"]);

/**
 * Android's keyboards hold a word back until it is finished, and the terminal waits for that. A shell needs every
 * letter at once, so this sends each change to the word as it is made. `type` says when the word has to start over.
 */
export function sendWhileComposing(host: HTMLElement, type: (data: string) => boolean) {
  let before = "";
  const startOver = (field: HTMLTextAreaElement) => {
    before = "";
    if (field.value) field.value = "";
  };
  const hear = (name: string, heard: (event: Event, field: HTMLTextAreaElement) => void) =>
    host.addEventListener(
      name,
      (event) => event.target instanceof HTMLTextAreaElement && heard(event, event.target),
      { capture: true },
    );

  for (const name of ["compositionstart", "compositionupdate", "compositionend"])
    hear(name, (event) => event.stopImmediatePropagation());
  hear("keydown", (event, field) => {
    const { key, keyCode } = event as KeyboardEvent;
    // The keyboard only says here that some key was pressed. What it did follows as a change to the text.
    if (keyCode === 229) event.stopImmediatePropagation();
    else if (!modifiers.has(key)) startOver(field);
  });
  hear("beforeinput", (_, field) => (before = field.value));
  hear("input", (event, field) => {
    event.stopImmediatePropagation();
    const data = retyped(before, field.value);
    before = field.value;
    if ((data && type(data)) || !(event as InputEvent).isComposing) startOver(field);
  });
}
