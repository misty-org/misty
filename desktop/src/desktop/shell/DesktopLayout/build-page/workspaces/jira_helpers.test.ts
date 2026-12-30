import { beforeEach, describe, expect, it } from "vitest";
import {
  addJiraSite,
  getJiraSites,
  removeJiraSite,
  selectJiraSite,
  validateRequiredJiraFields,
  type JiraFieldDefinition,
} from "./jira_helpers";

const scope = "jira-test-scope";

beforeEach(() => {
  for (const site of getJiraSites(scope)) removeJiraSite(scope, site.id);
});

describe("jira_helpers", () => {
  it("manages multiple validated Jira Cloud sites and active selection", () => {
    expect(() => addJiraSite(scope, "http://insecure.atlassian.net")).toThrow(/Jira Cloud site/i);

    const a = addJiraSite(scope, "https://alpha.atlassian.net/", "Alpha");
    const b = addJiraSite(scope, "https://beta.atlassian.net", "Beta");
    expect(getJiraSites(scope).map((s) => ({ label: s.label, active: s.active }))).toEqual([
      { label: "Alpha", active: false },
      { label: "Beta", active: true },
    ]);

    selectJiraSite(scope, a.id);
    expect(getJiraSites(scope).find((s) => s.id === a.id)?.active).toBe(true);

    removeJiraSite(scope, a.id);
    expect(getJiraSites(scope)).toHaveLength(1);
    expect(getJiraSites(scope)[0].id).toBe(b.id);
    expect(getJiraSites(scope)[0].active).toBe(true);
  });

  it("validates required Jira custom fields across string, number, array, and option types", () => {
    const schema: JiraFieldDefinition[] = [
      { key: "customfield_10010", name: "Component", required: true, type: "option" },
      { key: "customfield_10011", name: "Story Points", required: true, type: "number" },
      { key: "customfield_10012", name: "Labels", required: true, type: "array" },
      { key: "customfield_10013", name: "Customer", required: true, type: "string" },
      { key: "customfield_10014", name: "Optional Note", required: false, type: "string" },
    ];

    const invalid = validateRequiredJiraFields(schema, {
      customfield_10010: { id: "" },
      customfield_10011: Number.NaN,
      customfield_10012: [],
      customfield_10013: "   ",
    });
    expect(invalid.valid).toBe(false);
    expect(invalid.missing.map((m) => m.key)).toEqual([
      "customfield_10010",
      "customfield_10011",
      "customfield_10012",
      "customfield_10013",
    ]);

    const valid = validateRequiredJiraFields(schema, {
      customfield_10010: { value: "Desktop" },
      customfield_10011: 3,
      customfield_10012: ["beta"],
      customfield_10013: "Acme",
    });
    expect(valid).toEqual({ valid: true, missing: [] });
  });
});
