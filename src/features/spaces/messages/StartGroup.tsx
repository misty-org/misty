import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  ListRow,
  RowGroup,
  SearchField,
  Text,
} from "@misty/ui";
import { useState } from "react";
import { SocialFace } from "./SocialFace";
import type { SocialPerson } from "./social_api";

export function StartGroup({
  people,
  busy,
  close,
  create,
}: {
  people: SocialPerson[];
  busy: boolean;
  close: () => void;
  create: (ids: string[], name: string, confirmed: boolean) => Promise<void>;
}) {
  const [selected, setSelected] = useState<string[]>([]);
  const [title, setTitle] = useState("");
  const [query, setQuery] = useState("");
  const ids = selected.filter((id) => people.some((person) => person.user_id === id));
  const search = query.trim().replace(/^@/, "").toLowerCase();
  const visible = people.filter((person) => person.username.toLowerCase().includes(search));
  const group = ids.length > 1;
  const full = ids.length >= 23;
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v && !busy) close();
      }}
    >
      <DialogContent layout="scroll" size="sm">
        <DialogHeader>
          <DialogTitle>{group ? "New group" : "New message"}</DialogTitle>
          <DialogDescription>
            {group
              ? "New members see the full history, files and reactions. Private Library links need permission."
              : "Choose one person, or several to make a group."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid auto-rows-max gap-2">
          <SearchField
            aria-label="Search recipients"
            placeholder="Search people"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            disabled={busy}
          />
          {group && (
            <Input
              aria-label="Group name"
              placeholder="Group name"
              value={title}
              disabled={busy}
              onChange={(e) => setTitle(e.target.value)}
            />
          )}
          {ids.length > 0 && (
            <Text role="status" size="meta" tone="muted" wrap>
              {full
                ? "Group limit reached. Remove someone to add another person."
                : `${ids.length} selected`}{" "}
              {people
                .filter((person) => ids.includes(person.user_id))
                .map((person) => person.username)
                .join(", ")}
            </Text>
          )}
          {!visible.length && <Text tone="muted">No matching people</Text>}
          {visible.length > 0 && (
            <RowGroup>
              {visible.map((person) => {
                const picked = ids.includes(person.user_id);
                return (
                  <ListRow
                    key={person.user_id}
                    leading={<SocialFace person={person} size="sm" />}
                    label={person.username}
                    checked={picked}
                    disabled={busy || (!picked && full)}
                    onOpen={() =>
                      setSelected(
                        picked
                          ? ids.filter((id) => id !== person.user_id)
                          : [...ids, person.user_id],
                      )
                    }
                  />
                );
              })}
            </RowGroup>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={close} disabled={busy}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={!ids.length || busy}
            onClick={() => void create(ids, title, group)}
          >
            {group ? "Create group" : "Start chat"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
