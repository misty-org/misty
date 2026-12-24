import { BottomSheet, Button, ButtonPair, DiffBlock, PaneLoading, Text } from "@misty/ui-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { documents } from "@/editor/documents";
import { useDoing } from "@/model/asked";
import { reasonOf } from "@/model/reason";

type Versions = Awaited<ReturnType<typeof documents.versionsOf>>;

/** A file changed in the same place on the computer and here. It shows what differs, and the person picks which text stays. */
export function SaveConflict({
  open,
  path,
  relative,
  computer,
  onClose,
}: {
  open: boolean;
  /** The open document. */
  path: string;
  relative: string;
  computer: string;
  onClose: () => void;
}) {
  const [versions, setVersions] = useState<Versions>();
  const [unread, setUnread] = useState<string>();
  const [tries, setTries] = useState(0);
  const { doing, problem, run } = useDoing();
  useEffect(() => {
    if (!open) return;
    let wanted = true;
    setVersions(undefined);
    setUnread(undefined);
    documents.versionsOf(path).then(
      (found) => wanted && setVersions(found),
      (error: unknown) => wanted && setUnread(reasonOf(error)),
    );
    return () => {
      wanted = false;
    };
  }, [open, path, tries]);
  const gone = versions?.theirs === null;
  const use = (what: "mine" | "theirs") =>
    run(what, async () => {
      if (!versions) return;
      const { mine, theirs, revision } = versions;
      const text = what === "mine" ? mine : (theirs ?? "").replace(/\r\n/g, "\n");
      documents.decide(path, theirs, revision, text);
      if (what === "mine" && !(await documents.save(path))) {
        const now = documents.get(path);
        // It changed once more, so there is something new to compare.
        if (now?.overlaps) return setTries((count) => count + 1);
        throw new Error(now?.problem ?? `${computer} can't be reached. What you wrote stays here until it can.`);
      }
      onClose();
    });
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={gone ? "This file was deleted on the computer" : "This file changed on the computer"}
      footer={
        <View className="gap-2 px-3 pt-3">
          {problem ? <Text size="meta" tone="danger" className="px-1">{problem}</Text> : null}
          <ButtonPair>
            {gone ? (
              <Button size="lg" variant="secondary" label="Not now" disabled={Boolean(doing)} onPress={onClose} />
            ) : (
              <Button size="lg" variant="secondary" label="Use the computer’s" busy={doing === "theirs"} disabled={!versions || Boolean(doing)} onPress={() => void use("theirs")} />
            )}
            <Button size="lg" variant={gone ? "primary" : "danger"} label={gone ? "Save it again" : "Replace with mine"} busy={doing === "mine"} disabled={!versions || Boolean(doing)} onPress={() => void use("mine")} />
          </ButtonPair>
        </View>
      }
    >
      <View className="gap-3">
        <Text tone="muted" className="px-4">
          {gone ? "What you wrote is still here. Saving makes the file again." : `Edits in different places were combined already. These are in the same place. Green is what you have here, and red is what ${computer} has instead.`}
        </Text>
        {versions ? (
          <View className="px-3">
            <DiffBlock input={{ path: relative, before: (versions.theirs ?? "").replace(/\r\n/g, "\n"), after: versions.mine }} />
          </View>
        ) : (
          <View className="h-40"><PaneLoading label="Reading the file" problem={unread} onRetry={() => setTries((count) => count + 1)} /></View>
        )}
      </View>
    </BottomSheet>
  );
}
