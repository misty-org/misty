import { useState } from "react";
import { Plus } from "lucide-react";
import { MenuCheckItem, MenuItem, MenuSeparator, TagDot, tagToneName } from "@misty-ui/desktop";
import type { FinderTag } from "@/features/file-access";
import type { FileActions } from "@/features/file-manager/fileActions";
import { FINDER_COLORS } from "@/features/file-manager/views/finderColors";
import type { FileItem } from "@/features/file-manager/model";

/** The tags a menu gives items or takes off them. It stays open, so several can go one by one. */
export function TagRows({
  current,
  tags,
  actions,
}: {
  /** The items as they are now, which may have changed since the menu opened. */
  current(): FileItem[];
  tags: FinderTag[];
  actions: Pick<FileActions, "tag" | "newTag">;
}) {
  /** What was chosen here, which the folder shows only once it is read again. */
  const [chosen, setChosen] = useState<Partial<Record<string, boolean>>>({});
  const items = current();
  const mark = (name: string, on: boolean | undefined) =>
    setChosen((now) => ({ ...now, [name]: on }));
  const choices = tags.length ? tags : FINDER_COLORS;
  return (
    <>
      {choices.map((tag) => {
        const on =
          chosen[tag.name] ??
          items.every((item) => item.tags.some((other) => other.name === tag.name));
        return (
          <MenuCheckItem
            key={tag.name}
            icon={<TagDot color={tag.color} label={tagToneName(tag.color)} />}
            label={tag.name}
            checked={on}
            onCheckedChange={() => {
              mark(tag.name, !on);
              void actions.tag(current(), tag, !on).then((done) => {
                if (!done) mark(tag.name, undefined);
              });
            }}
          />
        );
      })}
      <MenuSeparator />
      <MenuItem icon={Plus} label="New tag" onSelect={() => actions.newTag(current())} />
    </>
  );
}
