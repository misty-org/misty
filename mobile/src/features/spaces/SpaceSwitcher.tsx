import { spaceCan } from "@misty/live/spaces/spaceRights";
import { afterSheet, BottomSheet, Button, Icon, OptionRow } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { CirclePlus, Settings2, UserPlus } from "lucide-react-native";
import { useShallow } from "zustand/react/shallow";
import { useState } from "react";
import { View } from "react-native";
import { unreadIn, useChats } from "@/state/chatStore";
import { useNotices } from "@/state/noticeStore";
import { useSpaces } from "@/state/spaceStore";
import { goHome } from "@/app/shell/goHome";
import type { PagesNavigation } from "@/app/shell/pages";
import { Invitations } from "./Invitations";
import { InviteSheet } from "./InviteSheet";
import { NewSpaceSheet } from "./NewSpaceSheet";
import { SpaceFace } from "./SpaceFace";

/** The one place the open Space is switched, with what the person was asked to join. */
export function SpaceSwitcher({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const { spaces, spaceId, chats, openSpace } = useChats(
    useShallow((state) => ({
      spaces: state.spaces,
      spaceId: state.spaceId,
      chats: state.chats,
      openSpace: state.openSpace,
    })),
  );
  const records = useSpaces((state) => state.records);
  const mutedSpaces = useNotices((state) => state.mutedSpaces);
  const [sheet, setSheet] = useState<"new" | "invite">();
  const space = records?.[spaceId]?.space;
  const next = (step: typeof sheet) => {
    onClose();
    afterSheet(() => setSheet(step));
  };
  const close = () => setSheet(undefined);
  const leave = () => {
    onClose();
    // Beside the list on an iPad, the open page is from the Space that was left.
    goHome(navigation);
  };
  return (
    <>
      <BottomSheet
        open={open}
        onClose={onClose}
        title="Spaces"
        footer={
          <Button
            size="lg"
            variant="secondary"
            label="Cancel"
            onPress={onClose}
            className="mx-3 mt-2"
          />
        }
      >
        <View className="gap-0.5">
          <View className="px-3 pb-1">
            <Invitations onJoined={leave} onLeave={onClose} />
          </View>
          {spaces.map((item) => {
            const unread = unreadIn(
              chats.filter((chat) => chat.spaceId === item.id),
              mutedSpaces,
            );
            return (
              <OptionRow
                key={item.id}
                label={item.name}
                mark={<SpaceFace space={records?.[item.id]?.space ?? item} />}
                detail={unread ? `${unread} unread` : undefined}
                selected={item.id === spaceId}
                onPress={() => {
                  if (item.id === spaceId) return onClose();
                  openSpace(item.id);
                  leave();
                }}
              />
            );
          })}
          <View className="mx-4 my-1.5 border-b-[0.5px] border-charcoal-border-strong" />
          {space ? (
            <OptionRow
              label="Space settings"
              mark={<Icon icon={Settings2} color="cream-muted" />}
              onPress={() => {
                onClose();
                navigation.navigate("Space", { id: spaceId });
              }}
            />
          ) : null}
          {space && spaceCan(space, "space.invite") ? (
            <OptionRow
              label="Invite people"
              mark={<Icon icon={UserPlus} color="cream-muted" />}
              onPress={() => next("invite")}
            />
          ) : null}
          <OptionRow
            label="New Space"
            mark={<Icon icon={CirclePlus} color="cream-muted" />}
            onPress={() => next("new")}
          />
        </View>
      </BottomSheet>
      <InviteSheet spaceId={spaceId} open={sheet === "invite"} onClose={close} />
      <NewSpaceSheet open={sheet === "new"} onClose={close} />
    </>
  );
}
