export function spaceArtifactsPath(spaceId: string, artifactId?: string): string {
  const base = `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
  return artifactId ? `${base}?artifact=${encodeURIComponent(artifactId)}` : base;
}
