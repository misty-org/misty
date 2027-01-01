import { afterSheet, ActionSheet, ConfirmSheet, Field, FileKindMark, Icon } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import * as Sharing from "expo-sharing";
import { File, Paths } from "expo-file-system";
import {
  Clock,
  Info,
  Library,
  Lock,
  MessageSquare,
  PencilLine,
  Plus,
  Share,
  ShieldCheck,
  Trash2,
  Upload,
  UsersRound,
} from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { reasonOf } from "@/state/reason";
import { latest, useLibrary, versionCount } from "@/state/libraryStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { usePermissions } from "@/state/permissionStore";
import { findPlaceRule, placeRuleSummary } from "@/features/account/permissions/PlaceRuleRow";
import { PlaceRuleSheet } from "@/features/account/permissions/RuleRows";
import type { PagesNavigation } from "@/app/shell/pages";
import { useAccount } from "@/state/accountStore";
import { useSpaces } from "@/state/spaceStore";
import { ArtifactCommentsSheet } from "./ArtifactCommentsSheet";
import { changeOf } from "./access";
import { contentsOf } from "./contents";
import { kindOf, renamed, shownWith, titleOf } from "./kinds";
import { NewFileSheet } from "./NewFileSheet";
import { useLibraryRights } from "./rights";
import { shelfOf } from "./shelf";
import { uploadVersion } from "./upload";

export type FileStep =
  "menu" | "comments" | "new" | "access" | "move" | "ask" | "rename" | "trash" | "rules";

