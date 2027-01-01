import { useMemo, useSyncExternalStore } from "react";
import { Link2 } from "lucide-react";
import type * as Y from "yjs";
import { noteFragment } from "@features/spaces/note/noteEngine";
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
} from "@misty-ui/desktop";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { ItemIcon } from "@features/spaces/library/LibraryMenus";
import { useLibrary } from "@features/spaces/library/LibraryProvider";
import { isShared, titleOf } from "@features/spaces/library/libraryShelf";
import { blocksOf } from "./notebookBlocks";
import { useLinkedFrom } from "./noteLinks";

/** The notes of a notebook that have a block on its own note, as one string that only changes with them. */
function useBlocks(doc: Y.Doc): Set<string> {
  const key = useSyncExternalStore(
    (change) => {
      const note = noteFragment(doc);
      note.observeDeep(change);
      return () => note.unobserveDeep(change);
    },
    () => [...blocksOf(doc)].sort().join(),
  );
  return useMemo(() => new Set(key.split(",")), [key]);
}

/** What is nested under this note or notebook and has no inline block yet. */
function NestedChildren({ doc, parent }: { doc: Y.Doc; parent: Artifact }) {
  const { shelf, open } = useLibrary();
  const blocks = useBlocks(doc);
  const children = shelf.childrenOf(parent.id).filter((child) => !blocks.has(child.id));
  if (!children.length) return null;
  return (
    <div className="grid pb-3">
      {children.map((child) => (
        <LibraryFileBlock
          key={child.id}
          title={titleOf(child)}
          icon={<ItemIcon item={child} />}
          mark={isShared(parent) && !isShared(child) ? <OnlyYouMark /> : undefined}
          onOpen={() => open(child)}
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
            {`Linked from ${found.length} ${found.length === 1 ? "note" : "notes"}`}
          </Button>
        </PopoverTrigger>
        <PopoverContent kind="panel" size="sm" align="start">
          <PopoverHeader title="Linked from" />
          <PopoverBody>
            <div className="grid gap-0.5">
              {found.map(({ note, quote }) => (
                <ListRow
                  key={note.id}
                  leading={<ItemIcon item={note} />}
                  label={titleOf(note)}
                  description={quote || undefined}
                  onOpen={() => open(note)}
                />
              ))}
            </div>
          </PopoverBody>
        </PopoverContent>
      </Popover>
    </div>
  );
}

/** What stands between a note's title and its text. */
export function NoteUnder({ doc, artifact }: { doc: Y.Doc; artifact: Artifact }) {
  return (
    <>
      <LinkedFrom id={artifact.id} />
      <NestedChildren doc={doc} parent={artifact} />
    </>
  );
}
