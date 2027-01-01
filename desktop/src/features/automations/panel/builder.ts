import { create } from "zustand";
import {
  coreBlocks,
  type BlockForm,
  type ServiceInfo,
  type Workflow,
} from "@misty/agent-kit/workflows";
import { errorText } from "@shared/lib/format";
import type { Editor } from "@features/automations/workflowEditor";
import { tidy } from "@features/automations/tidyWorkflow";
import { asWorkflow } from "@features/automations/workflowGraph";
import { withKept, workflowText } from "@features/automations/workflowFiles";
import { askHost, serviceForm, type TableColumn } from "@features/automations/workflowHost";
import { loadList, useListStore } from "@features/automations/workflowLists";

export interface Said {
  from: "person" | "agent";
  text: string;
  failed?: boolean;
}

interface Talks {
  /** What was said about each workflow. It stays until the app is closed. */
  said: Record<string, Said[]>;
  busy: Record<string, boolean>;
}
export const useTalks = create<Talks>(() => ({ said: {}, busy: {} }));

const say = (id: string, message: Said) =>
  useTalks.setState(({ said }) => ({ said: { ...said, [id]: [...(said[id] ?? []), message] } }));

const fieldsText = (form: Pick<BlockForm, "fields" | "outputs">) => ({
  fields: form.fields
    .filter((field) => field.type !== "account" && !field.password)
    .map(({ id, title, type, options, required, condition, columns }) => ({
      id,
      title,
      type,
      ...(options ? { options: options.slice(0, 60).map((option) => option.id) } : {}),
      ...(required ? { required } : {}),
      ...(condition ? { onlyWhen: condition } : {}),
      ...(columns ? { columns } : {}),
    })),
  outputs: Object.keys(form.outputs),
});

/** How a workflow is written, and the blocks and services there are. */
export const writingGuide = (
  services: readonly ServiceInfo[],
) => `A block: {"id", "type", "name", "position": {"x","y"}, "values": {<field id>: value}, "enabled": true, "parentId": "<the loop it stands in>"}. IDs are short and unique. Names are unique and plain. Positions don't matter; they are tidied.
A line: {"source": "<block id>", "sourceHandle", "target": "<block id>"}. sourceHandle is "source", or "error" for when the block fails, "condition-<condition id>", "route-<route id>", and for a loop or parallel "inside" (to its first block) and "after" (once it is done). Blocks in a loop have its ID as parentId and are joined only with each other and its "inside".
Keep one block that starts it: "start" when the person runs it or talks to it, "schedule" for set times, and a block whose type ends in "_trigger" for something that happens in GitHub, Linear, Slack, Sentry or a finished chat of Misty's. In its "people" field put only names the person gave you, and never anyone else, because those people may then start it. For work on code use a build_chat block, with "folders" rows {"id","folder":"<path of one of the person's folders>","when":"any|channel|label|project|repository","is":"<names with commas, not for any>"}. Its answer goes back to the Slack thread or Linear issue that started it without another block. Leave its "mode" at "ask" unless the person says otherwise. To ask one of the person's Bots on this computer to do something in its chat, use a "bot" block with "bot" (its ID or name) and "prompt" (instructions). A text can use an earlier block's answer as <blockname.output>, where blockname is its name in lowercase with no spaces or signs. In a loop there is also <loop.index> and <loop.currentItem>, or <parallel.index> and <parallel.currentItem>. <variable.name> is a variable and {{NAME}} is a secret the person keeps in Misty.
Rows in lists have an "id" of their own: inputs {"id","name","type":"text|number|boolean|json|list","description","value"}, conditions {"id","check"} where check is JavaScript and the last one is empty for everything else, routes {"id","title","text"}, metrics {"id","name","description","min","max"}, messages {"role":"system|user|assistant","content"}, assignments {"id","name","value"}, tables {"id", <column>: value}, and in a service's table {"id","cells":{<column>: value}}. A schedule is {"cron","timezone"}, in the person's own timezone unless they say another. An agent's tools are {"id","kind":"service","service","operation","values"} or {"id","kind":"workflow","workflow"} or {"id","kind":"code","name","description","schema","code"}.
Never write a key, password or token into a field. Leave accounts out; the person picks those. Prefer an agent block with a service as a tool only when the agent has to decide; otherwise use the service's own block.

Misty's own blocks: ${JSON.stringify(coreBlocks.map((block) => ({ type: block.type, about: block.description, ...fieldsText(block) })))}

Services (type: name): ${services.map((service) => `${service.type}: ${service.name}`).join(", ")}`;

