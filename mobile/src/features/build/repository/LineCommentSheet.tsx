import type { DiffLineRef, PRLineDraft } from "@misty-ui/shared/review";
import { reviewExcerpt, reviewLines } from "@misty-ui/shared/review";
import { BottomSheet, Button, ButtonPair, ChoiceGroup, Field, Text } from "@misty-ui/mobile";
import { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { useDoing } from "@/state/asked";
import { phoneWord } from "@/app/shell/thisPhone";

/** Writes about lines of a pull request: a comment for everyone, or a note that stays on this phone. */
export function LineCommentSheet({
  open,
  path,
  patch,
  line: from,
  provider,
  batch,
  onClose,
  onPost,
  onKeep,
}: {
  open: boolean;
  path: string;
  patch: string;
  line: DiffLineRef;
  provider: "GitHub" | "GitLab";
  /** It is held with others that go out together. */
  batch?: boolean;
  onClose: () => void;
  /** Left out once the pull request is closed. */
  onPost?: (draft: PRLineDraft) => Promise<unknown>;
  onKeep?: (draft: PRLineDraft) => void;
}) {
  const [left, setLeft] = useState(from.side === "old");
  const [first, setFirst] = useState(String(from.line));
  const [last, setLast] = useState("");
  const [body, setBody] = useState("");
  const { doing, problem, run } = useDoing();
  const sides = useMemo(
    () => ({ old: reviewLines(patch, true), new: reviewLines(patch, false) }),
    [patch],
  );
  const startLine = Number(first);
  const line = Number(last || first);
  const excerpt = reviewExcerpt(left ? sides.old : sides.new, startLine, line);
  const ready = Boolean(body.trim()) && excerpt !== undefined;
  const draft = (): PRLineDraft => ({
    path,
    left,
    line,
    startLine: startLine === line ? undefined : startLine,
    body: body.trim(),
  });
  const act = (name: string, work: (draft: PRLineDraft) => unknown) =>
    void run(name, async () => {
      await work(draft());
      onClose();
    });
  const post = batch ? "Add to review" : `Post to ${provider}`;
  return (
    <BottomSheet
      open={open}
      onClose={() => !doing && onClose()}
      title="Comment on lines"
      footer={
        onPost && onKeep ? (
          <ButtonPair className="px-3 pt-4">
            <Button
              size="lg"
              label="Keep private note"
              disabled={!ready || Boolean(doing)}
              onPress={() => act("keep", onKeep)}
            />
            <Button
              size="lg"
              variant="primary"
              label={post}
              busy={doing === "post"}
              disabled={!ready}
              onPress={() => act("post", onPost)}
            />
          </ButtonPair>
        ) : (
          <ButtonPair className="px-3 pt-4">
            <Button
              size="lg"
              variant="quiet"
              label="Cancel"
              disabled={Boolean(doing)}
              onPress={onClose}
            />
            {onPost ? (
              <Button
                size="lg"
                variant="primary"
                label={post}
                busy={doing === "post"}
                disabled={!ready}
                onPress={() => act("post", onPost)}
              />
            ) : null}
          </ButtonPair>
        )
      }
    >
      <View className="gap-4 px-3">
        <Text size="meta" tone="muted" className="px-1">
          {path}
        </Text>
        {sides.old.size && sides.new.size ? (
          <ChoiceGroup
            label="Version"
            value={left ? "old" : "new"}
            options={[
              { value: "old", label: "Original" },
              { value: "new", label: "Modified" },
            ]}
            onChange={(side) => setLeft(side === "old")}
          />
        ) : null}
        <View className="flex-row gap-3">
          <View className="flex-1">
            <Field
              label="Line"
              keyboardType="number-pad"
              value={first}
              onChangeText={(text) => setFirst(text.replace(/\D/g, ""))}
            />
          </View>
          {provider === "GitHub" ? (
            <View className="flex-1">
              <Field
                label="Through line (optional)"
                keyboardType="number-pad"
                value={last}
                onChangeText={(text) => setLast(text.replace(/\D/g, ""))}
              />
            </View>
          ) : null}
        </View>
        {excerpt === undefined ? (
          <Text size="meta" tone="danger" className="px-1">
            Choose lines in a single visible change on this side.
          </Text>
        ) : (
          <ScrollView
            nestedScrollEnabled
            className="max-h-40 rounded-md border-[0.5px] border-charcoal-border-strong bg-charcoal-bg px-3 py-2"
          >
            <Text mono size="caption">
              {excerpt || " "}
            </Text>
          </ScrollView>
        )}
        <Field
          label="Comment"
          multiline
          value={body}
          onChangeText={setBody}
          editable={!doing}
          className="max-h-48 min-h-24"
        />
        {onKeep ? (
          <Text
            size="meta"
            tone="muted"
            className="px-1"
          >{`A private note stays in this review on your ${phoneWord}. ${provider} doesn’t see it.`}</Text>
        ) : null}
        {problem ? (
          <Text size="meta" tone="danger" className="px-1">
            {problem}
          </Text>
        ) : null}
      </View>
    </BottomSheet>
  );
}
