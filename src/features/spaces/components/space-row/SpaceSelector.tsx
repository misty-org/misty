import { useCallback, useState, type ReactNode } from "react";
import type { Space } from "@/features/spaces/api/dto/entities";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuTrigger,
  ProfileCardBanner,
  ProfileCardHeader,
  ProfileCardName,
} from "@misty/ui";
import { spaceNavigationName } from "@/features/spaces/routes/space_lifecycle";
import { SpaceDialogs, type SpaceDialog } from "./SpaceDialogs";
import { SpaceSettingsItems } from "./SpaceMenuItems";
import { SpaceAvatar, spaceTone } from "@/features/spaces/components/SpaceAvatar";
import {
  canChangeSpacePicture,
  useSpacePictureEditor,
} from "@/features/spaces/components/UseSpacePictureEditor";

function memberLine(count: number) {
  return count === 1 ? "1 member" : `${count} members`;
}

export function SpaceSelector({
  space,
  spaces,
  pictureMark,
}: {
  space: Space;
  spaces?: ReactNode;
  pictureMark?: ReactNode;
}) {
  const [dialog, setDialog] = useState<SpaceDialog>(null);
  const close = useCallback(() => setDialog(null), []);
  const name = spaceNavigationName(space);
  const picture = useSpacePictureEditor(space);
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
        />
        <DropdownMenuContent
          kind="card"
          side="bottom"
          align="start"
          className="max-w-[calc(100vw-var(--spacing)*4)]"
        >
          <ProfileCardBanner tone={spaceTone(space.id)} />
          <ProfileCardHeader
            face={
              <SpaceAvatar
                space={space}
                className="size-18 rounded-2xl"
                fallbackClassName="text-display"
              />
            }
            onFaceEdit={canChangeSpacePicture(space) ? picture.open : undefined}
            faceEditLabel="Change picture"
          />
          <ProfileCardName name={name} line={memberLine(space.member_count)} />
          <SpaceSettingsItems space={space} onDialog={setDialog} card />
          {spaces}
        </DropdownMenuContent>
      </DropdownMenu>
      <SpaceDialogs space={space} open={dialog} onClose={close} />
      {picture.dialog}
    </div>
  );
}
