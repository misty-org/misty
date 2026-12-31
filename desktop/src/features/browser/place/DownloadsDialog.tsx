import { revealItemsInDir } from "@tauri-apps/plugin-opener";
import { Copy, File, FolderOpen, Pause, Play, RotateCcw, Trash2, X } from "lucide-react";
import { useState } from "react";
import {
  Button,
  EmptyState,
  ListRow,
  MenuItem,
  notify,
  RowGroupSection,
  RowGroupStack,
} from "@misty-ui/desktop";
import { dayName, dayOf } from "@misty/work/time/days";
import { useCefDownloads, type BrowserDownload } from "@/features/browser/useCefBrowser";
import { browserStore, useBrowserTabs } from "./browserTabs";
import { SavedPagesFrame } from "./SavedPagesDialog";
import { shownAddress } from "./webAddress";
import { downloadFrom } from "./webPages";

export const revealDownload = (path: string) =>
  void revealItemsInDir(path).catch(() =>
    notify({ message: "The file was moved or deleted.", tone: "error" }),
  );

const again = (url: string) =>
  void downloadFrom(useBrowserTabs.getState().active ?? "", url).catch(() =>
    notify({ message: "Open a page in Browser, then try again.", tone: "error" }),
  );

function detail(item: BrowserDownload): string {
  const site = shownAddress(item.url).split("/")[0] ?? "";
  if (item.state === "inProgress")
    return item.percentComplete >= 0 ? `${item.percentComplete}% from ${site}` : `From ${site}`;
  if (item.state === "paused") return `Paused, from ${site}`;
  if (item.state === "cancelled") return `Cancelled, from ${site}`;
  if (item.state === "interrupted") return `Didn't finish, from ${site}`;
  return `From ${site}`;
}

/** Everything downloaded in the Browser, newest first. */
export function DownloadsDialog({ onClose }: { onClose(): void }) {
  const list = useCefDownloads(browserStore());
  const [query, setQuery] = useState("");
  const words = query.trim().toLowerCase();
  const days = new Map<number, BrowserDownload[]>();
  for (const item of list.downloads) {
    const text = `${item.suggestedName} ${item.url}`.toLowerCase();
    if (words && !text.includes(words)) continue;
    const day = dayOf(Date.parse(item.startedAt));
    days.set(day, [...(days.get(day) ?? []), item]);
  }
  const menu = (item: BrowserDownload) => {
    const running = item.state === "inProgress" || item.state === "paused";
    return (
      <>
        {item.state === "completed" ? (
          <MenuItem
            icon={FolderOpen}
            label="Show in folder"
            onSelect={() => revealDownload(item.destinationPath)}
          />
        ) : null}
        {item.state === "inProgress" ? (
          <MenuItem icon={Pause} label="Pause" onSelect={() => list.pause(item.id)} />
        ) : null}
        {item.state === "paused" ? (
          <MenuItem icon={Play} label="Resume" onSelect={() => list.resume(item.id)} />
        ) : null}
        {running ? (
          <MenuItem icon={X} label="Cancel" onSelect={() => list.cancel(item.id)} />
        ) : null}
        {!running && !item.id.startsWith("pdf-") && /^https?:/i.test(item.url) ? (
          <MenuItem icon={RotateCcw} label="Download again" onSelect={() => again(item.url)} />
        ) : null}
        <MenuItem
          icon={Copy}
          label="Copy link"
          onSelect={() =>
            void navigator.clipboard
              .writeText(item.url)
              .catch(() => notify({ message: "The link couldn't be copied.", tone: "error" }))
          }
        />
        {running ? null : (
          <MenuItem
            icon={Trash2}
            label="Remove from list"
            danger
            onSelect={() => list.remove(item.id)}
          />
        )}
      </>
    );
  };
  return (
    <SavedPagesFrame title="Downloads" query={query} onQuery={setQuery} onClose={onClose}>
      {days.size ? (
        <RowGroupStack>
          {[...days].map(([day, items]) => (
            <RowGroupSection key={day} title={dayName(day)}>
              {items.map((item) => (
                <ListRow
                  key={item.id}
                  leading={File}
                  label={item.suggestedName}
                  description={detail(item)}
                  state={{ kind: "time", at: item.startedAt }}
                  onOpen={
                    item.state === "completed"
                      ? () => revealDownload(item.destinationPath)
                      : undefined
                  }
                  menuLabel={item.suggestedName}
                  menu={menu(item)}
                />
              ))}
            </RowGroupSection>
          ))}
          <div className="flex">
            <Button variant="quiet" onClick={list.clearCompleted}>
              Clear list
            </Button>
          </div>
        </RowGroupStack>
      ) : (
        <EmptyState title={words ? "Nothing matches" : "No downloads yet"} />
      )}
    </SavedPagesFrame>
  );
}
