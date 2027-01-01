import { useEffect, useState } from "react";

/** A note a person left on a previewed document, kept on this computer. */
export interface PreviewComment {
  id: string;
  body: string;
  resolved?: boolean;
  createdAt: number;
}

export interface PreviewComments<T extends PreviewComment> {
  items: T[];
  draft: string;
  setDraft(draft: string): void;
  /** Turns the draft into a comment, unless it is blank. */
  add(make: (body: string) => T): void;
  toggle(id: string): void;
  remove(id: string): void;
}

function load<T>(key: string): T[] {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function usePreviewComments<T extends PreviewComment>(key: string): PreviewComments<T> {
  const [items, setItems] = useState<T[]>(() => load(key));
  const [draft, setDraft] = useState("");

  useEffect(() => {
    setItems(load(key));
  }, [key]);

  const save = (next: T[]) => {
    setItems(next);
    try {
      window.localStorage.setItem(key, JSON.stringify(next));
    } catch {
      // Ignore storage quota issues.
    }
  };

  return {
    items,
    draft,
    setDraft,
    add: (make) => {
      const body = draft.trim();
      if (!body) return;
      save([...items, make(body)]);
      setDraft("");
    },
    toggle: (id) =>
      save(items.map((item) => (item.id === id ? { ...item, resolved: !item.resolved } : item))),
    remove: (id) => save(items.filter((item) => item.id !== id)),
  };
}
