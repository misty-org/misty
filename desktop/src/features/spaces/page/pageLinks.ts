import { useEffect, useState } from "react";
import type { JSONContent } from "@tiptap/core";
import { pageFromState, pageJSON } from "@misty-ui/desktop/page/engine";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { roomOf } from "@/features/spaces/rooms/roomKinds";
import { readPageFile } from "./pageCodec";

/** What a page says around each of its links, by the page the link goes to. */
type Links = Map<string, string>;

const MOST_AT_ONCE = 3;
const QUOTE = 140;
const read = new Map<string, Promise<Links>>();
const waiting: (() => void)[] = [];
let running = 0;

const words = (node: JSONContent): string =>
  node.type === "text"
    ? (node.text ?? "")
    : node.type === "canvasLink"
      ? String(node.attrs?.label ?? "")
      : (node.content ?? []).map(words).join("");

export function linksIn(json: JSONContent): Links {
  const found: Links = new Map();
  const visit = (node: JSONContent, line: JSONContent) => {
    const id = node.type === "canvasLink" ? String(node.attrs?.fileId ?? "") : "";
    if (id && !found.has(id)) found.set(id, words(line).trim().slice(0, QUOTE));
    const own = node.type === "line" || node.type === "tableCell" || node.type === "tableHeader";
    for (const child of node.content ?? []) visit(child, own ? node : line);
  };
  visit(json, json);
  return found;
}

async function linksOf(page: Artifact): Promise<Links> {
  if (running >= MOST_AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  running += 1;
  try {
    const blob = await artifactsAPI.content(page.space_id, page.id, page.current_version);
    const doc = pageFromState(readPageFile(await blob.text()));
    try {
      return linksIn(pageJSON(doc));
    } finally {
      doc.destroy();
    }
  } finally {
    running -= 1;
    waiting.shift()?.();
  }
}

function linksFor(page: Artifact): Promise<Links> {
  const prefix = `${page.space_id}:${page.id}:`;
  const key = `${prefix}${page.current_version}`;
  let links = read.get(key);
  if (!links) {
    for (const old of read.keys()) if (old.startsWith(prefix)) read.delete(old);
    links = linksOf(page).catch(() => {
      read.delete(key);
      return new Map<string, string>();
    });
    read.set(key, links);
  }
  return links;
}

export interface LinkedFrom {
  page: Artifact;
  quote: string;
}

/** The pages this person can open that link to this one. */
export function useLinkedFrom(id: string, items: readonly Artifact[]): LinkedFrom[] {
  const [found, setFound] = useState<LinkedFrom[]>([]);
  const pages = items.filter(
    (item) => item.id !== id && roomOf(item) === "page" && item.current_version > 1,
  );
  const key = pages.map((page) => `${page.id}:${page.current_version}`).join();
  useEffect(() => {
    let live = true;
    // The page itself comes first.
    const timer = window.setTimeout(() => {
      void Promise.all(
        pages.map(async (page) => {
          const quote = (await linksFor(page)).get(id);
          return quote === undefined ? [] : [{ page, quote }];
        }),
      ).then((lists) => live && setFound(lists.flat()));
    }, 1_200);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, key]);
  return found;
}
