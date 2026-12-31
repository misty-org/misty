/** Where a link goes, in few words. */
export function linkHost(url: string) {
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "http:" || parsed.protocol === "https:")
      return parsed.host.replace(/^www\./, "");
    return parsed.protocol.replace(/:$/, "");
  } catch {
    return url;
  }
}

/** A typed address as a link. Without a scheme it is a web page. */
export const linkHref = (typed: string) => {
  const raw = typed.trim();
  return /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
};
