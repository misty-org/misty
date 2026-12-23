import { trackerProvider } from "@misty/work/tasks/project_source";

/** An issue or a pull request, as its computer is asked about it. An issue has no revision. */
export type ForgeItem = { kind: "issue" | "pull"; number: number; url: string; headSha: string | null; state: string };

/** What a request names it by. */
export const targetOf = ({ number, url, headSha }: ForgeItem) => ({ number, url, headSha });
/** "GitHub" or "GitLab". Anywhere else, less can be changed from Misty. */
export const providerOf = (item: { url: string }) => trackerProvider(item.url);
export const isOpen = (item: { state: string }) => ["open", "opened"].includes(item.state.toLowerCase());
