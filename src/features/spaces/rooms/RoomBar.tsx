import { useState, type ReactNode } from "react";
import {
  Button,
  FaceStack,
  FramedBar,
  ListRow,
  Popover,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  RenameItemDialog,
  notify,
} from "@misty/ui";
import { PersonOrAgentFace, useTaskPeople } from "@/features/spaces/tasks/TaskFace";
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
            <PersonOrAgentFace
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

export function RoomBar(props: {
  spaceId: string;
  name: string;
  onRename?(name: string): Promise<void>;
  people: RoomPerson[];
  followingKey?: string | null;
  onFollow?(person: RoomPerson): void;
  children?: ReactNode;
}) {
  return (
    <FramedBar start={<RoomName name={props.name} onRename={props.onRename} />}>
      <RoomPresence
        spaceId={props.spaceId}
        people={props.people}
        followingKey={props.followingKey}
        onFollow={props.onFollow}
      />
      {props.children}
    </FramedBar>
  );
}
