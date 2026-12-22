import type { ItemTone } from "@misty/ui";

const WORKSPACE_DOT_TONES: readonly ItemTone[] = [
  "blue",
  "green",
  "amber",
  "violet",
  "pink",
  "teal",
  "orange",
  "sand",
];

function workspaceTone(key: string): ItemTone {
  let hash = 0;
  for (let i = 0; i < key.length; i += 1) {
    hash = (hash * 31 + key.charCodeAt(i)) >>> 0;
  }
  return WORKSPACE_DOT_TONES[hash % WORKSPACE_DOT_TONES.length]!;
}

export function WorkspaceDot({ seed }: { seed: string }) {
  const tone = workspaceTone(seed);
  return (
    <span
      aria-hidden="true"
      className="size-2.5 shrink-0 rounded-[3px]"
      style={{ backgroundColor: `var(--color-tone-${tone})` }}
    />
  );
}
