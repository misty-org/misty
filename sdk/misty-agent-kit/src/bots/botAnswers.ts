import { wireList, wireOf, wireText } from "@misty/core/wireFields";
import type { BotCardSpec, BotSiteConfig } from "./botCardTypes";
import { cardFolders, usesEverySpace } from "./botCardWords";
import { approvalReach, type BotApprovalQuestion } from "./botJobTypes";

export type BotAnswer = "refused" | "allowed_once" | "allowed_run" | "allowed_always";

/** What a question asks to add to the Bot's card, for something the card doesn't have yet. */
interface CardAddition {
  projects: string[];
  sites: BotSiteConfig[];
  spaces: string[];
  hosts: string[];
  command_line: boolean;
  open_web: boolean;
}

export function cardAddition(question: BotApprovalQuestion): CardAddition | null {
  if (!question.details?.add) return null;
  const add = wireOf(question.details.add);
  const texts = (value: unknown) =>
    wireList<unknown>(value).filter((item): item is string => typeof item === "string" && !!item);
  return {
    projects: texts(add.projects),
    sites: wireList<unknown>(add.sites).flatMap((value) => {
      const site = wireOf(value);
      const origin = wireText(site.origin);
      return origin
        ? [
            {
              origin,
              label: wireText(site.label) || origin.replace(/^https?:\/\//, ""),
              mode: site.mode === "open_web" ? ("open_web" as const) : ("my_sites" as const),
              click_allowed: site.click_allowed === true,
            },
          ]
        : [];
    }),
    spaces: texts(add.spaces),
    hosts: texts(add.hosts),
    command_line: add.command_line === true,
    open_web: add.open_web === true,
  };
}

const merged = (list: readonly string[], more: readonly string[]) => [
  ...new Set([...list, ...more]),
];

/** The card an "always" answer saves, before the answer itself goes out. */
export function cardAfterAlways(card: BotCardSpec, question: BotApprovalQuestion): BotCardSpec {
  const add = cardAddition(question);
  if (!add) return { ...card, approved_actions: merged(card.approved_actions, [question.action]) };
  const added = new Set(add.sites.map((site) => site.origin.toLowerCase()));
  return {
    ...card,
    allowed_projects: merged(card.allowed_projects, add.projects),
    sites: add.sites.length
      ? [...card.sites.filter((site) => !added.has(site.origin.toLowerCase())), ...add.sites]
      : card.sites,
    allowed_spaces: usesEverySpace(card)
      ? card.allowed_spaces
      : merged(card.allowed_spaces, add.spaces),
    allowed_network_hosts: merged(card.allowed_network_hosts, add.hosts),
    command_line_enabled: card.command_line_enabled || add.command_line,
    open_web_enabled: card.open_web_enabled || add.open_web,
  };
}

/**
 * The answers a question offers, the usual one first. No answer says
 * that someone signed in: that happens on the page itself.
 */
export function answersFor(question: BotApprovalQuestion): { value: BotAnswer; label: string }[] {
  if (question.kind === "sign_in") return [];
  const reach = approvalReach(question.action);
  // A Bot's card says what it may always do. For other agents the computer that asks says how long a yes may count.
  const lasts = question.bot_id ? "" : wireText(question.details?.lasts);
  const always =
    (reach === "always" && question.bot_id) || lasts === "always"
      ? [{ value: "allowed_always" as const, label: "Always allow" }]
      : [];
  const forRun = lasts ? "Allow in this chat" : "Allow for this run";
  const run = {
    value: "allowed_run" as const,
    label: question.bot_id ? "Allow for this job" : forRun,
  };
  if (cardAddition(question)) return [run, ...always];
  const once = { value: "allowed_once" as const, label: "Allow" };
  return reach === "once" ? [once] : [once, run, ...always];
}

/** The details worth reading, in words: what is in `add` is said by the summary, the rest line by line. */
export const questionDetails = (question: BotApprovalQuestion) =>
  Object.entries(question.details ?? {})
    .filter(
      ([key, value]) =>
        key !== "add" && key !== "lasts" && value !== "" && value !== null && value !== undefined,
    )
    .map(([key, value]) => ({
      label: key.replace(/_/g, " ").replace(/^./, (letter) => letter.toUpperCase()),
      value:
        typeof value === "string"
          ? value
          : Array.isArray(value) && value.every((item) => typeof item === "string")
            ? value.join(" ")
            : JSON.stringify(value),
    }));

/** The website a sign-in question is about. Without its address there is no page to sign in on. */
export function signInPlace(question: BotApprovalQuestion): { origin: string; site: string } {
  const { origin, site } = wireOf(question.details);
  const address = /^https?:\/\/[^/?#]+$/i.test(wireText(origin)) ? wireText(origin) : "";
  return { origin: address, site: wireText(site) || address.replace(/^https?:\/\//i, "") };
}

/** "Only shop and 2 websites" is what a card reaches, for one line of settings. */
const folderName = (path: string) => path.split(/[/\\]/).filter(Boolean).pop() ?? path;
export const cardFolderNames = (card: BotCardSpec) =>
  cardFolders(card.allowed_projects).map(folderName);
