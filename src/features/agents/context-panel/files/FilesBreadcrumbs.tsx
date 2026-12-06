import { ChevronRight, Folder, MoreHorizontal } from "lucide-react";
import { Fragment } from "react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuTrigger,
  OverflowFadeText,
  Text,
  SidePanelLead,
} from "@misty/ui";
import { fileName, useFilesStore } from "./files_store";
import { treeLineage } from "./paths";

const MOST_SHOWN = 2;

function goTo(dir: string) {
  const files = useFilesStore.getState();
  files.activateFile(null);
  files.selectPath(dir, true);
  void files.revealDir(dir);
}

function Between() {
  return (
    <Text bare tone="muted" className="inline-flex flex-none" aria-hidden>
      <ChevronRight />
    </Text>
  );
}

export function FilesBreadcrumbs(props: { folder: string }) {
  const root = useFilesStore((state) => state.root);
  const active = useFilesStore((state) => state.activeFilePath);
  const selected = useFilesStore((state) => state.selectedPath);
  const selectedIsDir = useFilesStore((state) => state.selectedIsDir);
  const here = root === props.folder ? (active ?? selected) : null;
  const isFile = active !== null || (selected !== null && !selectedIsDir);
  const lineage = (here && treeLineage(root, here)) || [root];
  const below = lineage.slice(1);
  const dirs = isFile ? below.slice(0, -1) : below;
  const file = isFile ? below[below.length - 1] : undefined;
  const folded = dirs.slice(0, Math.max(0, dirs.length - MOST_SHOWN));
  const shown = dirs.slice(folded.length);

  return (
    <nav aria-label="Folder path" className="flex min-w-0 flex-1 items-center gap-0.5">
      <SidePanelLead>
        <Button
          variant="quiet"
          size="sm"
          shrink
          aria-current={here === null || here === root ? "location" : undefined}
          onClick={() => goTo(props.folder)}
        >
          <OverflowFadeText full>{fileName(props.folder)}</OverflowFadeText>
        </Button>
      </SidePanelLead>
      {folded.length > 0 ? (
        <>
          <Between />
          <DropdownMenu>
            <MenuTrigger iconOnly size="sm" label="Folders above" icon={MoreHorizontal} />
            <DropdownMenuContent
              align="start"
              className="w-60 max-w-[calc(100vw-var(--spacing)*4)]"
            >
              {folded.map((dir) => (
                <MenuItem
                  key={dir}
                  icon={<Folder />}
                  label={fileName(dir)}
                  onSelect={() => goTo(dir)}
                />
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </>
      ) : null}
      {shown.map((dir) => (
        <Fragment key={dir}>
          <Between />
          <Button
            variant="quiet"
            size="sm"
            shrink
            aria-current={!file && dir === shown[shown.length - 1] ? "location" : undefined}
            onClick={() => goTo(dir)}
          >
            <OverflowFadeText full>{fileName(dir)}</OverflowFadeText>
          </Button>
        </Fragment>
      ))}
      {file ? (
        <>
          <Between />
          <Text size="control" tone="bright" className="min-w-0 px-1" aria-current="location">
            <OverflowFadeText full>{fileName(file)}</OverflowFadeText>
          </Text>
        </>
      ) : null}
    </nav>
  );
}
