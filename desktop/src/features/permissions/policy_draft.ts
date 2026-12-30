import { linesToRules, rulesToLines, type AutoPolicyDocument } from "./auto_policy_api";

export interface DraftPolicyFields {
  environment: string;
  alwaysAllow: string;
  askFirst: string;
  neverAllow: string;
  notes: string;
}

export function toDraft(doc: AutoPolicyDocument): DraftPolicyFields {
  return {
    environment: doc.environment,
    alwaysAllow: rulesToLines(doc.alwaysAllow),
    askFirst: rulesToLines(doc.askFirst),
    neverAllow: rulesToLines(doc.neverAllow),
    notes: doc.notes,
  };
}

export function fromDraft(draft: DraftPolicyFields): AutoPolicyDocument {
  return {
    environment: draft.environment.trim(),
    alwaysAllow: linesToRules(draft.alwaysAllow),
    askFirst: linesToRules(draft.askFirst),
    neverAllow: linesToRules(draft.neverAllow),
    notes: draft.notes.trim(),
  };
}

export function draftsEqual(a: DraftPolicyFields, b: DraftPolicyFields): boolean {
  return (
    a.environment === b.environment &&
    a.alwaysAllow === b.alwaysAllow &&
    a.askFirst === b.askFirst &&
    a.neverAllow === b.neverAllow &&
    a.notes === b.notes
  );
}
