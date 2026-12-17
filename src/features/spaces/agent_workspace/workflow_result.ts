// T3 Code Workflows.test.ts and workflowAgent.ts (3230a8a3, MIT, see NOTICE).
// Only shape metadata crosses the server boundary. The verified final replies
// stay in the owning client and are serialized as strings, never parsed as code.
export interface WorkflowResultField {
  branch: number;
  name?: string;
}

export function resultName(name: unknown): name is string {
  return (
    typeof name === "string" &&
    /^[A-Za-z_][A-Za-z_0-9]{0,63}$/.test(name) &&
    !["__proto__", "prototype", "constructor"].includes(name)
  );
}

export function validResultFields(fields: unknown, count: number): fields is WorkflowResultField[] {
  if (!Array.isArray(fields) || count < 2 || count > 12 || fields.length !== count) return false;
  const named = fields[0]?.name !== undefined;
  const names = new Set<string>();
  const branches = new Set<number>();
  for (const field of fields) {
    if (!field || typeof field !== "object" || Array.isArray(field)) return false;
    if (Object.keys(field).some((k) => k !== "name" && k !== "branch")) return false;
    const { branch, name } = field;
    if (!Number.isInteger(branch) || branch < 1 || branch > count || branches.has(branch))
      return false;
    if (named) {
      if (!resultName(name) || names.has(name)) return false;
      names.add(name);
    } else if (name !== undefined) return false;
    branches.add(branch);
  }
  return true;
}

export function formatResult(fields: WorkflowResultField[], values: string[]) {
  if (!validResultFields(fields, values.length)) throw new Error("Invalid workflow result shape.");
  const result = fields[0]?.name
    ? Object.fromEntries(fields.map(({ branch, name }) => [name!, values[branch - 1]]))
    : fields.map(({ branch }) => values[branch - 1]);
  return JSON.stringify(result, null, 2);
}
