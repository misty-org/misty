function pageHost(url: string): string {
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return "";
    return parsed.host.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export function pageLabel(url: string, title: string): string {
  if (title.trim()) return title.trim();
  return pageHost(url) || "New tab";
}
