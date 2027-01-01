import { describe, expect, it } from "vitest";
import type { Block, Workflow } from "@misty/agent-kit/workflows";
import { bindSharedWorkflowLocally, sanitizeWorkflowForSharing } from "./sharedWorkflows";

const sampleWorkflow = (): Workflow => ({
  id: "wf-local-1",
  name: "Release notes",
  description: "Draft weekly notes",
  folderId: "folder-private",
  blocks: {
    b1: {
      id: "b1",
      type: "github_v3.list_commits",
      name: "Commits",
      position: { x: 0, y: 0 },
      enabled: true,
      values: {
        account: "acct-personal-123",
        repo: "misty-org/misty",
        header: "Bearer {{GITHUB_EXTRA_TOKEN}}",
        api_key: "should-be-stripped",
      },
    } as Block,
  },
  edges: [{ id: "e1", source: "b1", sourceHandle: "source", target: "b2" }],
  variables: [{ id: "v1", name: "env", type: "text", value: "{{DEPLOY_ENV}}" }],
  locked: false,
  createdAt: 1,
  updatedAt: 2,
});

describe("shared Project workflow sanitization and local binding", () => {
  it("strips local account IDs and credential keys while declaring required slots", () => {
    const def = sanitizeWorkflowForSharing(sampleWorkflow());
    expect(def.blocks.b1?.values.account).toBe("");
    expect(def.blocks.b1?.values.api_key).toBeUndefined();
    expect(def.blocks.b1?.values.repo).toBe("misty-org/misty");
    expect(def.requiredAccounts).toEqual(["github_v3"]);
    expect(def.requiredSecrets).toEqual(["DEPLOY_ENV", "GITHUB_EXTRA_TOKEN"]);
  });

  it("auto-binds unambiguous local accounts and reports missing local secrets/accounts", () => {
    const def = sanitizeWorkflowForSharing(sampleWorkflow());
    const partial = bindSharedWorkflowLocally(
      def,
      ["DEPLOY_ENV"],
      [{ id: "teammate-gh", service: "github_v3", name: "Alex GitHub" }],
    );
    expect(partial.blocks.b1?.values.account).toBe("teammate-gh");
    expect(partial.missingAccounts).toEqual([]);
    expect(partial.missingSecrets).toEqual(["GITHUB_EXTRA_TOKEN"]);

    const empty = bindSharedWorkflowLocally(def, [], []);
    expect(empty.blocks.b1?.values.account).toBe("");
    expect(empty.missingAccounts).toEqual(["github_v3"]);
    expect(empty.missingSecrets).toEqual(["DEPLOY_ENV", "GITHUB_EXTRA_TOKEN"]);
  });
});
