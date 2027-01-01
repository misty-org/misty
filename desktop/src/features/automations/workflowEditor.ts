import { createContext, useContext } from "react";
import { createStore, useStore, type StoreApi } from "zustand";
import { notify } from "@misty-ui/desktop";
import {
  coreBlock,
  inputsOf,
  isTrigger,
  missingFields,
  type Block,
  type BlockForm,
  type BlockLog,
  type Edge,
  type Workflow,
} from "@misty/agent-kit/workflows";
import { errorText } from "@shared/lib/format";
import {
  askHost,
  attempt,
  onWorkflowEvent,
  readWorkflow,
  serviceForm,
  startRun,
  type Run,
  type RunDetails,
  type RunOptions,
} from "./workflowHost";
import {
  addCopies,
  changeBlock,
  newId,
  removeBlocks,
  withInside,
  type PlaceToAdd,
} from "./workflowGraph";

export type PanelTab = "chat" | "toolbar" | "editor" | "code";

export interface EditorState {
  id: string;
  workflow: Workflow | null;
  problem: string;
  past: Workflow[];
  future: Workflow[];
  selected: string[];
  tab: PanelTab;
  /** The newest run started here, or one that was open in this workflow. */
  run: Run | null;
  steps: BlockLog[];
  /** The forms of the services it uses, by type. */
  forms: Record<string, BlockForm>;
  /** The list of blocks is open to add one. */
  adding: PlaceToAdd | null;
  /** It asks what the Start block needs before it runs. */
  asking: boolean;
  /** It shows a workflow as an earlier run had it. Nothing in it can change or run. */
  frozen: boolean;
}

export interface Editor {
  store: StoreApi<EditorState>;
  /** Changes the workflow and saves it. Changes with the same `key` that follow each other are one step back. */
  change(make: (workflow: Workflow) => Workflow, key?: string): void;
  undo(): void;
  redo(): void;
  select(ids: string[], tab?: PanelTab): void;
  setTab(tab: PanelTab): void;
  removeSelected(): void;
  copySelected(): void;
  cutSelected(): void;
  paste(): void;
  duplicate(ids: string[]): void;
  /** Turns blocks on or off, or locks them, all the same way. */
  setBlocks(ids: readonly string[], what: "enabled" | "locked"): void;
  startAdding(where: PlaceToAdd | null): void;
  run(options?: Omit<RunOptions, "id">): Promise<string | undefined>;
  /** Runs the draft, first asking what it needs, or stops the run that goes on. */
  runOrStop(): void;
  setAsking(asking: boolean): void;
  showRun(id: string): Promise<void>;
  /** Takes the run that is shown away. It stays in the logs. */
  clearRun(): void;
  cancelRun(): Promise<void>;
  save(): Promise<void>;
  reload(): Promise<void>;
  open(): () => void;
}

const mostSteps = 100;
const me = newId();
let copied: { blocks: Block[]; edges: Edge[] } | null = null;

