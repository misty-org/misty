/** A place agents may remember from, unless someone turns that off. */
export type MemoryPlaceKind = "channel" | "team" | "page";

export interface MemoryPlace {
  kind: MemoryPlaceKind;
  id: string;
  name: string;
  remember: boolean;
  can_change: boolean;
}