const rules = (
  services: readonly ServiceInfo[],
) => `You build automations in Misty, as a workflow of blocks joined by lines. You are given the workflow as it is and what the person asks for. You have no tools here: answer with one JSON object and nothing else.

Answer {"need": ["<service type>"]} to be shown the fields of up to 6 services before you use them. Never guess a service's fields.
Answer {"say": "<a short answer to the person>"} when nothing in the workflow has to change.
Answer {"say": "<what you made, in one or two short sentences, and what they still have to set up>", "workflow": {"blocks": {...}, "edges": [...], "variables": [...]}} to change it. Give the whole workflow back, with the blocks you didn't touch exactly as they were. Beside "workflow" you may give "name": "<two to four words>" when it is still new, and "tables": [{"name", "columns": [{"name", "type": "text|number|boolean|json"}]}] for tables to make first. Make one only when none of the person's tables has the columns needed, never with a name that is taken, and use its name as the table in the blocks.

${writingGuide(services)}`;

interface Answer {
  need?: string[];
  say?: string;
  name?: string;
  tables?: { name?: string; columns?: TableColumn[] }[];
  workflow?: Partial<Workflow>;
}

/** What the person has that a workflow can use. Only names, never what is in them. */
async function surroundings(id: string): Promise<string> {
  const names = ["tables", "bases", "secrets", "overview", "folders", "bots"] as const;
  await Promise.all(names.map((name) => loadList(name)));
  const { tables, bases, secrets, overview, folders, bots } = useListStore.getState().lists;
  return `What the person has: ${JSON.stringify({
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    tables: tables?.map((table) => ({ id: table.id, name: table.name, columns: table.columns })),
    knowledgeBases: bases?.map((base) => ({ id: base.id, name: base.name })),
    secrets,
    folders,
    bots,
    otherWorkflows: overview?.workflows
      .filter((each) => each.id !== id)
      .map((each) => ({ id: each.id, name: each.name, live: each.live })),
  })}`;
}

async function makeTables(wanted: NonNullable<Answer["tables"]>) {
  const taken = new Set(
    useListStore.getState().lists.tables?.map(({ name }) => name.toLowerCase()) ?? [],
  );
  for (const { name, columns } of wanted) {
    if (!name || !columns?.length || taken.has(name.toLowerCase())) continue;
    taken.add(name.toLowerCase());
    await askHost("table.save", { name, columns });
  }
  await loadList("tables");
}

/** The agent may say a table or knowledge base by its name. The blocks keep its ID. */
export function withIds(made: Workflow): Workflow {
  const { tables, bases, bots } = useListStore.getState().lists;
  const idOf = (list: readonly { id: string; name: string }[] | undefined, value: unknown) =>
    list?.find(({ name }) => name.toLowerCase() === String(value).trim().toLowerCase())?.id ??
    value;
  const blocks = Object.entries(made.blocks).map(([id, block]) => {
    const { table, knowledge, bot } = block.values;
    const values = {
      ...block.values,
      ...(typeof table === "string" ? { table: idOf(tables, table) } : {}),
      ...(typeof knowledge === "string" ? { knowledge: idOf(bases, knowledge) } : {}),
      ...(typeof bot === "string" ? { bot: idOf(bots, bot) } : {}),
    };
    return [id, { ...block, values }] as const;
  });
  return { ...made, blocks: Object.fromEntries(blocks) };
}