function makeEditor(id: string): Editor {
  const store = createStore<EditorState>(() => ({
    id,
    workflow: null,
    problem: "",
    past: [],
    future: [],
    selected: [],
    tab: "toolbar",
    run: null,
    steps: [],
    forms: {},
    adding: null,
    asking: false,
    frozen: false,
  }));
  const { getState: get, setState: set } = store;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let saving: Promise<void> = Promise.resolve();
  let unsaved = false;
  let lastKey = "";
  let lastAt = 0;
  let windows = 0;

  const readForms = (workflow: Workflow) => {
    for (const { type } of Object.values(workflow.blocks))
      if (!coreBlock(type) && !get().forms[type])
        void serviceForm(type)
          .then((form) => set(({ forms }) => ({ forms: { ...forms, [type]: form } })))
          .catch(() => undefined);
  };

  const reload = async () => {
    try {
      const workflow = await readWorkflow(id);
      unsaved = false;
      set(({ selected }) => ({
        workflow,
        problem: "",
        selected: selected.filter((each) => workflow.blocks[each]),
      }));
      readForms(workflow);
    } catch (error) {
      set({ problem: errorText(error) });
    }
  };

  const save = () => {
    clearTimeout(timer);
    saving = saving.then(async () => {
      const { workflow } = get();
      if (!unsaved || !workflow) return;
      unsaved = false;
      try {
        const saved = await askHost<{ updatedAt: number; createdAt: number }>("save", {
          workflow,
          was: workflow.updatedAt,
          by: me,
        });
        set((state) => ({ workflow: state.workflow && { ...state.workflow, ...saved } }));
      } catch (error) {
        notify({ message: errorText(error), tone: "error" });
        await reload();
      }
    });
    return saving;
  };

  const put = (workflow: Workflow, extra?: Partial<EditorState>) => {
    unsaved = true;
    set(extra ? { ...extra, workflow } : { workflow });
    readForms(workflow);
    clearTimeout(timer);
    timer = setTimeout(() => void save(), 400);
  };

  const step = (from: "past" | "future", to: "past" | "future") => {
    const state = get();
    const next = state[from].at(-1);
    if (!next || !state.workflow) return;
    lastKey = "";
    put({ ...next, updatedAt: state.workflow.updatedAt }, {
      [from]: state[from].slice(0, -1),
      [to]: [...state[to], state.workflow],
      selected: state.selected.filter((each) => next.blocks[each]),
    } as Partial<EditorState>);
  };

  const take = (ids: readonly string[]) => {
    const { workflow } = get();
    if (!workflow || !ids.length) return null;
    const all = withInside(workflow, ids);
    return structuredClone({
      blocks: Object.values(workflow.blocks).filter((block) => all.has(block.id)),
      edges: workflow.edges.filter((edge) => all.has(edge.source) && all.has(edge.target)),
    });
  };

  const editor: Editor = {
    store,
    change(make, key = "") {
      const { workflow, past } = get();
      if (!workflow || workflow.locked) return;
      const next = make(workflow);
      if (next === workflow) return;
      const now = Date.now();
      const together = key !== "" && key === lastKey && now - lastAt < 1500;
      lastKey = key;
      lastAt = now;
      put(next, { past: together ? past : [...past.slice(1 - mostSteps), workflow], future: [] });
    },
    undo: () => step("past", "future"),
    redo: () => step("future", "past"),
    select(ids, tab) {
      const now = get().selected;
      const same = now.length === ids.length && now.every((each, index) => each === ids[index]);
      if (!same || tab) set({ selected: same ? now : ids, ...(tab ? { tab } : {}) });
    },
    setTab: (tab) => set({ tab }),
    removeSelected() {
      const { selected } = get();
      if (selected.length) editor.change((workflow) => removeBlocks(workflow, selected));
      editor.select([]);
    },
    copySelected() {
      copied = take(get().selected) ?? copied;
    },
    cutSelected() {
      const { workflow } = get();
      if (!workflow || workflow.locked) return;
      editor.copySelected();
      editor.removeSelected();
    },
    paste() {
      if (copied) editor.change((workflow) => pasted(workflow, copied!));
    },
    duplicate(ids) {
      const taken = take(ids);
      if (taken) editor.change((workflow) => pasted(workflow, taken));
    },
    setBlocks(ids, what) {
      const { workflow } = get();
      if (!workflow || !ids.length) return;
      // When they differ, they all go on, or all get locked.
      const on = !ids.every((id) => Boolean(workflow.blocks[id]?.[what]));
      editor.change((now) => ids.reduce((next, id) => changeBlock(next, id, { [what]: on }), now));
    },
    startAdding(where) {
      if (!where || !get().workflow?.locked) set({ adding: where });
    },
    async run(options = {}) {
      await save();
      const started = await attempt(() => startRun({ id, ...options }));
      if (!started) return undefined;
      if (get().run?.id !== started.id) await editor.showRun(started.id);
      return started.id;
    },
    runOrStop() {
      const { run, workflow } = get();
      if (run && !run.endedAt) void editor.cancelRun();
      else if (workflow && inputsOf(workflow).length) editor.setAsking(true);
      else void editor.run({ input: {} });
    },
    setAsking: (asking) => set({ asking }),
    async showRun(run) {
      const details = await attempt(() => askHost<RunDetails>("run.get", { run }));
      if (details) set({ run: details, steps: details.steps });
    },
    clearRun: () => set({ run: null, steps: [] }),
    async cancelRun() {
      const { run } = get();
      if (run && !run.endedAt) await attempt(() => askHost("cancel", { run: run.id }));
    },
    save,
    reload,
    open() {
      windows += 1;
      if (!get().workflow) void reload();
      const stop = onWorkflowEvent((event) => {
        const state = get();
        if (event.kind === "saved" && event.id === id && event.by !== me && !unsaved) void reload();
        else if (event.kind === "run" && event.run.workflowId === id) {
          const same = state.run?.id === event.run.id;
          if (same || (event.run.trigger !== "workflow" && !event.run.endedAt))
            set({ run: event.run, ...(same ? {} : { steps: [] }) });
        } else if (event.kind === "step" && state.run?.id === event.run)
          set(({ steps }) => {
            const at = steps.findIndex((each) => each.key === event.step.key);
            return { steps: at < 0 ? [...steps, event.step] : steps.with(at, event.step) };
          });
      });
      return () => {
        stop();
        void save();
        windows -= 1;
        // Nobody shows it any more. Read it again when somebody does.
        setTimeout(() => {
          if (!windows) editors.delete(id);
        }, 60_000);
      };
    },
  };

  function pasted(workflow: Workflow, what: { blocks: Block[]; edges: Edge[] }) {
    const made = addCopies(workflow, what);
    set({ selected: made.ids });
    return made.workflow;
  }
  return editor;
}

