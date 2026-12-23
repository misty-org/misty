import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { JiraSitesBar } from "./JiraSitesBar";
import { getJiraSites, removeJiraSite, validateRequiredJiraFields } from "./jira_helpers";

describe("JiraSitesBar", () => {
  const scope = "jira-sites-bar-test";

  afterEach(() => {
    cleanup();
    for (const site of getJiraSites(scope)) {
      removeJiraSite(scope, site.id);
    }
  });

  it("adds, selects, and removes saved Jira sites", () => {
    render(<JiraSitesBar scope={scope} />);
    fireEvent.click(screen.getByRole("button", { name: "Add Jira site" }));
    fireEvent.change(screen.getByLabelText("Jira site URL"), {
      target: { value: "https://acme.atlassian.net" },
    });
    fireEvent.change(screen.getByLabelText("Jira site label"), {
      target: { value: "Acme Jira" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save site" }));

    expect(screen.getByText("Acme Jira")).toBeTruthy();
    expect(screen.getByText("Active")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Remove Acme Jira" }));
    expect(screen.queryByText("Acme Jira")).toBeNull();
  });

  it("validates required Jira fields", () => {
    const res = validateRequiredJiraFields(
      [{ key: "title", name: "Summary", required: true, type: "string" }],
      { title: "   " },
    );
    expect(res.valid).toBe(false);
    expect(res.missing).toHaveLength(1);
  });
});
