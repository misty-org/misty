import type { Chat, Message, Person, Space } from "./chat_types";

// Invented content for designing the screens. Delete this file when the real client lands.

const minute = 60_000;
const now = Date.now();
const ago = (minutes: number) => now - minutes * minute;
/** A clock time some days back. */
const on = (daysBack: number, hours: number, minutes: number) => {
  const date = new Date(now);
  date.setDate(date.getDate() - daysBack);
  return date.setHours(hours, minutes, 0, 0);
};

export const me = "me";

export const people: Person[] = [
  { id: me, name: "You", presence: "online" },
  { id: "ana", name: "Ana Ruiz", presence: "online", line: "Shipping checkout" },
  { id: "theo", name: "Theo Lind", presence: "dnd", line: "Heads down until 3" },
  { id: "priya", name: "Priya Shah", presence: "online" },
  { id: "marcus", name: "Marcus Webb", presence: "idle", line: "Back after lunch" },
  { id: "lena", name: "Lena Hoff", presence: "online", line: "Working from Lisbon" },
  { id: "sam", name: "Sam Okafor", presence: "offline" },
  { id: "noor", name: "Noor Haddad", presence: "offline", line: "On leave until Monday" },
  { id: "triage", name: "Triage", presence: "online", line: "Sorts new issues", ownerId: me },
  { id: "release", name: "Release notes", presence: "online", line: "Writes up what shipped", ownerId: me },
  { id: "scout", name: "Scout", presence: "working", line: "Watches the error logs", ownerId: "priya" },
];

const team = ["me", "ana", "theo", "priya", "marcus", "lena", "sam", "noor", "triage", "release", "scout"];
const club = ["me", "theo", "lena", "sam"];

export const spaces: Space[] = [
  { id: "harbor", name: "Harbor Goods", memberIds: team },
  { id: "trail", name: "Trail Club", memberIds: club },
];

/** `category` is where the server puts the channel. */
export const chats: (Chat & { category?: string })[] = [
  { id: "harbor:general", spaceId: "harbor", kind: "text", name: "general", category: "Text Channels", topic: "Anything the whole team should know", memberIds: team, unread: 0 },
  { id: "launch", spaceId: "harbor", kind: "text", name: "winter-launch", category: "Text Channels", topic: "Winter collection goes live January 12", memberIds: team, unread: 3 },
  { id: "design", spaceId: "harbor", kind: "text", name: "design", category: "Text Channels", memberIds: ["me", "ana", "lena", "noor"], unread: 0 },
  { id: "random", spaceId: "harbor", kind: "text", name: "random", category: "Text Channels", memberIds: team, unread: 1, muted: true },
  { id: "storefront", spaceId: "harbor", kind: "text", name: "storefront", category: "Engineering", topic: "The shop, checkout and everything a customer sees", memberIds: ["me", "ana", "theo", "priya", "triage", "release"], unread: 1 },
  { id: "orders", spaceId: "harbor", kind: "text", name: "orders-api", category: "Engineering", memberIds: ["me", "theo", "priya", "marcus", "triage", "scout"], unread: 0 },
  { id: "incidents", spaceId: "harbor", kind: "text", name: "incidents", category: "Engineering", memberIds: ["me", "theo", "priya", "marcus", "scout"], unread: 0 },
  { id: "lounge", spaceId: "harbor", kind: "voice", name: "Lounge", category: "Voice Channels", memberIds: team, unread: 0 },
  { id: "standup", spaceId: "harbor", kind: "voice", name: "Standup", category: "Voice Channels", memberIds: team, unread: 0 },
  { id: "dm-ana", spaceId: "harbor", kind: "direct", name: "", memberIds: ["me", "ana"], unread: 2 },
  { id: "dm-theo", spaceId: "harbor", kind: "direct", name: "", memberIds: ["me", "theo"], unread: 0 },
  { id: "dm-photos", spaceId: "harbor", kind: "group", name: "", memberIds: ["me", "lena", "noor"], unread: 0 },
  { id: "dm-marcus", spaceId: "harbor", kind: "direct", name: "", memberIds: ["me", "marcus"], unread: 0 },
  { id: "trail:general", spaceId: "trail", kind: "text", name: "general", category: "Text Channels", memberIds: club, unread: 0 },
  { id: "trail-routes", spaceId: "trail", kind: "text", name: "routes", category: "Text Channels", topic: "Where we're walking next", memberIds: club, unread: 1 },
  { id: "trail-carpool", spaceId: "trail", kind: "voice", name: "Carpool", category: "Voice Channels", memberIds: club, unread: 0 },
  { id: "trail-sam", spaceId: "trail", kind: "direct", name: "", memberIds: ["me", "sam"], unread: 0 },
];

