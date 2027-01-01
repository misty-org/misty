const id = (value: string) => encodeURIComponent(value);

export function attachmentUploadsPath(spaceId: string): string {
  return `/spaces/${id(spaceId)}/library/uploads`;
}

export function attachmentDownloadPath(spaceId: string, attachmentId: string): string {
  return `/spaces/${id(spaceId)}/attachments/${id(attachmentId)}/download`;
}

export function attachmentPath(spaceId: string, attachmentId: string): string {
  return `/spaces/${id(spaceId)}/attachments/${id(attachmentId)}`;
}
