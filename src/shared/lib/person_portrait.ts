const images = import.meta.glob<string>("../assets/portraits/*.svg", {
  eager: true,
  import: "default",
  query: "?url",
});

export const personPortraits = Array.from({ length: 64 }, (_, slot) => {
  const name = ["maya", "leo", "sam", "nora"][slot] ?? String(slot + 1).padStart(2, "0");
  return images[`../assets/portraits/${name}.svg`];
});

export function personPortrait(userId: string, slot?: number | null): string | null {
  if (!userId) return null;
  if (slot != null && Number.isInteger(slot) && personPortraits[slot]) return personPortraits[slot];
  let hash = 2166136261;
  for (const part of userId) hash = Math.imul(hash ^ part.charCodeAt(0), 16777619);
  return personPortraits[(hash >>> 0) % personPortraits.length] ?? null;
}
