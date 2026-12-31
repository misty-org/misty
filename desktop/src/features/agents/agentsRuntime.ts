interface AgentsRuntime {
  readImage(id: string): Promise<Blob>;
}
let current: AgentsRuntime | undefined;
export function configureAgentsRuntime(value: AgentsRuntime) {
  current = value;
  return () => {
    if (current === value) current = undefined;
  };
}
export function readAgentsImage(id: string): Promise<Blob> {
  if (!current) throw new Error("Agents services have not been mounted.");
  return current.readImage(id);
}