export const messages: Message[] = [
  // #general
  { id: "g1", chatId: "harbor:general", authorId: "marcus", at: on(2, 9, 4), text: "Morning all. The new packing tables arrive Thursday, so the back room will be a mess until Friday." },
  { id: "g2", chatId: "harbor:general", authorId: "lena", at: on(2, 9, 11), text: "Noted, I'll shoot the product photos upstairs then", reactions: [{ emoji: "👍", by: ["marcus", "ana"] }] },
  { id: "g3", chatId: "harbor:general", authorId: "ana", at: on(1, 16, 20), text: "Checkout conversion is up 6% since the new address form went out 🎉", reactions: [{ emoji: "🎉", by: ["theo", "priya", "me", "lena"] }, { emoji: "🔥", by: ["marcus"] }], pinned: true },
  { id: "g4", chatId: "harbor:general", authorId: "theo", at: on(1, 16, 24), text: "That form was worth every argument we had about it" },
  { id: "g5", chatId: "harbor:general", authorId: "me", at: ago(95), text: "Reminder that Friday's demo is at 11, not 10. Priya goes first." },
  { id: "g6", chatId: "harbor:general", authorId: "priya", at: ago(92), text: "Ready when you are 👋" },

  // #winter-launch
  { id: "w1", chatId: "launch", authorId: "lena", at: on(1, 14, 2), text: "Final photos are in the shared folder. 48 products, two crops each.", attachments: [{ id: "a-crops", name: "Crop list.pdf", mime: "application/pdf", size: 184_320 }] },
  { id: "w2", chatId: "launch", authorId: "ana", at: on(1, 14, 9), text: "These look great. The wool blankets especially.", replyTo: "w1" },
  { id: "w3", chatId: "launch", authorId: "me", at: on(1, 14, 15), text: "Can we get the landing page on staging by Tuesday? I'd like a full week with it.", reactions: [{ emoji: "👍", by: ["ana"] }] },
  { id: "w4", chatId: "launch", authorId: "ana", at: ago(74), text: "Landing page is on staging: https://staging.harborgoods.example/winter\n\nStill missing the size guide. I'll have it in by tonight." },
  { id: "w5", chatId: "launch", authorId: "ana", at: ago(73), text: "Prices come from the API now, so nobody has to paste them in twice" },
  { id: "w6", chatId: "launch", authorId: "marcus", at: ago(41), text: "Stock counts are done. We're short on the grey throws, only 60 left until February.", reactions: [{ emoji: "👀", by: ["ana", "lena"] }] },
  { id: "w7", chatId: "launch", authorId: "lena", at: ago(18), text: "Then let's not lead with grey. I can swap the hero to the green one in ten minutes." },
  { id: "w8", chatId: "launch", authorId: "ana", at: ago(16), text: "@You happy with green as the hero?", replyTo: "w7" },
  { id: "w4a", chatId: "launch", authorId: "priya", at: ago(66), text: "Looks good on my phone. The filter bar jumps a little when it sticks.", threadOf: "w4" },
  { id: "w4b", chatId: "launch", authorId: "ana", at: ago(63), text: "Good catch, that's the header changing height. Fixing.", threadOf: "w4" },
  { id: "w4c", chatId: "launch", authorId: "lena", at: ago(50), text: "Could the first row be two big photos instead of four small ones?", threadOf: "w4" },
  { id: "w4d", chatId: "launch", authorId: "ana", at: ago(47), text: "Done, have another look", threadOf: "w4", reactions: [{ emoji: "❤️", by: ["lena"] }] },

  // #design
  { id: "d1", chatId: "design", authorId: "noor", at: on(4, 11, 30), text: "New icon set is ready. Same grid as before, slightly softer corners." },
  { id: "d2", chatId: "design", authorId: "lena", at: on(4, 11, 42), text: "Lovely. The cart finally looks like a cart 😄" },

  // #random
  { id: "r1", chatId: "random", authorId: "sam", at: on(1, 12, 15), text: "Someone left a very good sourdough in the kitchen. Someone else has now finished it." },

  // #storefront
  { id: "s1", chatId: "storefront", authorId: "priya", at: on(1, 10, 5), text: "A customer in Germany used a promo code and was charged no VAT. Order 20418." },
  { id: "s2", chatId: "storefront", authorId: "me", at: on(1, 10, 12), text: "@Triage is this the same as any open issue?" },
  { id: "s3", chatId: "storefront", authorId: "triage", at: on(1, 10, 13), text: "Yes. It matches **EU promo codes skip tax**, opened last week. I found 3 more orders with the same pattern:\n```\n20377  DE  WINTER10\n20391  FR  WINTER10\n20402  NL  HELLO5\n```\nI've added them to the issue and raised it to high priority.", reactions: [{ emoji: "🙏", by: ["priya"] }] },
  { id: "s4", chatId: "storefront", authorId: "theo", at: on(1, 10, 31), text: "`applyPromo` takes the discount off before it looks up the region. That's the bug." },
  { id: "s5", chatId: "storefront", authorId: "me", at: ago(130), text: "Claude is on it. PR coming today, with tests for DE, FR and NL.", reactions: [{ emoji: "🚀", by: ["theo", "priya"] }] },
  { id: "s6", chatId: "storefront", authorId: "ana", at: ago(27), text: "Can this go out before the launch code freeze on Friday?", replyTo: "s5" },
  { id: "s7", chatId: "storefront", authorId: "release", at: ago(12), text: "What shipped this week:\n\n**Fixed** EU orders with a promo code now include VAT.\n**New** The address form fills in the city from the postcode.\n**Faster** Product pages load about 30% sooner on phones.", draft: true },

  // #orders-api
  { id: "o1", chatId: "orders", authorId: "marcus", at: on(1, 15, 8), text: "The warehouse didn't get 4 orders this morning. Webhooks again?" },
  { id: "o2", chatId: "orders", authorId: "scout", at: on(1, 15, 10), text: "The warehouse endpoint timed out between 8:12 and 8:19. 4 deliveries failed and weren't retried." },
  { id: "o3", chatId: "orders", authorId: "me", at: on(1, 15, 14), text: "I'll add retries. I've sent those 4 again by hand.", reactions: [{ emoji: "🙌", by: ["marcus"] }] },

  // #incidents
  { id: "i1", chatId: "incidents", authorId: "scout", at: on(6, 2, 41), text: "Error rate on `orders-api` is back to normal after 9 minutes. The cause was a full disk on the primary.", pinned: true },
  { id: "i2", chatId: "incidents", authorId: "theo", at: on(6, 8, 30), text: "Disk alerts now go off at 80% instead of 95%." },

  // Direct Messages
  { id: "a1", chatId: "dm-ana", authorId: "me", at: on(1, 17, 40), text: "Nice work on the address form. That number is no joke." },
  { id: "a2", chatId: "dm-ana", authorId: "ana", at: on(1, 17, 52), text: "Thank you! Theo deserves half of it" },
  { id: "a3", chatId: "dm-ana", authorId: "ana", at: ago(9), text: "Do you have 15 minutes this afternoon? I want to walk through the size guide before I build it." },
  { id: "a4", chatId: "dm-ana", authorId: "ana", at: ago(8), text: "No rush, tomorrow works too 🙂" },
  { id: "t1", chatId: "dm-theo", authorId: "theo", at: on(1, 11, 2), text: "I left two comments on your webhook branch. Nothing big." },
  { id: "t2", chatId: "dm-theo", authorId: "me", at: on(1, 11, 20), text: "Both fixed. You were right about the backoff.", reactions: [{ emoji: "🫡", by: ["theo"] }] },
  { id: "p1", chatId: "dm-photos", authorId: "noor", at: on(3, 13, 0), text: "I'm away from tomorrow. The logo files are in the brand folder if you need them." },
  { id: "p2", chatId: "dm-photos", authorId: "lena", at: on(3, 13, 6), text: "Have a good break! We'll manage." },
  { id: "m1", chatId: "dm-marcus", authorId: "marcus", at: on(5, 9, 15), text: "Forklift training is booked for the 14th." },

  // Trail Club
  { id: "k1", chatId: "trail:general", authorId: "sam", at: on(3, 19, 12), text: "Six people for Sunday. That's a record for December." },
  { id: "k2", chatId: "trail:general", authorId: "theo", at: on(3, 19, 30), text: "👏👏" },
  { id: "k3", chatId: "trail-routes", authorId: "lena", at: on(2, 20, 5), text: "Two options for Sunday: the lake loop (11 km, flat) or the ridge (9 km, 600 m up)." },
  { id: "k4", chatId: "trail-routes", authorId: "sam", at: ago(150), text: "Ridge, if the ice is gone. I'll check the webcam on Saturday." },
  { id: "k5", chatId: "trail-sam", authorId: "sam", at: on(2, 21, 15), text: "Can I borrow your spare poles?" },
  { id: "k6", chatId: "trail-sam", authorId: "me", at: on(2, 21, 18), text: "Of course. I'll bring them Sunday." },
];

/** What the person's own Bots draft when they are mentioned. */
export const botReplies: Record<string, string> = {
  triage: "I checked the open issues. Two look related, and both are assigned to Theo. I can link this conversation to them.",
  release: "I've added this to the draft for Friday's release notes.",
};
