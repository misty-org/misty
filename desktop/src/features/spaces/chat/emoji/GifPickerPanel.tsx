import { useEffect, useState } from "react";
import { PaneLoading, PickerSearch, Pressable, Text } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import { readAPISessionGeneration } from "@/api/client/session";

export interface GifChoice {
  id: string;
  title: string;
  preview_url: string;
  url: string;
  width?: number;
  height?: number;
}

let cachedGifEnabled: boolean | null = null;
let cachedGifSession = -1;

export function useGifSearchEnabled(active: boolean): boolean {
  const [enabled, setEnabled] = useState<boolean>(() => {
    const gen = readAPISessionGeneration();
    return cachedGifSession === gen && cachedGifEnabled === true;
  });

  useEffect(() => {
    if (!active) return;
    const gen = readAPISessionGeneration();
    if (cachedGifSession === gen && cachedGifEnabled !== null) {
      setEnabled(cachedGifEnabled);
      return;
    }
    let mounted = true;
    void spacesAPI
      .gifStatus()
      .then((res) => {
        cachedGifSession = gen;
        cachedGifEnabled = Boolean(res?.enabled);
        if (mounted) setEnabled(cachedGifEnabled);
      })
      .catch(() => {
        if (mounted) setEnabled(false);
      });
    return () => {
      mounted = false;
    };
  }, [active]);

  return enabled;
}

export function GifPickerPanel({ onPick }: { onPick: (gif: GifChoice) => void }) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<GifChoice[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    const timer = setTimeout(
      () => {
        setLoading(true);
        setError("");
        void spacesAPI
          .searchGifs(query)
          .then((results) => {
            if (active) setItems(results);
          })
          .catch(() => {
            if (active) {
              setItems([]);
              setError("Could not load GIFs right now.");
            }
          })
          .finally(() => {
            if (active) setLoading(false);
          });
      },
      query.trim() ? 250 : 0,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [query]);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PickerSearch
        autoFocus
        aria-label="Search GIFs"
        placeholder="Search GIFs"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      <div className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-3 py-2">
        {loading ? (
          <PaneLoading label="Searching GIFs" inline />
        ) : error ? (
          <Text size="meta" tone="failed" className="block py-4 text-center">
            {error}
          </Text>
        ) : items.length === 0 ? (
          <Text size="meta" tone="muted" className="block py-4 text-center">
            No GIFs found.
          </Text>
        ) : (
          <div className="grid grid-cols-2 gap-1.5">
            {items.map((gif) => (
              <Pressable
                key={gif.id}
                type="button"
                aria-label={gif.title || "GIF"}
                onClick={() => onPick(gif)}
                className="overflow-hidden rounded-md bg-row-hover"
              >
                <img
                  src={gif.preview_url}
                  alt={gif.title || "GIF"}
                  loading="lazy"
                  className="h-24 w-full object-cover"
                  draggable={false}
                />
              </Pressable>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
