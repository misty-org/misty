import { BottomSheet, Button, ButtonPair, DiffBlock, PaneLoading, Text } from "@misty-ui/mobile";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { reasonOf } from "@/model/reason";

export type Version = { text: string; revision: string };

/** The file changed on the computer after it was opened here. It shows what differs, and the person picks which text stays. */
export function SaveConflict({
  path,
  computer,
  mine,
  read,
  onClose,
  onTheirs,
  onMine,
}: {
  path: string;
  computer: string;
  /** What is written here, while there is a conflict. */
  mine?: string;
  read: () => Promise<Version>;
  onClose: () => void;
  onTheirs: (theirs: Version) => void;
  onMine: (theirs: Version, mine: string) => Promise<unknown>;
}) {
  const [theirs, setTheirs] = useState<Version>();
  const [unread, setUnread] = useState<string>();
  const { doing, problem, run } = useDoing();
  const open = mine !== undefined;
  // What the sheet shows stays while it leaves.
  const [shown, setShown] = useState(mine);
  if (open && mine !== shown) setShown(mine);
  const load = useCallback(() => {
    setTheirs(undefined);
    setUnread(undefined);
    read().then(setTheirs, (reason: unknown) => setUnread(reasonOf(reason)));
    // Each conflict reads the file once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (open) load();
  }, [load, open]);
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="This file changed on the computer"
      footer={
        <View className="gap-2 px-3 pt-3">
          {problem ? (
            <Text size="meta" tone="danger" className="px-1">
              {problem}
            </Text>
          ) : null}
          <ButtonPair>
            <Button
              size="lg"
              variant="secondary"
              label={`Use ${computer}’s`}
              disabled={!theirs || Boolean(doing)}
              onPress={() => theirs && onTheirs(theirs)}
            />
            <Button
              size="lg"
              variant="danger"
              label="Replace with mine"
              busy={doing === "mine"}
              disabled={!theirs}
              onPress={() =>
                theirs && shown !== undefined && void run("mine", () => onMine(theirs, shown))
              }
            />
          </ButtonPair>
        </View>
      }
    >
      <View className="gap-3">
        <Text tone="muted" className="px-4">
          Nothing was saved yet. Green is what you wrote here, and red is what {computer} has
          instead.
        </Text>
        {theirs ? (
          <View className="px-3">
            <DiffBlock input={{ path, before: theirs.text, after: shown ?? "" }} />
          </View>
        ) : (
          <View className="h-40">
            <PaneLoading label="Reading the file" problem={unread} onRetry={load} />
          </View>
        )}
      </View>
    </BottomSheet>
  );
}
