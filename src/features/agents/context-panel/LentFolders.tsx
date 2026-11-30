import { CalendarClock, CircleSlash } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ListRow, MenuItem, notify, RowGroupSection } from "@misty/ui";
import { disk, type FolderGrant } from "@/features/files";

const until = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

function line(grant: FolderGrant) {
  const access = grant.caps === "read_write" ? "Read and change" : "Read";
  return `${access}, until ${until.format(new Date(grant.expiresAt))}`;
}

export function LentFolders({ agentId }: { agentId: string }) {
  const [grants, setGrants] = useState<FolderGrant[]>([]);
  const load = useCallback(() => {
    void disk.folderGrants(agentId).then(setGrants, () => undefined);
  }, [agentId]);
  useEffect(load, [load]);

  if (!grants.length) return null;
  const act = (work: Promise<unknown>, failed: string) =>
    void work.then(load, (cause: unknown) =>
      notify({ message: cause instanceof Error ? cause.message : failed, tone: "error" }),
    );

  return (
    <RowGroupSection title="Lent folders" count={grants.length}>
      {grants.map((grant) => (
        <ListRow
          key={grant.id}
          label={nameOf(grant.root)}
          description={line(grant)}
          menu={
            <>
              <MenuItem
                icon={CalendarClock}
                label={grant.kind === "standing" ? "Extend 30 days" : "Extend an hour"}
                onSelect={() =>
                  act(disk.extendFolderGrant(grant.id), "The grant couldn't be extended.")
                }
              />
              <MenuItem
                icon={CircleSlash}
                label="Revoke"
                onSelect={() =>
                  act(disk.revokeFolderGrant(grant.id), "The grant couldn't be revoked.")
                }
              />
            </>
          }
        />
      ))}
    </RowGroupSection>
  );
}
