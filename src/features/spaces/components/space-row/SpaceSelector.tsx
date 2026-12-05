import { useCallback, useEffect, useState, type ReactNode } from "react";
import { openManageAgentsEvent } from "@/shared/lib/open_manage_agents";
import type { Space } from "@/features/spaces/api/dto/entities";
import { DropdownMenu, DropdownMenuContent, MenuTrigger } from "@misty/ui";
import { spaceNavigationName } from "@/features/spaces/routes/default_space";
import { SpaceDialogs, type SpaceDialog } from "./SpaceDialogs";
import { SpaceSettingsItems } from "./SpaceMenuItems";
import { SpaceAvatar } from "@/features/spaces/components/SpaceAvatar";
import {
  canChangeSpacePicture,
  useSpacePictureEditor,
} from "@/features/spaces/components/UseSpacePictureEditor";

export function SpaceSelector({
  space,
  place = "spaces",
  spaces,
  pictureMark,
}: {
  space: Space;
  place?: "personal" | "spaces";
  spaces?: ReactNode;
  pictureMark?: ReactNode;
}) {
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const close = useCallback(() => setDialog(null), []);
  const name = place === "personal" ? "Personal" : spaceNavigationName(space);
  const picture = useSpacePictureEditor(space);
  useEffect(() => {
    const open = () => setDialog("agents");
    window.addEventListener(openManageAgentsEvent, open);
    return () => window.removeEventListener(openManageAgentsEvent, open);
  }, []);
  return (
    <div className="flex min-w-0 items-center">
      <DropdownMenu>
        <MenuTrigger
          heading
          label={name}
          value={name}
          mark={
            <span className="relative size-full">
              <SpaceAvatar space={space} className="size-full" />
              {pictureMark}
            </span>
          }
          markEdit={
            canChangeSpacePicture(space)
              ? { onEdit: picture.open, label: "Change picture", shape: "tile" }
              : undefined
          }
        />
        <DropdownMenuContent
          side="bottom"
          align="start"
          className="w-60 max-w-[calc(100vw-var(--spacing)*4)]"
        >
          <SpaceSettingsItems space={space} onDialog={setDialog} />
          {spaces}
        </DropdownMenuContent>
      </DropdownMenu>
      <SpaceDialogs space={space} open={dialog} onOpen={setDialog} onClose={close} />
      {picture.dialog}
    </div>
  );
}
