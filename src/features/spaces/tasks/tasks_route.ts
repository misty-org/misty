export function spaceTasksPath(spaceId: string, query?: URLSearchParams): string {
  const base = `/spaces/${encodeURIComponent(spaceId)}/tasks`;
  const search = query?.toString() ?? "";
  return search ? `${base}?${search}` : base;
}
