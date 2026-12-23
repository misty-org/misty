import type { OwnerMemoryItem, SpaceMemoryPublication } from "@misty/work/memory/memory_api";

// Invented memories. Delete this file when the real client lands.

const at = "2026-12-14T09:20:00.000Z";
const own = (id: string, title: string, body: string): OwnerMemoryItem => ({ id, server_id: "sample", owner_user_id: "me", visibility: "private", title, body, source_ref: "", created_at: at, updated_at: at, revision: 1 });
const shared = (id: string, space: string, title: string, body: string) =>
  ({ id, server_id: "sample", space_id: space, published_by: "ana", title, body, source_ref: "", created_at: at, updated_at: at, revision: 1 }) as SpaceMemoryPublication;

export const ownMemory = [
  own("mem-tests", "How I like tests", "Prefer one test that uses the feature the way a customer does over many small ones. Name it after what the customer sees."),
  own("mem-commits", "Commit messages", "Conventional Commits, present tense, no more than 60 characters in the first line."),
  own("mem-hours", "Working hours", "I work from 9 to 17 in Copenhagen. Don’t schedule releases on Fridays."),
];
export const spaceMemory = [
  shared("pub-launch", "harbor", "Winter launch", "The winter collection goes live on January 12 at 9:00. Prices are frozen from January 5."),
  shared("pub-currency", "harbor", "Money in code", "Amounts are whole cents and always carry their currency. Never store a price as a decimal number."),
];
