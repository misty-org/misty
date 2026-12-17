import { create } from "zustand";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";

export type FocusedLine = {
  path: string;
  line: number;
  dirty: boolean;
  viewId: string | null;
  account: string;
  spaceId: string | null;
};

export type LineBlame =
  | { kind: "modified" }
  | {
      kind: "commit";
      oid: string;
      author: string;
      time: number;
      summary: string;
      change: { path: string; before: string | null; after: string } | null;
    };

export const useFocusedLine = create<{ current: FocusedLine | null }>(() => ({ current: null }));

export function readLineBlame(focus: FocusedLine, details = false) {
  if (focus.account !== agentAccountId()) return Promise.resolve(null);
  return invoke<LineBlame | null>("project_line_blame", {
    account: focus.account,
    path: focus.path,
    line: focus.line,
    details,
  });
}
