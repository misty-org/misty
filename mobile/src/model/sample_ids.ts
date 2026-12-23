/** The invented workspaces, numbered as a computer numbers its own. */
const id = (at: number) => `local-00000000-0000-4000-8000-${`${at}`.padStart(12, "0")}`;

export const workspaceIds = { storefront: id(1), api: id(2), notes: id(3), infra: id(4), blog: id(5), currency: id(6), brand: id(7) };
export const nextWorkspaceId = (at: number) => id(100 + at);
