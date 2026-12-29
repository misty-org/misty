import { resolve } from "node:path";
import { ACTION_CATALOG } from "@misty/runtime";
import { expect, it } from "vitest";
import { z } from "zod";
import { commands, reads, workerActions, type Command } from "./contract";

const native = resolve(process.cwd(), "desktop/src-tauri/crates/misty-agents/src/tools/orchestration.json");
const nameOf = (option: (typeof commands.options)[number]) =>
  option.shape.action.value as Command["action"];

// `validWorkerSelection` says the same between the fields, which a zod refinement can't put in a schema.
const selectionRules = {
  repo: {
    required: ["worktree", "baseBranch"],
    properties: { worktree: { const: "new-top-level" } },
  },
  baseBranch: { required: ["worktree"], properties: { browser: { const: false } } },
};

it("is written down for the native side, with every value it allows", async () => {
  const rows = commands.options.map((option) =>
    JSON.stringify({
      action: nameOf(option),
      read: reads.has(nameOf(option)),
      worker: workerActions.has(nameOf(option)),
      description: option.description,
      inputSchema: {
        ...z.toJSONSchema(option, { target: "draft-7" }),
        ...("repo" in option.shape ? { dependencies: selectionRules } : {}),
      },
    }),
  );
  // After a change here, `vitest -u` writes the file again. Then regenerate the action catalog.
  await expect(`[\n${rows.join(",\n")}\n]\n`).toMatchFileSnapshot(native);
});

type Field = {
  type?: string;
  enum?: unknown[];
  items?: Field;
  anyOf?: Field[];
  minimum?: number;
};
function values(field: Field): unknown[] {
  if (field.enum) return field.enum;
  if (field.anyOf) return field.anyOf.flatMap(values);
  if (field.type === "boolean") return [true, false];
  if (field.type === "integer") return [Math.max(field.minimum ?? 1, 1)];
  if (field.type === "array") return [values(field.items!)];
  return ["one"];
}

const actions = ACTION_CATALOG.actions.filter(({ domain }) => domain === "orchestration");
it.each(actions.map((spec) => [spec.action, spec] as const))(
  "%s takes what its schema tells an agent",
  (action, spec) => {
    const fields = Object.entries((spec.input_schema.properties ?? {}) as Record<string, Field>)
      // Where a worker's files come from has rules between the fields. `worker_selection.test.ts` has them.
      .filter(([name]) => name !== "repo" && name !== "baseBranch");
    const base = Object.fromEntries(fields.map(([name, field]) => [name, values(field)[0]]));
    const required = Object.fromEntries(
      Object.entries(base).filter(([name]) => spec.required_fields.includes(name)),
    );
    const inputs = [
      required,
      base,
      ...fields.flatMap(([name, field]) =>
        values(field).map((value) => ({ ...base, [name]: value })),
      ),
    ];
    for (const input of inputs) {
      const read = commands.safeParse({ action, ...input });
      expect(read.error, JSON.stringify(input)).toBeUndefined();
      expect(read.data).toEqual({ action, ...input });
    }
  },
);

it("has every action of the catalog, and no other", () => {
  expect(actions.map(({ action }) => action).sort()).toEqual(commands.options.map(nameOf).sort());
});
