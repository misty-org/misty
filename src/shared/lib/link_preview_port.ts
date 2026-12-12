import { createPort } from "./seams";

export interface LinkPreviewResult {
  title: string;
  description: string;
  siteName: string;
}

export const linkPreviewPort = createPort<(url: string) => Promise<LinkPreviewResult | null>>(
  "linkPreview",
);

export async function loadLinkPreviewSafe(url: string): Promise<LinkPreviewResult | null> {
  const loader = linkPreviewPort.maybe();
  return loader ? loader(url) : null;
}
