// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// Link-card previews (UNF-01). The host fetches the page and, if it can, gives a safe address for
// its image (`setUnfurl`), so the editor never talks to the linked site itself. Only cards a
// person inserted in this tab are unfurled (ADR-035: agent-inserted links stay inert until a
// person acts); the result is written into the card's attributes once, so every viewer and
// every export sees it.

import { hostOf } from "./embeds";

export interface Preview {
  title: string;
  description: string;
  siteName: string;
  image: string;
}

export interface Unfurler {
  /** The preview of `url`, or null on any failure (the card keeps the hostname). */
  preview(url: string): Promise<Preview | null>;
  /** A safe address for a card's image (a proxy), or undefined to show none. */
  image?(url: string): string | undefined;
}

let unfurler: Unfurler | null = null;

/** The host's unfurler; null turns previews off. */
export function setUnfurl(u: Unfurler | null) {
  unfurler = u;
}

export const unfurlOn = () => !!unfurler;

const pending = new Set<string>();
const inflight = new Map<string, Promise<Preview | null>>();

/** A person just inserted a card for `url`: its node view may unfurl it. */
export function markPending(url: string) {
  pending.add(url);
}

const str = (v: unknown, max: number) => (typeof v === "string" ? v.slice(0, max) : "");
const httpUrl = (v: unknown) => (typeof v === "string" && v.length <= 2048 && /^https?:\/\//i.test(v) ? v : "");

/** Asks the host for `url`'s preview, cleaned; `null` on any failure. */
export async function fetchPreview(url: string): Promise<Preview | null> {
  if (!unfurler) return null;
  try {
    const j = await unfurler.preview(url);
    if (!j) return null;
    return { title: str(j.title, 200), description: str(j.description, 500), siteName: str(j.siteName, 100), image: httpUrl(j.image) };
  } catch {
    return null;
  }
}

/** The preview for a card a person inserted, once per URL (shared by re-mounts); otherwise null. */
export function unfurlFor(url: string): Promise<Preview | null> | null {
  const running = inflight.get(url);
  if (running) return running;
  if (!unfurlOn() || !pending.has(url)) return null;
  pending.delete(url);
  const p = fetchPreview(url).finally(() => setTimeout(() => inflight.delete(url), 0));
  inflight.set(url, p);
  return p;
}

/** The card attributes for a preview, falling back to the hostname. */
export function previewAttrs(url: string, p: Preview) {
  const site = hostOf(url);
  return { title: p.title || site, description: p.description, site: p.siteName || site, image: p.image };
}

/** The host's safe address for a card image, or undefined (no image, unfurl off, not http(s)). */
export function cardImageSrc(image: string | null | undefined): string | undefined {
  if (!unfurler?.image || !httpUrl(image)) return undefined;
  return unfurler.image(image as string);
}
