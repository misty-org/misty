import { addDays, dayString } from "@misty/ui-native";
import type { Label, Project, Task, TaskComment, TaskEvent, TaskRelation } from "./task_types";

// Invented content for designing the screens. Delete this file when the real client lands.

const day = (from: number) => dayString(addDays(new Date(), from));
const ago = (hours: number) => Date.now() - hours * 3_600_000;

export const projects: Project[] = [
  { id: "sto", spaceId: "harbor", name: "Storefront", key: "STO" },
  { id: "ord", spaceId: "harbor", name: "Orders API", key: "ORD" },
  { id: "win", spaceId: "harbor", name: "Winter launch", key: "WIN" },
  { id: "rdg", spaceId: "trail", name: "Ridge walk", key: "RDG" },
];

export const labels: Label[] = [
  { id: "bug", spaceId: "harbor", name: "Bug", color: 6 },
  { id: "design", spaceId: "harbor", name: "Design", color: 3 },
  { id: "content", spaceId: "harbor", name: "Content", color: 5 },
  { id: "speed", spaceId: "harbor", name: "Performance", color: 4 },
  { id: "a11y", spaceId: "harbor", name: "Accessibility", color: 2 },
  { id: "gear", spaceId: "trail", name: "Gear", color: 7 },
];

export const tasks: Task[] = [
  {
    id: "sto-41", projectId: "sto", number: 41, status: "in_review", priority: "high", assigneeId: "me", labelIds: ["bug"], dueOn: day(1),
    title: "EU promo codes skip tax",
    description: "Orders in the EU that use a promo code are charged no VAT. `applyPromo` takes the discount off before it looks up the region.\n\nFour orders so far: 20377, 20391, 20402 and 20418.\n\n- [x] Work out the region first\n- [x] Tests for Germany, France and the Netherlands\n- [ ] Refund or correct the four orders\n- [ ] Tell Priya once it's live",
  },
  {
    id: "sto-44", projectId: "sto", number: 44, status: "todo", priority: "high", assigneeId: "me", labelIds: ["a11y", "content"], dueOn: day(-1),
    title: "Write alt text for the new product photos",
    description: "48 products, two photos each. Say what's in the picture, not how it makes you feel.",
  },
  {
    id: "win-12", projectId: "win", number: 12, status: "todo", priority: "medium", assigneeId: "me", labelIds: ["design"], dueOn: day(0),
    title: "Approve the green blanket as the hero",
    description: "We only have 60 grey throws until February, so Lena wants to lead with green instead.",
  },
  {
    id: "sto-38", projectId: "sto", number: 38, status: "todo", priority: "low", assigneeId: "me", labelIds: [], dueOn: day(5),
    title: "Update dependencies",
    description: "One at a time, running the tests after each. 6 of 14 are done.",
  },
  {
    id: "rdg-2", projectId: "rdg", number: 2, status: "todo", priority: "none", assigneeId: "me", labelIds: ["gear"], dueOn: day(4),
    title: "Pack the spare poles for Sam", description: "",
  },
  {
    id: "ord-17", projectId: "ord", number: 17, status: "in_progress", priority: "urgent", assigneeId: "me", labelIds: ["bug"], dueOn: day(0),
    title: "Retry failed webhook deliveries",
    description: "The warehouse endpoint timed out for seven minutes and four orders never arrived.\n\n- [x] Retry with backoff, starting at 30 seconds\n- [x] Give up after 24 hours\n- [ ] Check it against a real queue",
  },
  {
    id: "win-7", projectId: "win", number: 7, status: "in_progress", priority: "high", assigneeId: "ana", labelIds: ["design"], startOn: day(-6), dueOn: day(3),
    title: "Build the winter landing page",
    description: "Goes live with the collection on January 12. It's on staging: https://staging.harborgoods.example/winter",
  },
  {
    id: "win-8", projectId: "win", number: 8, status: "in_progress", priority: "medium", assigneeId: "ana", labelIds: ["content"], dueOn: day(1), parentId: "win-7",
    title: "Add the size guide", description: "",
  },
  { id: "win-10", projectId: "win", number: 10, status: "done", priority: "none", assigneeId: "ana", labelIds: ["bug"], parentId: "win-7", title: "Stop the filter bar jumping when it sticks", description: "" },
  { id: "win-11", projectId: "win", number: 11, status: "done", priority: "none", assigneeId: "lena", labelIds: ["design"], parentId: "win-7", title: "Open with two big photos", description: "" },
  {
    id: "win-9", projectId: "win", number: 9, status: "todo", priority: "high", assigneeId: "marcus", labelIds: [], dueOn: day(-2),
    title: "Get a restock date for the grey throws", description: "The mill said February. We need the week.",
  },
  {
    id: "win-13", projectId: "win", number: 13, status: "todo", priority: "medium", assigneeId: "lena", labelIds: ["content"], dueOn: day(9),
    title: "Write the launch email", description: "",
  },
  {
    id: "sto-45", projectId: "sto", number: 45, status: "in_review", priority: "medium", assigneeId: "theo", labelIds: ["speed"], dueOn: day(2),
    title: "Load product photos at the size they're shown", description: "Product pages send 2 MB of photos to a phone that shows 200 KB of them.",
  },
  { id: "sto-47", projectId: "sto", number: 47, status: "todo", priority: "none", labelIds: [], title: "Remember the last address used at checkout", description: "" },
  { id: "rdg-1", projectId: "rdg", number: 1, status: "in_progress", priority: "high", assigneeId: "sam", labelIds: [], dueOn: day(3), title: "Check the webcam for ice on the ridge", description: "" },
  { id: "rdg-3", projectId: "rdg", number: 3, status: "todo", priority: "low", labelIds: [], dueOn: day(4), title: "Book lunch for six at the hut", description: "" },
  { id: "sto-33", projectId: "sto", number: 33, status: "done", priority: "medium", assigneeId: "me", labelIds: ["a11y"], title: "Label the checkout buttons for VoiceOver", description: "Five buttons had no label." },
  { id: "sto-40", projectId: "sto", number: 40, status: "done", priority: "medium", assigneeId: "theo", labelIds: [], title: "Fill in the city from the postcode", description: "" },
  { id: "sto-29", projectId: "sto", number: 29, status: "canceled", priority: "low", assigneeId: "me", labelIds: [], title: "Add a countdown to the sale banner", description: "" },
  { id: "ord-14", projectId: "ord", number: 14, status: "backlog", priority: "medium", assigneeId: "me", labelIds: [], title: "Move nightly backups to R2", description: "The script is ready to test on the Linux tower." },
  { id: "ord-18", projectId: "ord", number: 18, status: "backlog", priority: "none", labelIds: [], title: "Alert someone when a delivery gives up", description: "" },
];

