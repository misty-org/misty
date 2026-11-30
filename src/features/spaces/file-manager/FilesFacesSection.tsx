import { useEffect } from "react";
import { Button, notify, useConfirmDelete } from "@misty/ui";
import { peopleApi } from "@/features/files";
import { askToFindFaces, useModelStore } from "@/features/models";
import {
  DesktopSettingsRow as SettingsRow,
  DesktopSettingsRowSkeleton,
  type SettingsContentProps,
} from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { messageOf } from "./format";
import { usePeople } from "./use_people";

export function FilesFacesSection(props: SettingsContentProps) {
  const models = useModelStore((state) => state.models);
  const { confirm, dialog } = useConfirmDelete();
  useEffect(() => {
    if (!useModelStore.getState().models) void useModelStore.getState().load();
  }, []);

  if (!models)
    return <DesktopSettingsRowSkeleton label="Find faces in pictures" control="switch" />;

  const faceModels = models.filter((model) => model.group === "faces");
  const using = faceModels.find((model) => model.inUse);
  const ready = faceModels.find((model) => model.installed);

  const toggle = (on: boolean) => {
    if (!on) {
      void useModelStore
        .getState()
        .use("faces", null)
        .catch(() =>
          notify({ message: "Finding faces couldn't be turned off. Try again.", tone: "error" }),
        );
      return;
    }
    if (ready) askToFindFaces(ready.id);
    else notify({ message: "Get a face model in Explore › Models first." });
  };

  const deleteAll = () =>
    void confirm({
      title: "Delete face data?",
      what:
        "Every face Misty found, what each looks like and the people it grouped them into are " +
        "deleted from this computer, and finding faces turns off. Your pictures stay as they are.",
      onConfirm: async () => {
        try {
          await peopleApi.deleteFaceData();
          usePeople.getState().load();
        } catch (cause) {
          notify({ message: messageOf(cause, "Face data couldn't be deleted."), tone: "error" });
        }
      },
    });

  return (
    <>
      <SettingsRow
        label="Find faces in pictures"
        description="On this computer only. Faces are never sent anywhere."
      >
        <SwitchControl checked={Boolean(using)} disabled={props.working} onChange={toggle} />
      </SettingsRow>
      <SettingsRow label="Delete face data">
        <Button variant="danger" disabled={props.working} onClick={deleteAll}>
          Delete
        </Button>
      </SettingsRow>
      {dialog}
    </>
  );
}
