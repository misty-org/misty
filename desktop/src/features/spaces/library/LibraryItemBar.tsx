import { Info, Library, Lock, Star, UsersRound } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  MenuItem,
  MenuTrigger,
  PathLine,
  RowActions,
} from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomOf } from "@/features/spaces/rooms/room_kinds";
import { useLibrary, type LibraryChrome } from "./LibraryProvider";
import { AccessRows, ItemIcon, ItemMenu } from "./LibraryMenus";
import { isShared, titleOf } from "./library_shelf";

/** The open page's own rows, asked for as the menu opens. */
const PageRows = ({ chrome }: { chrome: LibraryChrome }) => chrome.menu.current?.() ?? null;

/** Where the open page is, who can see it, and what one can do with it. */
export function LibraryItemBar(props: {
  item: Artifact;
  chrome: LibraryChrome;
  toolsRef(element: HTMLElement | null): void;
}) {
  const { item, chrome } = props;
  const { shelf, favorites, open, openHome, star } = useLibrary();
  const making = item.id.startsWith("pending_");
  const starred = favorites.includes(item.id);
  const shared = isShared(item);
  const book = shelf.bookOf(item);
  const path = book ? [book, item] : [item];
  return (
    <FramedBar
      className="lib-item-row group/row"
      aria-label="Page"
      start={
        <PathLine
          label="Where this is"
          className="flex-1"
          segments={[
            {
              id: "library",
              icon: <Library />,
              label: "Library",
              onSelect: openHome,
            },
            ...path.map((each) => ({
              id: each.id,
              icon: <ItemIcon item={each} />,
              label: titleOf(each),
              onSelect: () => open(each),
            })),
          ]}
        />
      }
    >
      <span ref={props.toolsRef} className="flex items-center gap-1" />
      {making ? null : (
        <>
          <DropdownMenu>
            <MenuTrigger
              label="Who can see this"
              value={shared ? "Shared" : "Private"}
              icon={shared ? UsersRound : Lock}
            />
            <DropdownMenuContent align="end">
              <AccessRows item={item} />
            </DropdownMenuContent>
          </DropdownMenu>
          <IconButton
            label={starred ? "Remove from favorites" : "Add to favorites"}
            aria-pressed={starred}
            onClick={() => star(item)}
          >
            <Star className={starred ? "fill-tone-amber text-tone-amber" : undefined} />
          </IconButton>
          <RowActions label="Page actions">
            <ItemMenu
              item={item}
              more={
                roomOf(item) === "page" ? (
                  <PageRows chrome={chrome} />
                ) : (
                  <MenuItem
                    icon={Info}
                    label={chrome.panel === "details" ? "Hide details" : "Details and versions"}
                    onSelect={() => chrome.setPanel(chrome.panel === "details" ? null : "details")}
                  />
                )
              }
            />
          </RowActions>
        </>
      )}
    </FramedBar>
  );
}
