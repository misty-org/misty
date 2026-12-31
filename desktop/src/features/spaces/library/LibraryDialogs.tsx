import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  RenameItemDialog,
} from "@misty-ui/desktop";
import { askAccess } from "@misty/work/files/libraryAccess";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifactEvents";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { useLibrary } from "./LibraryProvider";
import { announceRenamed, fileNameFor } from "./libraryNames";
import { kindName, titleOf } from "./libraryShelf";

/** A change of who can see something, waiting for a yes. */
export interface Asking {
  item: Artifact;
  opens: boolean;
  /** The notebook it moves to, `null` when it moves out of one, left out when it stays. */
  to?: Artifact | null;
  yes(): void;
}

function questionOf({ item, opens, to }: Asking, inside: Artifact[], me: string, space: string) {
  return askAccess({
    title: titleOf(item),
    notebook: item.notebook === true,
    opens,
    to: to ? titleOf(to) : to === null && item.notebook_id ? null : undefined,
    kept: inside.filter((page) => !page.shared && page.created_by === me).length,
    theirs: inside.filter((page) => page.created_by !== me).length,
    space,
  });
}

export function LibraryDialogs(props: {
  asking: Asking | null;
  onAnswered(): void;
  renaming: Artifact | null;
  onRenamed(): void;
}) {
  const { asking, renaming } = props;
  const { shelf, spaceName } = useLibrary();
  const question =
    asking &&
    questionOf(
      asking,
      asking.item.notebook ? shelf.pagesIn(asking.item.id) : [],
      shelf.me,
      spaceName,
    );
  return (
    <>
      <AlertDialog
        open={asking !== null}
        onOpenChange={(open) => {
          if (!open) props.onAnswered();
        }}
      >
        {asking && question ? (
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>{question.title}</AlertDialogTitle>
              <AlertDialogDescription>{question.body}</AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <AlertDialogAction
                onClick={() => {
                  asking.yes();
                  props.onAnswered();
                }}
              >
                {question.confirm}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        ) : null}
      </AlertDialog>
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title={`Rename ${kindName(renaming).toLowerCase()}`}
          initialName={titleOf(renaming)}
          onConfirm={async (title) => {
            const saved = await artifactsAPI.rename(
              renaming.space_id,
              renaming.id,
              fileNameFor(renaming.name, title),
            );
            announceArtifact(saved);
            announceRenamed(saved);
          }}
          onClose={props.onRenamed}
        />
      ) : null}
    </>
  );
}