export const relations: TaskRelation[] = [
  { id: "r1", kind: "blocks", fromId: "ord-17", toId: "ord-18" },
  { id: "r2", kind: "blocks", fromId: "win-12", toId: "win-7" },
];

export const events: TaskEvent[] = [
  { id: "e1", taskId: "sto-41", actorId: "priya", at: ago(28), kind: "created", text: "made this" },
  { id: "e2", taskId: "sto-41", actorId: "theo", at: ago(27.6), kind: "priority", to: "high", text: "set the priority to High" },
  { id: "e3", taskId: "sto-41", actorId: "me", at: ago(27), kind: "assignee", text: "took it on" },
  { id: "e4", taskId: "sto-41", actorId: "me", at: ago(2.2), kind: "status", to: "in_review", text: "moved it to In review" },
  { id: "e5", taskId: "ord-17", actorId: "me", at: ago(23), kind: "created", text: "made this" },
  { id: "e6", taskId: "ord-17", actorId: "me", at: ago(6), kind: "status", to: "in_progress", text: "moved it to In progress" },
  { id: "e7", taskId: "win-7", actorId: "ana", at: ago(150), kind: "created", text: "made this" },
  { id: "e8", taskId: "win-12", actorId: "lena", at: ago(0.3), kind: "created", text: "made this" },
  { id: "e9", taskId: "win-12", actorId: "lena", at: ago(0.3), kind: "assignee", text: "gave it to you" },
];

export const comments: TaskComment[] = [
  { id: "c1", taskId: "sto-41", authorId: "theo", at: ago(27.5), text: "It only happens when the code is typed at checkout. Codes from an email link are fine." },
  { id: "c2", taskId: "sto-41", authorId: "me", at: ago(2.1), text: "Fixed and ready for a look. Orders outside the EU are unchanged." },
  { id: "c3", taskId: "sto-41", authorId: "priya", at: ago(0.7), text: "Works for me on staging with **WINTER10** and **HELLO5** 👍" },
  { id: "c4", taskId: "ord-17", authorId: "marcus", at: ago(5), text: "Can we see which orders were retried? I'd like to match them against the shelf." },
  { id: "c5", taskId: "win-12", authorId: "lena", at: ago(0.2), text: "Both versions are on staging. Add `?hero=green` to the address to see the new one." },
];
