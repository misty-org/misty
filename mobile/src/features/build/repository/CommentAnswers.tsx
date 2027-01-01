import {
  commentCanSave,
  reactions,
  type CommentReactionSummary,
  type GithubCommentChange,
  type ReactionKind,
  type ReviewReactionAction,
} from "@misty-ui/shared/review";
import { ActionSheet, ConfirmSheet, Field, IconButton, ReactionChip, Text } from "@misty-ui/mobile";
import { Pencil, SmilePlus, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";

const given = (summary: CommentReactionSummary, kind: ReactionKind) =>
  summary.items.find((item) => item.content === kind);

/** What people answered a comment with, and what its writer can do to it. */
export function CommentAnswers({
  id,
  body: written,
  summary,
  canUpdate,
  canDelete,
  where,
  onReact,
  onChange,
}: {
  id: string;
  body: string;
  summary: CommentReactionSummary;
  canUpdate?: boolean;
  canDelete?: boolean;
  /** Who else sees it go, such as "the issue". */
  where: string;
  onReact: (change: Omit<ReviewReactionAction, "kind">) => Promise<unknown>;
  onChange: (change: GithubCommentChange) => Promise<unknown>;
}) {
  const [sheet, setSheet] = useState<"react" | "edit" | "delete">();
  const [body, setBody] = useState("");
  const { doing, problem, run } = useDoing();
  const base = { commentId: id, revision: summary.revision };
  const react = (content: ReactionKind) =>
    void run(content, () =>
      onReact({ ...base, content, reacted: !given(summary, content)?.viewerHasReacted }),
    );
  const close = () => setSheet(undefined);
  return (
    <View className="gap-1.5">
      <View className="flex-row flex-wrap items-center gap-1.5">
        {reactions.map(([kind, mark]) => {
          const found = given(summary, kind);
          return found?.count ? (
            <ReactionChip
              key={kind}
              emoji={mark}
              count={found.count}
              mine={found.viewerHasReacted}
              onToggle={() => doing || react(kind)}
            />
          ) : null;
        })}
        <IconButton
          label="React"
          icon={SmilePlus}
          disabled={Boolean(doing)}
          onPress={() => setSheet("react")}
        />
        {canUpdate ? (
          <IconButton
            label="Edit comment"
            icon={Pencil}
            onPress={() => {
              setBody(written);
              setSheet("edit");
            }}
          />
        ) : null}
        {canDelete ? (
          <IconButton label="Delete comment" icon={Trash2} onPress={() => setSheet("delete")} />
        ) : null}
      </View>
      {problem ? (
        <Text size="meta" tone="danger">
          {problem}
        </Text>
      ) : null}
      <ActionSheet
        open={sheet === "react"}
        onClose={close}
        label={`React as @${summary.viewer}`}
        rows={reactions.map(([kind, mark, name]) => ({
          label: `${mark}  ${name.charAt(0).toUpperCase()}${name.slice(1)}`,
          selected: Boolean(given(summary, kind)?.viewerHasReacted),
          onPress: () => react(kind),
        }))}
      />
      <ConfirmSheet
        open={sheet === "edit"}
        onClose={close}
        title="Edit comment"
        confirm="Save"
        disabled={!commentCanSave(body, written)}
        onConfirm={() => onChange({ kind: "edit", ...base, body: body.trim() })}
      >
        <Field
          multiline
          label="Comment"
          value={body}
          onChangeText={setBody}
          className="max-h-64 min-h-24"
        />
      </ConfirmSheet>
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title="Delete this comment?"
        body={`It goes for good, for everyone who can see ${where}.`}
        confirm="Delete"
        danger
        onConfirm={() => onChange({ kind: "delete", ...base })}
      />
    </View>
  );
}
