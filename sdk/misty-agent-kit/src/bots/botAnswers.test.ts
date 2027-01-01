import { describe, expect, it } from "vitest";
import {
  answersFor,
  cardAddition,
  cardAfterAlways,
  questionDetails,
  signInPlace,
} from "./botAnswers";
import { startingBotCard } from "./botCardWords";
import { botQuestionOf } from "./botWire";

const question = (more: Record<string, unknown> = {}) =>
  botQuestionOf({ id: "q1", bot_id: "b1", state: "pending", action: "tasks.create", ...more });
const labels = (more: Record<string, unknown>) => answersFor(question(more)).map((a) => a.label);

describe("the answers a question offers", () => {
  it("goes from one time to always for a Bot", () => {
    expect(labels({})).toEqual(["Allow", "Allow for this job", "Always allow"]);
  });

  it("never offers always for an ordinary agent, which has no card", () => {
    expect(labels({ bot_id: "" })).toEqual(["Allow", "Allow for this run"]);
    expect(labels({ bot_id: "", details: { lasts: "chat" } })).toEqual([
      "Allow",
      "Allow in this chat",
    ]);
    expect(labels({ bot_id: "", details: { lasts: "always" } })).toEqual([
      "Allow",
      "Allow in this chat",
      "Always allow",
    ]);
  });

  it("asks about starting agents and installing packages every time", () => {
    expect(labels({ action: "agents.start" })).toEqual(["Allow"]);
    expect(labels({ action: "command.install" })).toEqual(["Allow"]);
    expect(labels({ action: "agents.answer" })).toEqual(["Allow", "Allow for this job"]);
  });

  it("gives something new for the job or for good, never for one call", () => {
    expect(labels({ details: { add: { projects: ["/work/shop"] } } })).toEqual([
      "Allow for this job",
      "Always allow",
    ]);
  });
});

describe("a question to sign in", () => {
  const place = (details: Record<string, unknown>) =>
    signInPlace(question({ kind: "sign_in", details }));

  it("can't be answered as if someone had signed in", () => {
    expect(labels({ kind: "sign_in" })).toEqual([]);
    expect(labels({ kind: "sign_in", bot_id: "" })).toEqual([]);
  });

  it("names the website and the address to sign in at", () => {
    expect(place({ origin: "https://mail.example", site: "mail.example", why: "Read it" })).toEqual(
      {
        origin: "https://mail.example",
        site: "mail.example",
      },
    );
    expect(place({ origin: "https://mail.example:8443" }).site).toBe("mail.example:8443");
  });

  it("has no address when the question doesn't bring a real one", () => {
    expect(place({ url: "https://mail.example/login", host: "mail.example" }).origin).toBe("");
    expect(place({ origin: "null" }).origin).toBe("");
    expect(place({ origin: "file:///etc" }).origin).toBe("");
  });
});

describe("what an always answer saves on the card", () => {
  it("allows the action when nothing has to be added", () => {
    const card = cardAfterAlways({ ...startingBotCard, approved_actions: ["a"] }, question());
    expect(card.approved_actions).toEqual(["a", "tasks.create"]);
  });

  it("adds only what the question named", () => {
    const add = {
      projects: ["/work/shop"],
      sites: [{ origin: "https://a.example", mode: "my_sites", click_allowed: true }],
      hosts: ["registry.example"],
      command_line: true,
    };
    const before = {
      ...startingBotCard,
      sites: [
        {
          origin: "https://A.example",
          label: "A",
          mode: "my_sites" as const,
          click_allowed: false,
        },
      ],
    };
    const card = cardAfterAlways(before, question({ details: { add } }));
    expect(card).toEqual({
      ...before,
      allowed_projects: ["/work/shop"],
      sites: [
        { origin: "https://a.example", label: "a.example", mode: "my_sites", click_allowed: true },
      ],
      allowed_network_hosts: ["registry.example"],
      command_line_enabled: true,
    });
  });

  it("keeps a card open to every Space, and adds to a card that is kept to some", () => {
    const ask = question({ details: { add: { spaces: ["s2"] } } });
    expect(cardAfterAlways(startingBotCard, ask).allowed_spaces).toEqual(["*"]);
    const kept = { ...startingBotCard, allowed_spaces: ["s1"] };
    expect(cardAfterAlways(kept, ask).allowed_spaces).toEqual(["s1", "s2"]);
  });

  it("ignores anything in the request that isn't what it should be", () => {
    const odd = question({
      details: {
        add: { projects: [1, "", "/ok"], sites: ["x", { label: "no" }], command_line: "yes" },
      },
    });
    expect(cardAddition(odd)).toEqual({
      projects: ["/ok"],
      sites: [],
      spaces: [],
      hosts: [],
      command_line: false,
      open_web: false,
    });
  });
});

it("lists the details in words and leaves out what the summary says", () => {
  const details = { command: ["npm", "test"], working_dir: "/shop", add: {}, note: "" };
  expect(questionDetails(question({ details }))).toEqual([
    { label: "Command", value: "npm test" },
    { label: "Working dir", value: "/shop" },
  ]);
});
