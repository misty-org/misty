import { start } from "./index";

export type LinkPreview = { url: string; siteName: string; title: string; description: string; image: string | null };

/** This phone asks the page itself, and never one on a private network. */
export const readLinkPreview = async (url: string) => (await start<{ result: LinkPreview | null }>({ do: "linkPreview", url })).result;