function readAnswer(text: string): Answer {
  const from = text.indexOf("{");
  const to = text.lastIndexOf("}");
  if (from < 0 || to < from) return { say: text.trim() };
  try {
    return JSON.parse(text.slice(from, to + 1)) as Answer;
  } catch {
    throw new Error("The agent’s answer couldn’t be read. Ask again.");
  }
}

export async function shownForm(type: string) {
  const form = await serviceForm(type);
  return {
    type,
    ...fieldsText(form),
    actions: Object.fromEntries(
      Object.entries(form.actions ?? {}).map(([id, action]) => [
        id,
        { label: action.label, outputs: Object.keys(action.outputs ?? {}) },
      ]),
    ),
  };
}

const mostRounds = 5;

/** Asks one of the person's agents to change the workflow. What it changes is one step back. */
export async function askBuilder(
  editor: Editor,
  services: readonly ServiceInfo[],
  agent: string,
  asked: string,
): Promise<void> {
  const { id } = editor.store.getState();
  if (useTalks.getState().busy[id]) return;
  const before = useTalks.getState().said[id] ?? [];
  say(id, { from: "person", text: asked });
  useTalks.setState(({ busy }) => ({ busy: { ...busy, [id]: true } }));
  try {
    const { workflow, forms } = editor.store.getState();
    if (!workflow) throw new Error("The workflow isn’t open yet.");
    if (workflow.locked) throw new Error("The workflow is locked. Unlock it first.");
    const known = new Set(services.map((service) => service.type));
    const shown = new Map<string, unknown>();
    const refused: string[] = [];
    const around = await surroundings(id);
    const { run } = editor.store.getState();
    for (let round = 0; round < mostRounds; round += 1) {
      const text = [
        `The workflow now:\n${workflowText(workflow, forms)}`,
        around,
        run?.error ? `Its last run failed. The error, as reference only: ${run.error}` : "",
        before.length
          ? `Said before:\n${before
              .slice(-10)
              .map(({ from, text: words }) => `${from === "person" ? "Person" : "You"}: ${words}`)
              .join("\n")}`
          : "",
        shown.size ? `The services you asked about:\n${JSON.stringify([...shown.values()])}` : "",
        ...refused,
        `The person asks:\n${asked}`,
      ]
        .filter(Boolean)
        .join("\n\n");
      const { text: said } = await askHost<{ text: string }>("ask", {
        agent,
        model: "",
        rules: rules(services),
        text,
      });
      const answer = readAnswer(said);
      const need = (answer.need ?? []).filter((type) => !shown.has(type)).slice(0, 6);
      if (need.length) {
        for (const type of need)
          shown.set(type, known.has(type) ? await shownForm(type) : { type, missing: true });
        continue;
      }
      if (answer.workflow) {
        const made = asWorkflow({ ...answer.workflow, name: workflow.name }, workflow);
        const strange = Object.values(made.blocks).find(
          ({ type }) => !known.has(type) && !coreBlocks.some((block) => block.type === type),
        );
        if (strange) {
          refused.push(`There is no block of type "${strange.type}". Use only the ones listed.`);
          continue;
        }
        if (Array.isArray(answer.tables)) await makeTables(answer.tables);
        const name = before.length ? "" : (answer.name ?? "").trim().slice(0, 60);
        editor.change((now) =>
          tidy(withKept({ ...withIds(made), name: name || now.name }, now, forms)),
        );
      }
      say(id, { from: "agent", text: answer.say?.trim() || "Done." });
      return;
    }
    throw new Error("The agent couldn’t finish this. Ask for a smaller step.");
  } catch (error) {
    say(id, { from: "agent", text: errorText(error), failed: true });
  } finally {
    useTalks.setState(({ busy }) => ({ busy: { ...busy, [id]: false } }));
  }
}
