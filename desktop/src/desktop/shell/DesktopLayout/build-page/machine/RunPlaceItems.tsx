import { MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuSubmenu, Text } from "@misty-ui/desktop";
import type { MachineSize, RunPlace } from "@misty/work/build/machines";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { OWN_COMPUTER_LINE, sizeWords, TOO_BIG } from "./machineWords";
import { chooseRunPlace, placeName, placeOf } from "./runPlace";
import { tellFailure, useMachineChat, useMachineSizes, useMachineState } from "./useMachine";

const isPlace = (value: string): value is RunPlace => value in placeName;

/** Where a chat runs, as rows of the menu that opens from its place under the message box. */
export function RunPlaceItems({
  scope,
  thread,
  git,
  branch,
}: {
  scope: string;
  thread: BuildThread;
  /** A worktree needs a Git folder. */
  git: boolean;
  branch?: string;
}) {
  const chat = useMachineChat(thread);
  const { data: state, error } = useMachineState(chat, true);
  const { data: sizes } = useMachineSizes(chat.host, !chat.refused);
  const place = placeOf(thread.worktreeMode);
  const cannot =
    chat.refused ||
    (state ? (state.available ? "" : state.reason || `It can’t run on ${chat.hostName}`) : error) ||
    "";
  const choose = (next: RunPlace, size?: MachineSize) =>
    void chooseRunPlace(scope, thread, next, size).catch(tellFailure);

  return (
    <>
      <MenuRadioGroup
        // An existing worktree is picked in its own list, so neither choice here is on.
        value={thread.worktreeMode === "existing_worktree" ? "" : place}
        onValueChange={(next) => {
          if (isPlace(next)) choose(next);
        }}
      >
        <MenuRadioItem
          value="folder"
          label={branch ? `${placeName.folder} (${branch})` : placeName.folder}
        />
        <MenuRadioItem
          value="worktree"
          label={placeName.worktree}
          disabled={!git}
          reason="This folder doesn’t use Git"
        />
        <MenuRadioItem
          value="machine"
          label={placeName.machine}
          disabled={(Boolean(cannot) || !state) && place !== "machine"}
          reason={cannot || undefined}
        />
      </MenuRadioGroup>
      {place === "machine" && sizes ? (
        <MenuSubmenu label="Computer size">
          <MenuRadioGroup
            value={state?.size ?? ""}
            onValueChange={(next) => choose("machine", next as MachineSize)}
          >
            {sizes.sizes.map((info) => (
              <MenuRadioItem
                key={info.size}
                value={info.size}
                label={sizeWords(info)}
                disabled={!info.fits}
                reason={TOO_BIG}
              />
            ))}
          </MenuRadioGroup>
        </MenuSubmenu>
      ) : null}
      <MenuSeparator />
      <div className="max-w-72 px-2 py-1.5">
        <Text size="caption" tone="muted" wrap>
          {cannot ? `Its own computer: ${cannot}` : `Its own computer: ${OWN_COMPUTER_LINE}`}
        </Text>
      </div>
    </>
  );
}
