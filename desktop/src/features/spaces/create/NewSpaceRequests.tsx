import { lazyPart } from "@/shared/lib/LazyPart";
import { useEffect } from "react";
import { newSpaceEvent } from "@/shared/lib/new_space";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useCreateSpaceDialog } from "./use_create_space_dialog";

const CreateSpaceDialog = lazyPart(() =>
  import("./CreateSpaceDialog").then((module) => module.CreateSpaceDialog),
);

export function NewSpaceRequests() {
  const createSpace = useSpacesStore((state) => state.createSpace);
  const clearError = useSpacesStore((state) => state.clearError);
  const dialog = useCreateSpaceDialog({ createSpace, clearError });
  const { start } = dialog;
  useEffect(() => {
    const open = () => start();
    window.addEventListener(newSpaceEvent, open);
    return () => window.removeEventListener(newSpaceEvent, open);
  }, [start]);
  return <CreateSpaceDialog dialog={dialog} />;
}
