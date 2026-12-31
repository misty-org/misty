export function spaceArtifactsPath(spaceId: string, artifactId?: string): string {
  const base = `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
  return artifactId ? `${base}?artifact=${encodeURIComponent(artifactId)}` : base;
}

export function libraryTarget(params: URLSearchParams): { id: string | null; version?: number } {
  const id = params.get("artifact");
  const raw = params.get("version");
  if (raw === null) return { id };
  if (
    !id ||
    params.getAll("artifact").length !== 1 ||
    params.getAll("version").length !== 1 ||
    !/^[1-9]\d{0,15}$/.test(raw) ||
    !Number.isSafeInteger(Number(raw))
  )
    return { id: null };
  return { id, version: Number(raw) };
}