const editors = new Map<string, Editor>();

/** The workflow of an earlier run as it was then, with what each block did. */
export function editorForRun(run: RunDetails & { snapshot: Workflow }): Editor {
  const editor = makeEditor(run.workflowId);
  const workflow = { ...run.snapshot, locked: true };
  editor.store.setState({ workflow, run, steps: run.steps, frozen: true, tab: "editor" });
  const nothing = async () => undefined;
  Object.assign(editor, {
    run: nothing,
    runOrStop: () => undefined,
    save: nothing,
    reload: nothing,
    open: () => () => undefined,
  } satisfies Partial<Editor>);
  for (const { type } of Object.values(workflow.blocks))
    if (!coreBlock(type))
      void serviceForm(type)
        .then((form) =>
          editor.store.setState(({ forms }) => ({ forms: { ...forms, [type]: form } })),
        )
        .catch(() => undefined);
  return editor;
}

export function editorFor(id: string): Editor {
  let editor = editors.get(id);
  if (!editor) {
    editor = makeEditor(id);
    editors.set(id, editor);
  }
  return editor;
}

export const EditorContext = createContext<Editor | null>(null);

export function useEditor(): Editor {
  const editor = useContext(EditorContext);
  if (!editor) throw new Error("There is no workflow open here.");
  return editor;
}

export const useEditorState = <T>(read: (state: EditorState) => T): T =>
  useStore(useEditor().store, read);

/** The open workflow. Only for what shows once it is read. */
export const useWorkflow = (): Workflow => useEditorState((state) => state.workflow!);

export const formOf = (type: string, forms: Record<string, BlockForm>): BlockForm | undefined =>
  coreBlock(type) ?? forms[type];

/** Whether a block still needs something before it can run. */
export function isUnfinished(block: Block, forms: Record<string, BlockForm>): boolean {
  const form = formOf(block.type, forms);
  return block.enabled && Boolean(form) && missingFields(form!.fields, block).length > 0;
}

/** The blocks a block can use answers of: everything on the way to it, and the loops it stands in. */
export function blocksBefore(workflow: Workflow, id: string): Block[] {
  const found = new Set<string>();
  const next = [id];
  while (next.length) {
    const at = next.pop()!;
    for (const edge of workflow.edges)
      if (edge.target === at && !found.has(edge.source) && edge.source !== id) {
        found.add(edge.source);
        next.push(edge.source);
      }
    const parent = workflow.blocks[at]?.parentId;
    if (parent && !found.has(parent)) {
      found.add(parent);
      next.push(parent);
    }
  }
  return Object.values(workflow.blocks).filter(
    (block) => found.has(block.id) || (isTrigger(block.type) && block.id !== id),
  );
}
