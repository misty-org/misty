import { useEffect, useRef, useState, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import {
  Button,
  FaceStack,
  FramedBar,
  FramedPage,
  ListRow,
  PlacedIn,
  Popover,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  RenameItemDialog,
  RowActions,
  SidePanel,
  notify,
} from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { ItemMenu } from "@/features/spaces/library/LibraryMenus";
import { useLibraryChrome, type LibraryPanel } from "@/features/spaces/library/LibraryProvider";
import { TaskPersonFace, useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import type { RoomPerson } from "./room_presence";

export function roomTitle(name: string): string {
  return name.replace(/\.[A-Za-z0-9]+$/, "") || name;
}

function RoomName({ name, onRename }: { name: string; onRename?(name: string): Promise<void> }) {
  const [renaming, setRenaming] = useState(false);
  const extension = /\.[A-Za-z0-9]+$/.exec(name)?.[0] ?? "";
  if (!onRename)
    return (
      <Button variant="quiet" disabled>
        {roomTitle(name)}
      </Button>
    );
  return (
    <>
      <Button
        variant="quiet"
        onClick={() => setRenaming(true)}
        aria-label={`Rename ${roomTitle(name)}`}
      >
        {roomTitle(name)}
      </Button>
      {renaming ? (
        <RenameItemDialog
          key={name}
          title="Rename"
          initialName={roomTitle(name)}
          onConfirm={async (next) => {
            const wanted = next.endsWith(extension) ? next : `${next}${extension}`;
            try {
              await onRename(wanted);
            } catch (cause) {
              notify({
                message: cause instanceof Error ? cause.message : "It couldn't be renamed.",
                tone: "error",
              });
              throw cause;
            }
          }}
          onClose={() => setRenaming(false)}
        />
      ) : null}
    </>
  );
}

export function RoomPresence({
  spaceId,
  people,
  followingKey,
  onFollow,
}: {
  spaceId: string;
  people: RoomPerson[];
  followingKey?: string | null;
  onFollow?(person: RoomPerson): void;
}) {
  const known = useTaskPeople(spaceId);
  const [open, setOpen] = useState(false);
  if (!people.length) return null;
  const byKey = new Map(people.map((p) => [p.key, p]));
  const stack = (
    <FaceStack
      people={people.map((person) => {
        const following = followingKey === person.key;
        const tip = onFollow
          ? following
            ? `Following ${person.name}, click to stop`
            : `${person.name}, click to follow`
          : person.name;
        return {
          id: person.key,
          name: tip,
          face: (
            <TaskPersonFace
              {...(person.userId ? { userId: person.userId } : {})}
              {...(person.agentId ? { agentId: person.agentId } : {})}
              people={known}
              size="sm"
            />
          ),
        };
      })}
      label={`${people.length} here`}
      onSelect={
        onFollow
          ? (id) => {
              const found = byKey.get(id);
              if (found) onFollow(found);
            }
          : undefined
      }
      most={6}
    />
  );
  if (!onFollow || people.length <= 6) return stack;
  return (
    <div className="flex items-center gap-1">
      {stack}
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button variant="quiet" size="sm" aria-label="People here">
            {`+${people.length - 6}`}
          </Button>
        </PopoverTrigger>
        <PopoverContent kind="panel" size="sm" align="end">
          <PopoverHeader title="People here" />
          <PopoverBody>
            <div className="grid gap-1">
              {people.map((person) => (
                <ListRow
                  key={person.key}
                  label={person.name}
                  description={followingKey === person.key ? "Following" : "Editing"}
                  selected={followingKey === person.key}
                  onOpen={() => {
                    onFollow(person);
                    setOpen(false);
                  }}
                />
              ))}
            </div>
          </PopoverBody>
        </PopoverContent>
      </Popover>
    </div>
  );
}

/** What a page shows beside itself: its comments, its history. */
export interface RoomSide {
  id: LibraryPanel;
  name: string;
  icon: LucideIcon;
  content: ReactNode;
}

/** The side panel that is open, kept by the Library where there is one. */
export function useRoomPanel() {
  const chrome = useLibraryChrome();
  const own = useState<LibraryPanel | null>(null);
  return chrome ? ([chrome.panel, chrome.setPanel] as const) : own;
}

/** An open file with who is here and its tools. In the Library they join the bar over it; on a phone
 *  it has a bar of its own. */
export function RoomFrame(props: {
  spaceId: string;
  name: string;
  /** The open file, for its menu on a phone. */
  item?: Artifact;
  onRename?(name: string): Promise<void>;
  people: RoomPerson[];
  followingKey?: string | null;
  onFollow?(person: RoomPerson): void;
  tools?: ReactNode;
  /** Its own rows in the menu of what one can do with it. */
  menu?(): ReactNode;
  side?: RoomSide | null;
  onCloseSide?(): void;
  children: ReactNode;
}) {
  const chrome = useLibraryChrome();
  const menu = useRef(props.menu);
  menu.current = props.menu;
  const rows = chrome?.menu;
  useEffect(() => {
    if (!rows) return;
    const own = () => menu.current?.() ?? null;
    rows.current = own;
    return () => {
      if (rows.current === own) rows.current = null;
    };
  }, [rows]);
  const tools = (
    <>
      <RoomPresence
        spaceId={props.spaceId}
        people={props.people}
        followingKey={props.followingKey}
        onFollow={props.onFollow}
      />
      {props.tools}
    </>
  );
  const { side } = props;
  const panel = side ? (
    <SidePanel
      key={side.id}
      label={`${side.name} of ${roomTitle(props.name)}`}
      name={side.name}
      icon={side.icon}
      onClose={() => props.onCloseSide?.()}
    >
      {side.content}
    </SidePanel>
  ) : null;
  if (chrome)
    return (
      <>
        <PlacedIn place={chrome.bar}>{tools}</PlacedIn>
        <PlacedIn place={chrome.side}>{panel}</PlacedIn>
        {props.children}
      </>
    );
  return (
    <FramedPage
      header={
        <FramedBar
          start={
            <div className="flex min-w-0 items-center gap-1.5">
              <MobileBackSlot />
              <RoomName name={props.name} onRename={props.onRename} />
            </div>
          }
        >
          {tools}
          {props.item ? (
            <RowActions label="Page actions">
              <ItemMenu item={props.item} more={props.menu?.()} />
            </RowActions>
          ) : null}
        </FramedBar>
      }
      end={
        panel && side
          ? {
              id: side.id,
              label: "Resize the side panel",
              width: 340,
              narrow: "cover",
              content: panel,
              onClose: props.onCloseSide,
            }
          : null
      }
    >
      {props.children}
    </FramedPage>
  );
}
