import { useMemo, useSyncExternalStore } from "react";
import { Link2 } from "lucide-react";
import type * as Y from "yjs";
import { pageFragment } from "@misty/ui/page/engine";
import {
  Button,
  LibraryFileBlock,
  ListRow,
  Popover,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  OnlyYouMark,
} from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { ItemIcon } from "@/features/spaces/library/LibraryMenus";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { isShared, titleOf } from "@/features/spaces/library/library_shelf";
import { blocksOf } from "./notebook_blocks";
import { useLinkedFrom } from "./page_links";

/** The pages of a notebook that have a block on its page, as one string that only changes with them. */
function useBlocks(doc: Y.Doc): Set<string> {
  const key = useSyncExternalStore(
    (change) => {
      const page = pageFragment(doc);
      page.observeDeep(change);
      return () => page.unobserveDeep(change);
    },
    () => [...blocksOf(doc)].sort().join(),
  );
  return useMemo(() => new Set(key.split(",")), [key]);
}

/** A notebook's pages that its own page has no block for: private ones, which a block would give
 *  away to everyone else, and ones whose block somebody took out. */
function OtherPages({ doc, notebook }: { doc: Y.Doc; notebook: Artifact }) {
  const { shelf, open } = useLibrary();
  const blocks = useBlocks(doc);
  const pages = shelf.pagesIn(notebook.id).filter((page) => !blocks.has(page.id));
  if (!pages.length) return null;
  return (
    <div className="grid pb-3">
      {pages.map((page) => (
        <LibraryFileBlock
          key={page.id}
          title={titleOf(page)}
          icon={<ItemIcon item={page} />}
          mark={isShared(notebook) && !isShared(page) ? <OnlyYouMark /> : undefined}
          onOpen={() => open(page)}
        />
      ))}
    </div>
  );
}

function LinkedFrom({ id }: { id: string }) {
  const { shelf, open } = useLibrary();
  const found = useLinkedFrom(id, shelf.items);
  if (!found.length) return null;
  return (
    <div className="-ml-2 pb-2">
      <Popover>
        <PopoverTrigger asChild>
          <Button variant="quiet" size="sm" icon={Link2}>
            {`Linked from ${found.length} ${found.length === 1 ? "page" : "pages"}`}
          </Button>
        </PopoverTrigger>
        <PopoverContent kind="panel" size="sm" align="start">
          <PopoverHeader title="Linked from" />
          <PopoverBody>
            <div className="grid gap-0.5">
              {found.map(({ page, quote }) => (
                <ListRow
                  key={page.id}
                  leading={<ItemIcon item={page} />}
                  label={titleOf(page)}
                  description={quote || undefined}
                  onOpen={() => open(page)}
                />
              ))}
            </div>
          </PopoverBody>
        </PopoverContent>
      </Popover>
    </div>
  );
}

/** What stands between a page's title and its text. */
export function PageUnder({ doc, artifact }: { doc: Y.Doc; artifact: Artifact }) {
  return (
    <>
      <LinkedFrom id={artifact.id} />
      {artifact.notebook ? <OtherPages doc={doc} notebook={artifact} /> : null}
    </>
  );
}
