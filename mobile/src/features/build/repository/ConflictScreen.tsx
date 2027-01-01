import {
  actionLabels,
  conflictLabels,
  findGitConflictBlocks,
  getConflictResolutions,
  type BlockChoice,
  type ConflictResolution,
  type GitConflictFile,
} from "@misty-ui/shared/review";
import { Badge, Button, ButtonPair, ChoiceGroup, cn, Notice, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";

const choices: { value: BlockChoice; label: string }[] = [
  { value: "Current", label: "Current" },
  { value: "Incoming", label: "Incoming" },
  { value: "Both", label: "Both" },
];

/** Picks what a file keeps where two branches changed the same lines, then stages it. */
export function ConflictScreen({ route, navigation }: NativeStackScreenProps<Pages, "Conflict">) {
  const { workspaceId, path } = route.params;
  const { computer } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "git.conflict", { workspace: workspaceId, path });
  const slash = path.lastIndexOf("/");
  return (
    <AskedPage
      title={path.slice(slash + 1)}
      line={path.slice(0, Math.max(0, slash)) || undefined}
      onBack={navigation.goBack}
      label="Reading the conflict"
      computer={computer}
      asked={asked}
    >
      {(file) => (
        <ResolveConflict
          key={file.revision}
          file={file}
          onResolve={async (resolution, chosen) => {
            await askWorkspace(workspaceId, "git.conflict.resolve", {
              path,
              revision: file.revision,
              resolution,
              choices: chosen.length ? chosen : undefined,
            });
            navigation.goBack();
          }}
        />
      )}
    </AskedPage>
  );
}

function ResolveConflict({
  file,
  onResolve,
}: {
  file: GitConflictFile;
  onResolve: (resolution: ConflictResolution, choices: BlockChoice[]) => Promise<unknown>;
}) {
  const { bottom } = useSafeAreaInsets();
  const blocks = useMemo(
    () => (file.text === null ? [] : findGitConflictBlocks(file.text, "file")),
    [file.text],
  );
  const [picked, setPicked] = useState<(BlockChoice | undefined)[]>(() =>
    blocks.map(() => undefined),
  );
  const { doing, problem, run } = useDoing();
  const left = picked.filter((choice) => !choice).length;
  const ways = getConflictResolutions(file);
  const resolve = (resolution: ConflictResolution) =>
    void run(resolution, () =>
      onResolve(
        resolution,
        picked.filter((choice) => choice !== undefined),
      ),
    );
  return (
    <>
      <ScrollView className="flex-1" contentContainerClassName="gap-4 p-3">
        <View className="flex-row items-center gap-2 px-1">
          <Badge label={conflictLabels[file.kind]} tone="red" />
          <Text size="meta" tone="muted" className="min-w-0 flex-1">
            {blocks.length
              ? blocks.length === 1
                ? "1 conflict"
                : `${blocks.length} conflicts`
              : file.text === null
                ? "The file is gone"
                : "No marked conflicts in this file"}
          </Text>
        </View>
        {blocks.map((block, index) => {
          const choice = picked[index];
          return (
            <View key={block.startLine} className="gap-2 rounded-xl bg-row-hover p-2">
              <Text size="meta" tone="muted" className="px-1">{`Line ${block.startLine}`}</Text>
              <Side title="Current" lines={block.current} dim={choice === "Incoming"} />
              <Side title="Incoming" lines={block.incoming} dim={choice === "Current"} />
              <ChoiceGroup<BlockChoice>
                label={`Keep for line ${block.startLine}`}
                value={choice}
                options={choices}
                onChange={(value) => setPicked(picked.with(index, value))}
              />
            </View>
          );
        })}
      </ScrollView>
      <View
        style={{ paddingBottom: Math.max(bottom, 13.5) }}
        className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5"
      >
        {problem ? <Notice tone="error" message={problem} /> : null}
        {left ? (
          <Text size="meta" tone="muted" className="px-1">
            {left === 1
              ? "Choose what to keep for 1 more."
              : `Choose what to keep for ${left} more.`}
          </Text>
        ) : null}
        <ButtonPair>
          {ways.map((way, index) => (
            <Button
              key={way}
              size="lg"
              variant={
                index === ways.length - 1 && way !== "keep_deletion"
                  ? "primary"
                  : way === "keep_deletion"
                    ? "danger"
                    : "secondary"
              }
              label={way === "mark_resolved" ? "Resolve and stage" : actionLabels[way]}
              busy={doing === way}
              disabled={Boolean(doing) || (way === "mark_resolved" && left > 0)}
              onPress={() => resolve(way)}
            />
          ))}
        </ButtonPair>
      </View>
    </>
  );
}

function Side({ title, lines, dim }: { title: string; lines: readonly string[]; dim: boolean }) {
  return (
    <View
      accessible
      accessibilityLabel={`${title}: ${lines.join("\n") || "nothing"}`}
      className={cn(
        "gap-1 overflow-hidden rounded-lg border-[0.5px] border-charcoal-border-strong bg-charcoal-bg px-2.5 py-2",
        dim && "opacity-40",
      )}
    >
      <Text size="caption" tone="muted" weight="medium">
        {title}
      </Text>
      <Text mono size="caption">
        {lines.map((line) => line.replaceAll("\t", "  ")).join("\n") || "Nothing"}
      </Text>
    </View>
  );
}
