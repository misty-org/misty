export const spaceDocsPath = (spaceId: string, artifactId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/docs/${encodeURIComponent(artifactId)}`;

export const isOfficeDoc = (artifact: { name: string }) => /\.(docx|odt|rtf)$/i.test(artifact.name);

export const opensInDocs = isOfficeDoc;
