/** A document's own tab: the Space's Docs page over one Markdown artifact. */
export const spaceDocsPath = (spaceId: string, artifactId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/docs/${encodeURIComponent(artifactId)}`;

/** Whether Docs can open this artifact: a Markdown file. */
export const opensInDocs = (artifact: { name: string }) => /\.(md|markdown)$/i.test(artifact.name);
