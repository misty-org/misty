import { lazyPart } from "@/shared/lib/LazyPart";
import type { ReactNode } from "react";
import { useCreateSpaceDialog } from "./use_create_space_dialog";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";

const CreateSpaceDialog = lazyPart(() =>
  import("./CreateSpaceDialog").then((module) => module.CreateSpaceDialog),
);

export function GlobalCreateSpaceDialog(props: {
  children: (openCreateSpaceDialog: () => void) => ReactNode;
}) {
  const createSpace = useSpacesStore((state) => state.createSpace);
  const clearError = useSpacesStore((state) => state.clearError);
  const dialog = useCreateSpaceDialog({ createSpace, clearError });

  return (
    <>
      {props.children(dialog.start)}
      <CreateSpaceDialog dialog={dialog} />
    </>
  );
}
