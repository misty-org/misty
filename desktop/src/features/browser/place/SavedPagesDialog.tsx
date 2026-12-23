import { Pencil, Star, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  ListRow,
  MenuItem,
  PaneLoading,
  RenameItemDialog,
  RowGroup,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  useConfirmDelete,
} from "@misty/ui";
import { pageLabel } from "@/features/browser/webviews/page_label";
import { openAddress } from "./browser_actions";
import { changeLibrary, useBrowserLibrary, useBrowserTabs, type SavedSite } from "./browser_tabs";
import { SiteMark } from "./SiteMark";
import { forgetVisits, listVisits, type Visit } from "./suggestions";
import { shownAddress } from "./web_address";

const pageSize = 100;

export function dayOf(time: number) {
  return new Date(time).setHours(0, 0, 0, 0);
}

export function dayName(day: number) {
  const today = dayOf(Date.now());
  if (day === today) return "Today";
  if (day === dayOf(today - 1)) return "Yesterday";
  return new Date(day).toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
  });
}

/** A searchable list over the page, shared by history, bookmarks, downloads and open tabs. */
export function SavedPagesFrame(props: {
  title: string;
  query: string;
  onQuery(query: string): void;
  onClose(): void;
  children: React.ReactNode;
}) {
  return (
    <Dialog open onOpenChange={(next) => !next && props.onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{props.title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex min-h-96 flex-col gap-3">
            <SearchField
              aria-label={`Search ${props.title.toLowerCase()}`}
              placeholder={`Search ${props.title.toLowerCase()}`}
              value={props.query}
              onChange={(event) => props.onQuery(event.target.value)}
            />
            {props.children}
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

export function HistoryDialog({ onClose }: { onClose(): void }) {
  const [query, setQuery] = useState("");
  const [visits, setVisits] = useState<Visit[] | null>(null);
  const [more, setMore] = useState(false);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const { confirm, dialog } = useConfirmDelete();
  useEffect(() => {
    let current = true;
    setFailed(false);
    void listVisits(query.trim()).then(
      (rows) => {
        if (!current) return;
        setVisits(rows);
        setMore(rows.length === pageSize);
      },
      () => current && setFailed(true),
    );
    return () => {
      current = false;
    };
  }, [query, attempt]);
  const days = new Map<number, Visit[]>();
  for (const visit of visits ?? []) {
    const day = dayOf(visit.lastVisit);
    days.set(day, [...(days.get(day) ?? []), visit]);
  }
  const showMore = () =>
    void listVisits(query.trim(), visits?.at(-1)?.lastVisit).then(
      (rows) => {
        setVisits((current) => [...(current ?? []), ...rows]);
        setMore(rows.length === pageSize);
      },
      () => setFailed(true),
    );
  const forget = (url: string) => {
    setVisits((current) => current?.filter((visit) => visit.url !== url) ?? null);
    void forgetVisits(url).catch(() => setFailed(true));
  };
  const clear = () =>
    void confirm({
      title: "Clear all history?",
      what: "Every page you visited in Misty's Browser is removed from this computer.",
      confirmLabel: "Clear",
      onConfirm: async () => {
        await forgetVisits();
        setVisits([]);
        setMore(false);
      },
    });
  return (
    <SavedPagesFrame title="History" query={query} onQuery={setQuery} onClose={onClose}>
      {dialog}
      {failed ? (
        <ErrorState
          title="History couldn't load"
          action={{ label: "Try again", onClick: () => setAttempt((value) => value + 1) }}
        />
      ) : !visits ? (
        <PaneLoading inline label="Loading history" />
      ) : !visits.length ? (
        <EmptyState title={query.trim() ? "Nothing matches" : "No history yet"} />
      ) : (
        <RowGroupStack>
          {[...days].map(([day, rows]) => (
            <RowGroupSection key={day} title={dayName(day)}>
              {rows.map((visit) => (
                <ListRow
                  key={visit.url}
                  leading={<SiteMark url={visit.url} />}
                  label={pageLabel(visit.url, visit.title)}
                  description={shownAddress(visit.url)}
                  state={{ kind: "time", at: visit.lastVisit }}
                  onOpen={(event) => {
                    onClose();
                    openAddress(
                      visit.url,
                      event.metaKey || event.ctrlKey
                        ? {}
                        : { tab: useBrowserTabs.getState().active ?? undefined },
                    );
                  }}
                  menuLabel={pageLabel(visit.url, visit.title)}
                  menu={
                    <MenuItem
                      icon={Trash2}
                      label="Remove from history"
                      danger
                      onSelect={() => forget(visit.url)}
                    />
                  }
                />
              ))}
            </RowGroupSection>
          ))}
          <div className="flex justify-between gap-2">
            <Button variant="danger" onClick={clear}>
              Clear history
            </Button>
            {more ? (
              <Button variant="quiet" onClick={showMore}>
                Show more
              </Button>
            ) : null}
          </div>
        </RowGroupStack>
      )}
    </SavedPagesFrame>
  );
}

export function BookmarksDialog({ onClose }: { onClose(): void }) {
  const { bookmarks } = useBrowserLibrary();
  const [query, setQuery] = useState("");
  const [renaming, setRenaming] = useState<SavedSite | null>(null);
  const words = query.trim().toLowerCase();
  const shown = bookmarks.filter(
    (site) =>
      !words || site.title.toLowerCase().includes(words) || site.url.toLowerCase().includes(words),
  );
  const change = (next: (sites: SavedSite[]) => SavedSite[]) =>
    changeLibrary((library) => ({ ...library, bookmarks: next(library.bookmarks) }));
  return (
    <SavedPagesFrame title="Bookmarks" query={query} onQuery={setQuery} onClose={onClose}>
      {shown.length ? (
        <RowGroup>
          {shown.map((site) => (
            <ListRow
              key={site.id}
              leading={<SiteMark url={site.url} icon={site.icon} />}
              label={pageLabel(site.url, site.title)}
              description={shownAddress(site.url)}
              onOpen={(event) => {
                onClose();
                openAddress(
                  site.url,
                  event.metaKey || event.ctrlKey
                    ? {}
                    : { tab: useBrowserTabs.getState().active ?? undefined },
                );
              }}
              menuLabel={pageLabel(site.url, site.title)}
              menu={
                <>
                  <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(site)} />
                  <MenuItem
                    icon={Trash2}
                    label="Remove bookmark"
                    danger
                    onSelect={() => change((sites) => sites.filter((item) => item.id !== site.id))}
                  />
                </>
              }
            />
          ))}
        </RowGroup>
      ) : (
        <EmptyState
          icon={words ? undefined : Star}
          title={words ? "Nothing matches" : "No bookmarks yet"}
        />
      )}
      {renaming ? (
        <RenameItemDialog
          title="Rename bookmark"
          initialName={pageLabel(renaming.url, renaming.title)}
          onConfirm={async (title) =>
            change((sites) =>
              sites.map((site) => (site.id === renaming.id ? { ...site, title } : site)),
            )
          }
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </SavedPagesFrame>
  );
}
