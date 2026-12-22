
export const isOfficeDoc = (artifact: { name: string }) => /\.(docx|odt|rtf)$/i.test(artifact.name);

export const opensInDocs = isOfficeDoc;
