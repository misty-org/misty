import { portraitOf, portraits } from "@misty/work/people/portraits";

export const personPortraits = portraits.map(
  (svg) => `data:image/svg+xml,${encodeURIComponent(svg)}`,
);

export function personPortrait(userId: string, slot?: number | null): string | null {
  return userId ? (personPortraits[portraitOf(userId, slot)] ?? null) : null;
}
