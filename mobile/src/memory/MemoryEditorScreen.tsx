import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import { needsOriginCheck } from "@misty/work/memory/memory_tree";
import { formatMemoryProvenance, formatMoveDeadline } from "@misty/work/memory/memory_words";
import { afterSheet, Badge, Button, ButtonPair, ConfirmSheet, Field, FormBody, GroupRow, IconButton, Markdown, Notice, PageHeader, RowGroup, SectionHeading, Spinner, SwitchRow, Text } from "@misty/ui-native";
import { usePreventRemove, type NavigationAction } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Check, FolderInput, History, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { currentUserId, useChats } from "@/model/chat_store";
import { useLoaded } from "@/model/loaded";
import { useMemory } from "@/model/memory_store";
import { useSpaces } from "@/model/space_store";
import type { Pages } from "@/shell/pages";
import { MoveSheet } from "./MoveSheet";
import { SpaceChoices } from "./SpaceChoices";
import { VersionsSheet } from "./VersionsSheet";

const nameOf = (path: string) => path.split("/").pop() || path;
const cleaned = (path: string) => {
  const clean = path.trim().replace(/^\/+/, "");
  return !clean || clean.endsWith(".md") ? clean : `${clean}.md`;
};

/** One memory file: a teammate's to read, or mine to write, check, share and move. */
export function MemoryEditorScreen({ route, navigation }: NativeStackScreenProps<Pages, "MemoryEditor">) {
  const { id, spaceId, prefix } = route.params ?? {};
  const file = useMemory((state) => (id ? state.files.find((item) => item.id === id) : undefined));
  const { problem, reload } = useLoaded(id ?? "", () => useMemory.getState().readFile(id ?? ""));
  if (id && !file)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Memory file" onBack={navigation.goBack} />
        {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: reload }} className="mx-3 mt-2" /> : <View className="items-center py-10"><Spinner label="Opening the file" /></View>}
      </View>
    );
  if (file && file.owner_user_id !== currentUserId()) return <TeammatesFile file={file} onBack={navigation.goBack} />;
  return <OwnFile file={file} spaceId={spaceId} prefix={prefix} navigation={navigation} />;
}

/** A teammate's public file. The Space's owner can take it back to private, and nobody can change it. */
function TeammatesFile({ file, onBack }: { file: MemoryFileRecord; onBack: () => void }) {
  const { bottom } = useSafeAreaInsets();
  const owns = useSpaces((state) => state.records?.[file.space_id ?? ""]?.space.role === "owner");
  const [asking, setAsking] = useState(false);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={nameOf(file.path)} line={file.path} onBack={onBack} />
      <ScrollView className="flex-1" contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
        <View className="flex-row flex-wrap items-center gap-2 px-4">
          <Badge label="Public" tone="green" />
          <Badge label="Read-only" />
          <Text size="caption" tone="muted">{`Version ${file.version}`}</Text>
        </View>
        <Text size="meta" tone="muted" className="px-4">{`By ${file.owner_display_name ?? "a teammate"}${file.source_detail ? `, from ${file.source_detail}` : ""}`}</Text>
        <View className="px-4">{file.content ? <Markdown text={file.content} /> : <Text tone="muted">This shared memory file is empty.</Text>}</View>
        {owns ? <Button label="Switch back to private" className="mx-3 self-start" onPress={() => setAsking(true)} /> : null}
      </ScrollView>
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title="Switch back to private?"
        body={`Only ${file.owner_display_name ?? "its owner"} can read it then, and only they can make it public again.`}
        confirm="Switch to private"
        onConfirm={async () => {
          await useMemory.getState().setPublic(file.id, false, file.version);
          onBack();
          void useMemory.getState().load();
        }}
      />
    </View>
  );
}

type OwnFileProps = Pick<NativeStackScreenProps<Pages, "MemoryEditor">, "navigation"> & { file?: MemoryFileRecord; spaceId?: string; prefix?: string };

