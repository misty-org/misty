import { useEffect } from "react";
import { create } from "zustand";
import type {
  MissedStart,
  OpenFolder,
  ReplyDraft,
  ReplyPlace,
  WaitingRun,
} from "@misty/agent-kit/build/triggers";
import type { ServiceInfo } from "@misty/agent-kit/workflows";
import { errorText } from "@shared/lib/format";
import {
  askHost,
  onWorkflowEvent,
  type Account,
  type AgentChoice,
  type Folder,
  type KnowledgeBase,
  type StoredFile,
  type TableInfo,
  type WorkflowRow,
} from "./workflowHost";

interface Lists {
  overview: { folders: Folder[]; workflows: WorkflowRow[] };
  services: ServiceInfo[];
  agents: AgentChoice[];
  bots: AgentChoice[];
  secrets: string[];
  accounts: Account[];
  tables: TableInfo[];
  bases: KnowledgeBase[];
  files: StoredFile[];
  missed: MissedStart[];
  drafts: ReplyDraft[];
  places: ReplyPlace[];
  questions: WaitingRun[];
  folders: OpenFolder[];
}
export type ListName = keyof Lists;

/** Which lists something the host says has changed belongs to. */
const changedLists: Record<string, ListName[]> = {
  workflows: ["overview", "missed"],
  triggers: ["overview"],
  missed: ["missed"],
  drafts: ["drafts"],
  places: ["places"],
  questions: ["questions"],
  secrets: ["secrets"],
  accounts: ["accounts", "places"],
  table: ["tables"],
  knowledge: ["bases"],
  file: ["files"],
};

interface ListState {
  lists: Partial<Lists>;
  problems: Partial<Record<ListName, string>>;
}

export const useListStore = create<ListState>(() => ({ lists: {}, problems: {} }));

const wanted = new Set<ListName>();
let listening = false;

export async function loadList(name: ListName): Promise<void> {
  try {
    let got: unknown = await askHost(name);
    if (name === "services") got = JSON.parse((got as { json: string }).json);
    useListStore.setState(({ lists, problems }) => ({
      lists: { ...lists, [name]: got },
      problems: { ...problems, [name]: undefined },
    }));
  } catch (error) {
    useListStore.setState(({ problems }) => ({
      problems: { ...problems, [name]: errorText(error) },
    }));
  }
}

function hearChanges() {
  if (listening) return;
  listening = true;
  onWorkflowEvent((event) => {
    const names =
      event.kind === "changed"
        ? (changedLists[event.what] ?? [])
        : event.kind === "saved"
          ? (["overview"] as const)
          : event.kind === "run" && event.run.endedAt
            ? (["questions"] as const)
            : [];
    for (const name of names) if (wanted.has(name)) void loadList(name);
  });
}

/** One of the page's lists, read once and kept up with. */
export function useList<Name extends ListName>(name: Name) {
  const items = useListStore((state) => state.lists[name]) as Lists[Name] | undefined;
  const problem = useListStore((state) => state.problems[name]);
  useEffect(() => {
    hearChanges();
    if (wanted.has(name) && useListStore.getState().lists[name]) return;
    wanted.add(name);
    void loadList(name);
  }, [name]);
  return { items, problem, reload: () => void loadList(name) };
}
