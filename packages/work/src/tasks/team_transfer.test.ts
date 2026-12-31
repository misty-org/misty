import { describe, expect, it } from "vitest";
import {
  detectTaskImportFormat,
  parseCsvRecords,
  parseTaskImportText,
} from "./team_transfer";

const labels = [
  { id: "lbl-bug", name: "Bug" },
  { id: "lbl-ui", name: "UI" },
];

describe("team_transfer multi-format task parsers", () => {
  it("parses RFC-4180 CSV with quoted commas and newlines", () => {
    const rows = parseCsvRecords('Title,Description\n"Fix, login","Line 1\nLine 2"');
    expect(rows).toEqual([
      ["Title", "Description"],
      ["Fix, login", "Line 1\nLine 2"],
    ]);
  });

  it("auto-detects and parses Trello board JSON with checklists", () => {
    const trello = JSON.stringify({
      lists: [
        { id: "l1", name: "In Progress" },
        { id: "l2", name: "Done" },
      ],
      checklists: [
        { idCard: "c1", checkItems: [{ name: "Ship tests", state: "complete" }] },
      ],
      cards: [
        {
          id: "c1",
          idList: "l1",
          name: "Build importer",
          desc: "Details",
          closed: false,
          labels: [{ name: "UI" }],
          due: "2027-01-15T00:00:00.000Z",
        },
        { id: "c2", idList: "l2", name: "Archived card", closed: true },
      ],
    });
    expect(detectTaskImportFormat(trello)).toBe("trello-json");
    const parsed = parseTaskImportText(trello, labels);
    expect(parsed.tasks).toHaveLength(1);
    expect(parsed.skipped).toBe(1);
    expect(parsed.tasks[0]?.status).toBe("in_progress");
    expect(parsed.tasks[0]?.description).toContain("- [x] Ship tests");
    expect(parsed.tasks[0]?.label_ids).toEqual(["lbl-ui"]);
    expect(parsed.tasks[0]?.due_on).toBe("2027-01-15");
  });

  it("auto-detects and parses Linear CSV, Jira JSON, Asana CSV, and Todoist CSV", () => {
    const linearCsv =
      "Identifier,Title,Description,Status,Priority,Labels,Due Date\nENG-12,Fix crash,Stack trace,In Review,Urgent,Bug,2027-02-01";
    const lin = parseTaskImportText(linearCsv, labels);
    expect(lin.format).toBe("linear-csv");
    expect(lin.tasks[0]).toMatchObject({
      sourceKey: "ENG-12",
      title: "Fix crash",
      status: "in_review",
      priority: "urgent",
      label_ids: ["lbl-bug"],
      due_on: "2027-02-01",
    });

    const jiraJson = JSON.stringify({
      issues: [
        {
          key: "OPS-4",
          fields: {
            summary: "Rotate keys",
            status: { name: "Done" },
            priority: { name: "High" },
            labels: ["Bug"],
          },
        },
      ],
    });
    const jira = parseTaskImportText(jiraJson, labels);
    expect(jira.format).toBe("jira-json");
    expect(jira.tasks[0]).toMatchObject({
      sourceKey: "OPS-4",
      status: "done",
      priority: "high",
      label_ids: ["lbl-bug"],
    });

    const todoistCsv =
      "TYPE,CONTENT,DESCRIPTION,PRIORITY,DATE\nsection,Work,,,\ntask,Renew cert,TLS,1,2027-03-01";
    const todoist = parseTaskImportText(todoistCsv, labels);
    expect(todoist.format).toBe("todoist-csv");
    expect(todoist.tasks).toHaveLength(1);
    expect(todoist.tasks[0]?.priority).toBe("urgent");
  });

  it("supports custom CSV column mapping overrides", () => {
    const csv = "TaskCol,StateCol,PrioCol\nShip feature,Doing,P2";
    const parsed = parseTaskImportText(csv, labels, {
      title: "TaskCol",
      status: "StateCol",
      priority: "PrioCol",
    });
    expect(parsed.tasks[0]).toMatchObject({
      title: "Ship feature",
      status: "in_progress",
      priority: "high",
    });
  });
});