function OwnFile({ file, spaceId: startSpace, prefix, navigation }: OwnFileProps) {
  const spaces = useChats((state) => state.spaces);
  const bots = useBots((state) => state.bots);
  // The version this page's words started from.
  const [base, setBase] = useState(file);
  const [spaceId, setSpaceId] = useState(startSpace ?? spaces[0]?.id ?? "");
  const [path, setPath] = useState(file?.path ?? (prefix ? `${prefix}/` : ""));
  const [content, setContent] = useState(file?.content ?? "");
  const [leaving, setLeaving] = useState<NavigationAction>();
  const [saved, setSaved] = useState(false);
  const [sheet, setSheet] = useState<"versions" | "trash" | "public" | "move">();
  const [now] = useState(() => Date.now());
  const { doing, problem, setProblem, run } = useDoing();
  const close = () => setSheet(undefined);

  const changed = base ? path !== base.path || content !== base.content : Boolean(content.trim());
  const show = (next: MemoryFileRecord) => {
    setBase(next);
    setPath(next.path);
    setContent(next.content);
  };
  // A Bot or another device saved a newer version. It is shown at once, unless words typed here would go.
  if (file && base && file.version !== base.version) {
    if (file.path === base.path && file.content === base.content) setBase(file);
    else if (!changed) show(file);
  }
  const newer = Boolean(file && base && file.version !== base.version && changed);
  const left = Boolean(file && (file.departed_at || !file.space_id));
  const spaceName = spaces.find((space) => space.id === (file ? file.space_id : spaceId))?.name ?? "this Space";
  const unchecked = Boolean(file && needsOriginCheck(file));

  usePreventRemove(changed && !saved, ({ data }: { data: { action: NavigationAction } }) => setLeaving(data.action));

  const save = () =>
    run("save", async () => {
      const target = cleaned(path);
      let current = file;
      if (current && target !== current.path) {
        current = await useMemory.getState().moveFile(current.id, { target_space_id: current.space_id ?? spaceId, target_path: target, expected_version: current.version });
        setBase(current);
        setPath(current.path);
      }
      if (!current || content !== current.content) {
        try {
          current = await useMemory.getState().writeFile({
            space_id: current?.space_id ?? spaceId,
            path: target,
            content,
            ...(current ? { expected_version: current.version } : {}),
            origin: "you",
          });
        } catch (reason) {
          // The newest version has to be here before the person can decide between the two.
          if (current) await useMemory.getState().readFile(current.id).catch(() => undefined);
          throw reason;
        }
      }
      show(current);
      if (!file) {
        setSaved(true);
        const { id } = current;
        // Once this page knows there is nothing unsaved, it lets go.
        afterSheet(() => navigation.replace("MemoryEditor", { id }));
      }
    });

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={file ? nameOf(file.path) : "New memory file"}
        line={file ? `Version ${file.version}, ${file.is_public ? "public" : "private"}` : undefined}
        onBack={navigation.goBack}
        actions={file ? <IconButton label="Version history" icon={History} onPress={() => setSheet("versions")} /> : undefined}
      />
      <FormBody
        contentStyle={{ paddingTop: 9, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} /> : null}
            {newer ? <Notice message="A newer version was saved while you were writing. Saving keeps yours on top, and the other stays in the version history." action={{ label: "Show the newer one", onPress: () => file && show(file) }} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={navigation.goBack} />
              <Button size="lg" variant="primary" label={file ? "Save changes" : "Create file"} busy={doing === "save"} disabled={!cleaned(path) || cleaned(path).endsWith("/.md") || !spaceId || left || Boolean(doing) || (Boolean(file) && !changed)} onPress={() => void save()} />
            </ButtonPair>
          </>
        }
      >
        {file ? (
          <View className="mx-3 gap-2.5 rounded-xl bg-row-hover p-3.5">
            <Text size="meta">{formatMemoryProvenance(file, (botId) => bots.find((bot) => bot.id === botId)?.name)}</Text>
            {file.origin !== "you" && !unchecked ? <Text size="caption" tone="muted">{`Checked at version ${file.checked_version}`}</Text> : null}
            {unchecked ? (
              <Button variant="primary" icon={Check} label="I checked this" className="self-start" busy={doing === "check"} disabled={Boolean(doing)} onPress={() => void run("check", () => useMemory.getState().checkFile(file.id, file.version))} />
            ) : null}
          </View>
        ) : null}
        {file && left ? (
          <Notice
            message={`The Space of this file is no longer active. ${formatMoveDeadline(file.move_deadline_at, now)}. Move it into another Space as private, or move it to the trash.`}
            action={{ label: "Move as private", onPress: () => setSheet("move") }}
            className="mx-3"
          />
        ) : null}
        {file && !left ? (
          <RowGroup note={file.is_public ? `Teammates and agents in ${spaceName} can read this.` : "Only you and your Bots can read this."}>
            <SwitchRow
              label="Public"
              on={file.is_public}
              disabled={Boolean(doing) || changed}
              onChange={(on) => (on ? setSheet("public") : void run("private", () => useMemory.getState().setPublic(file.id, false, file.version)))}
            />
          </RowGroup>
        ) : null}
        <View className="gap-4 px-3">
          <Field label="File path" hint="Slashes make folders, such as notes/setup.md" value={path} placeholder="notes/setup.md" editable={!left} autoCapitalize="none" autoCorrect={false} onChangeText={setPath} />
          <Field multiline label="Markdown content" value={content} placeholder="What should be remembered" editable={!left} onChangeText={setContent} className="min-h-48" />
        </View>
        {file ? (
          <RowGroup>
            {left ? null : <GroupRow icon={FolderInput} label="Move to another Space" value={spaceName} disabled={changed} onPress={() => setSheet("move")} />}
            <GroupRow icon={Trash2} label="Move to trash" danger onPress={() => setSheet("trash")} />
          </RowGroup>
        ) : (
          <View className="gap-1">
            <SectionHeading title="Space" />
            <SpaceChoices value={spaceId} onPick={setSpaceId} />
            <Text size="meta" tone="muted" className="px-4">New memory files start private to you and your Bots.</Text>
          </View>
        )}
      </FormBody>

      {file ? (
        <>
          <VersionsSheet open={sheet === "versions"} file={file} onClose={close} onRestored={show} />
          <MoveSheet open={sheet === "move"} file={file} onClose={close} onMoved={show} />
          <ConfirmSheet
            open={sheet === "public"}
            onClose={close}
            title="Make this memory file public?"
            body={`Teammates and agents in ${spaceName} can read this, and anyone who joins later. This shares exact version ${file.version} of “${file.path}”.`}
            confirm="Make public"
            onConfirm={() => useMemory.getState().setPublic(file.id, true, file.version)}
          />
          <ConfirmSheet
            open={sheet === "trash"}
            onClose={close}
            title={`Move “${file.path}” to the trash?`}
            body="You can restore it for 30 days. It comes back private."
            confirm="Move to trash"
            danger
            onConfirm={async () => {
              await useMemory.getState().trashFile(file.id, file.version);
              setSaved(true);
              afterSheet(navigation.goBack);
            }}
          />
        </>
      ) : null}
      <ConfirmSheet
        open={Boolean(leaving)}
        onClose={() => setLeaving(undefined)}
        title="Leave without saving?"
        body="What you wrote here will be lost."
        confirm="Leave"
        danger
        cancel="Keep writing"
        onConfirm={() => {
          if (leaving) navigation.dispatch(leaving);
        }}
      />
    </View>
  );
}
