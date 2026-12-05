const previewing = new Set<string>();
const previewViews = new Set<string>();

export const isPreviewTab = (id: string) => previewing.has(id);

export const isPreviewView = (viewId: string) => previewViews.has(viewId);

export function newPreviewTabId() {
  const id = `web-${crypto.randomUUID()}`;
  previewing.add(id);
  return id;
}

export function markPreviewView(viewId: string, previewed: boolean) {
  if (previewed) previewViews.add(viewId);
  else previewViews.delete(viewId);
}

export function stopPreviewing(id: string) {
  previewing.delete(id);
}
