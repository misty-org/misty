import { useEffect, useState } from "react";
import { Combine, EyeOff, Pencil } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavList,
  RenameItemDialog,
} from "@misty/ui";
import { peopleApi, type FacePerson } from "@/features/files";
import { personTone } from "@/shared/lib/person_tone";
import type { FilesPlace } from "./model";
import { PlaceRow } from "./SidebarRows";
import { personName, usePeople } from "./use_people";

const initials = (person: FacePerson) =>
  person.name
    ? person.name
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((word) => word[0]?.toUpperCase())
        .join("")
    : "?";

function PersonRow({
  person,
  others,
  current,
  onGo,
}: {
  person: FacePerson;
  others: FacePerson[];
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const [naming, setNaming] = useState(false);
  const act = usePeople((state) => state.act);
  const name = personName(person);
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <div>
            <PlaceRow
              place={{ kind: "person", id: person.id, name }}
              current={current}
              mark={
                <Avatar size="glyph" tone={personTone(person.id)}>
                  <AvatarFallback>{initials(person)}</AvatarFallback>
                </Avatar>
              }
              label={name}
              end={String(person.count)}
              onGo={onGo}
            />
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MenuItem
            icon={Pencil}
            label={person.name ? "Rename" : "Add a name"}
            onSelect={() => setNaming(true)}
          />
          {others.length ? (
            <MenuSubmenu icon={Combine} label="Same person as">
              {others.map((other) => (
                <MenuItem
                  key={other.id}
                  label={personName(other)}
                  onSelect={() =>
                    act(peopleApi.merge(other.id, [person.id]), "These couldn't be put together.")
                  }
                />
              ))}
            </MenuSubmenu>
          ) : null}
          <MenuSeparator />
          <MenuItem
            icon={EyeOff}
            label="Hide"
            onSelect={() => act(peopleApi.hide(person.id, true), "This person couldn't be hidden.")}
          />
        </ContextMenuContent>
      </ContextMenu>
      {naming ? (
        <RenameItemDialog
          title={person.name ? "Rename" : "Add a name"}
          initialName={person.name}
          onConfirm={async (next) => {
            await peopleApi.rename(person.id, next.trim());
            usePeople.getState().load();
          }}
          onClose={() => setNaming(false)}
        />
      ) : null}
    </>
  );
}

export function usePeopleShown() {
  const people = usePeople((state) => state.people);
  useEffect(() => {
    if (usePeople.getState().people === null) usePeople.getState().load();
  }, []);
  return (people ?? []).filter((person) => !person.hidden);
}

export function PeopleRows({
  current,
  onGo,
}: {
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const shown = usePeopleShown();
  const named = shown.filter((person) => person.name);
  return (
    <NavList>
      {shown.map((person) => (
        <PersonRow
          key={person.id}
          person={person}
          others={named.filter((other) => other.id !== person.id)}
          current={current}
          onGo={onGo}
        />
      ))}
    </NavList>
  );
}