/** Hands a copy to another app, under the name it has in the Library. */
export async function shareFile(file: LibraryFile, version = latest(file)) {
  const from = new File(await contentsOf(file, version));
  const copy = new File(Paths.cache, file.name.replace(/\//g, "-"));
  if (copy.exists) copy.delete();
  await from.copy(copy);
  await Sharing.shareAsync(copy.uri);
}

/** What can be done with a file: the menu, and the step picked in it. */
export function FileSheets({
  file,
  step,
  onStep,
  onProblem,
  onDeleted,
}: {
  file: LibraryFile;
  step?: FileStep;
  onStep: (step?: FileStep) => void;
  /** Says why something didn't work, or takes that back. */
  onProblem: (problem?: string) => void;
  onDeleted?: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { files, rename, trash, place } = useLibrary();
  const { canWrite, canDelete } = useLibraryRights(file.spaceId);
  const mine = useAccount((state) => state.account?.id);
  const space = useSpaces((state) => state.records?.[file.spaceId]?.space?.name) ?? "this Space";
  const permits = usePermissions((state) => state.permits[file.spaceId]);
  const shelf = useMemo(
    () => shelfOf(files.filter((item) => item.spaceId === file.spaceId)),
    [file.spaceId, files],
  );
  /** A change that needs a yes. */
  const [asking, setAsking] = useState<ReturnType<typeof changeOf>>();
  useEffect(() => {
    if (file.open && step === "menu") void usePermissions.getState().load(file.spaceId);
  }, [file.open, file.spaceId, step]);
  const placeRule = file.open
    ? findPlaceRule(permits, "page", file.id, file.notebookId)
    : undefined;
  const close = () => onStep(undefined);
  // iOS won't raise a sheet while another is leaving, so a step waits for the menu to go.
  const next = (to: FileStep) => afterSheet(() => onStep(to));
  const later = (work: () => Promise<unknown>) =>
    afterSheet(async () => {
      onProblem(undefined);
      await work().catch((reason: unknown) => onProblem(reasonOf(reason)));
    });
  const change = (wanted: Parameters<typeof changeOf>[0]["change"]) => {
    const made = changeOf({ file, change: wanted, shelf, mine, space });
    if (made.refused) return onProblem(made.refused);
    if (!made.question) return later(() => place(file.id, made.place));
    setAsking(made);
    next("ask");
  };
  const book = shelf.bookOf(file);
  const others = shelf.notebooks.filter((item) => item.id !== book?.id);
  const page = shownWith(file.name) === "page";
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={titleOf(file.name)}
        rows={[
          ...(file.notebook && canWrite
            ? [{ label: "New page in it", icon: Plus, onPress: () => next("new") }]
            : []),
          { label: "Comments", icon: MessageSquare, onPress: () => next("comments") },
          {
            label: "Details",
            icon: Info,
            onPress: () => navigation.navigate("FileDetails", { id: file.id }),
          },
          {
            label: "Activity",
            icon: Clock,
            detail: String(versionCount(file)),
            onPress: () => navigation.navigate("FileDetails", { id: file.id, tab: "activity" }),
          },
          ...(file.createdBy === mine
            ? [
                {
                  label: "Who can see it",
                  icon: file.open ? UsersRound : Lock,
                  detail: file.open ? "Shared" : "Only you",
                  onPress: () => next("access"),
                },
              ]
            : []),
          ...(placeRule
            ? [
                {
                  label: "Agent permits",
                  icon: ShieldCheck,
                  detail: placeRuleSummary(placeRule.document, placeRule.place),
                  onPress: () => next("rules"),
                },
              ]
            : []),
          ...(canWrite && !file.notebook && (others.length || book)
            ? [
                {
                  label: "Move to a notebook",
                  icon: Library,
                  detail: book ? titleOf(book.name) : undefined,
                  onPress: () => next("move"),
                },
              ]
            : []),
          ...(page
            ? []
            : [
                { label: "Share a copy", icon: Share, onPress: () => later(() => shareFile(file)) },
              ]),
          ...(canWrite
            ? [
                ...(page
                  ? []
                  : [
                      {
                        label: "Upload new version",
                        icon: Upload,
                        onPress: () => later(() => uploadVersion(file)),
                      },
                    ]),
                { label: "Rename", icon: PencilLine, onPress: () => next("rename") },
              ]
            : []),
          ...(canWrite && canDelete(file)
            ? [{ label: "Move to Trash", icon: Trash2, danger: true, onPress: () => next("trash") }]
            : []),
        ]}
      />
      <ArtifactCommentsSheet file={file} open={step === "comments"} onClose={close} />
      {file.notebook ? (
        <NewFileSheet
          open={step === "new"}
          notebook={file}
          onClose={close}
          onAdded={(id) => navigation.push("File", { id })}
        />
      ) : null}
      <ActionSheet
        open={step === "access"}
        onClose={close}
        label="Who can see it"
        rows={[
          {
            label: book ? `Same as ${titleOf(book.name)}` : `Everyone in ${space}`,
            detail: book ? (book.open ? "Shared" : "Private") : undefined,
            icon: book && !book.open ? Lock : UsersRound,
            selected: file.shared === true,
            onPress: () => file.shared || change({ shared: true }),
          },
          {
            label: "Only you",
            icon: Lock,
            selected: !file.shared,
            onPress: () => void (file.shared && change({ shared: false })),
          },
        ]}
      />
      <ActionSheet
        open={step === "move"}
        onClose={close}
        label={`Move ${titleOf(file.name)}`}
        rows={[
          ...others.map((item) => ({
            label: titleOf(item.name),
            face: <FileKindMark bare kind={kindOf(item.name)} emoji={item.icon} />,
            detail: item.open ? "Shared" : "Only you",
            onPress: () => change({ notebook: item }),
          })),
          ...(book
            ? [
                {
                  label: "No notebook",
                  face: <Icon icon={Library} size="detail" color="cream-muted" />,
                  onPress: () => change({ notebook: null, shared: file.open === true }),
                },
              ]
            : []),
        ]}
      />
      <ConfirmSheet
        open={step === "ask" && Boolean(asking?.question)}
        onClose={close}
        title={asking?.question?.title ?? ""}
        body={asking?.question?.body}
        confirm={asking?.question?.confirm ?? ""}
        onConfirm={() => asking && place(file.id, asking.place)}
      />
      <RenameSheet
        key={`${file.id}-${step === "rename"}`}
        open={step === "rename"}
        name={file.name}
        onClose={close}
        onRename={(name) => rename(file.id, name)}
      />
      <ConfirmSheet
        open={step === "trash"}
        onClose={close}
        title={`Move “${titleOf(file.name)}” to Trash?`}
        body={`${file.notebook ? "The pages in it go with it. " : ""}You can put it back for 30 days.`}
        confirm="Move to Trash"
        danger
        onConfirm={async () => {
          await trash(file.id);
          onDeleted?.();
        }}
      />
      {placeRule ? (
        <PlaceRuleSheet
          spaceId={file.spaceId}
          document={placeRule.document}
          place={step === "rules" ? placeRule.place : undefined}
          onEdit={(edit) =>
            void usePermissions.getState().change(file.spaceId, placeRule.document.page, edit)
          }
          onClose={close}
        />
      ) : null}
    </>
  );
}

function RenameSheet({
  open,
  name,
  onClose,
  onRename,
}: {
  open: boolean;
  name: string;
  onClose: () => void;
  onRename: (name: string) => Promise<void>;
}) {
  const [title, setTitle] = useState(titleOf(name));
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Rename"
      confirm="Rename"
      disabled={!title.trim()}
      onConfirm={() => onRename(renamed(name, title))}
    >
      {(submit) => (
        <Field
          autoFocus
          selectTextOnFocus
          label="Name"
          value={title}
          onChangeText={setTitle}
          onSubmitEditing={submit}
          returnKeyType="done"
        />
      )}
    </ConfirmSheet>
  );
}
