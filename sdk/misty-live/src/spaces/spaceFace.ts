const tones = ["blue", "teal", "violet", "orange", "pink", "green", "amber", "red"] as const;
export type SpaceTone = (typeof tones)[number];

/** The color a Space without a picture always has. */
export function spaceTone(id: string): SpaceTone {
  let hash = 0;
  for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return tones[hash % tones.length]!;
}

/** Up to two letters of a Space's name, for one without a picture. */
export function spaceInitials(name: string): string {
  const words = name
    .trim()
    .replace(/['’]s\b/gi, "")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "S";
  if (words.length === 1) return words[0]!.slice(0, 2).toUpperCase();
  return `${words[0]![0] ?? ""}${words[words.length - 1]![0] ?? ""}`.toUpperCase();
}
