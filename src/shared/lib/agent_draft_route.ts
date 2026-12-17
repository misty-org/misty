// Adapted from T3 Code apps/web/src/threadRoutes.ts (3230a8a3, MIT © 2026
// T3 Tools Inc.). A local link carries only a random nonsemantic identifier.
export const agentDraftsPath = "/draft";
const draftIdPattern = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

export function localDraftId(value: unknown): value is string {
  return typeof value === "string" && value.length === 36 && draftIdPattern.test(value);
}
export function agentDraftPath(id: string) {
  if (!localDraftId(id)) throw Error("Invalid local draft link.");
  return agentDraftsPath + "/" + id;
}
export function agentDraftRoute(route: string): { id?: string } | undefined {
  if (route === agentDraftsPath) return {};
  if (!route.startsWith(agentDraftsPath + "/")) return;
  const id = route.slice(agentDraftsPath.length + 1);
  if (localDraftId(id)) return { id };
}
export function agentDraftLink(id: string) {
  return "misty://open" + agentDraftPath(id);
}
