// Adapted from Orca 298e0587 artifact-link-actions and artifact-published-link-client.
// A grant ID is a locator only. Never put a file path, version, username or credential in a link.
const prefix = "/home/library?share=";
const scheme = "misty://open";
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

export function libraryShareId(route: string) {
  if (route.startsWith(prefix)) {
    const id = route.slice(prefix.length);
    if (id.length === 36 && uuid.test(id)) return id;
  }
}

export function libraryShareRoute(link: string) {
  if (!link.startsWith(scheme)) return;
  const route = link.slice(scheme.length);
  if (libraryShareId(route)) return route;
}

export function libraryShareLink(id: string) {
  if (typeof id !== "string" || id.length !== 36 || !uuid.test(id)) return;
  return scheme + prefix + id;
}
