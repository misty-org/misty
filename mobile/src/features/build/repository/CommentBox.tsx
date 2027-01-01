import { IconButton, Notice, Spinner, TextField } from "@misty-ui/mobile";
import { ArrowUp } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";

/** Writes a comment under an issue or a pull request. What was typed stays when it can't be posted. */
export function CommentBox({ onPost }: { onPost: (body: string) => Promise<unknown> }) {
  const [text, setText] = useState("");
  const { doing, problem, run } = useDoing();
  const send = () =>
    void run("comment", async () => {
      await onPost(text.trim());
      setText("");
    });
  return (
    <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
      {problem ? <Notice tone="error" message={problem} /> : null}
      <View className="flex-row items-end gap-2">
        <TextField
          multiline
          label="Leave a comment"
          value={text}
          onChangeText={setText}
          editable={!doing}
          className="max-h-32 flex-1"
        />
        <View className="min-h-10 justify-center">
          {doing ? (
            <View className="size-8 items-center justify-center">
              <Spinner label="Posting" />
            </View>
          ) : (
            <IconButton
              label="Post comment"
              icon={ArrowUp}
              variant={text.trim() ? "primary" : "secondary"}
              disabled={!text.trim()}
              onPress={send}
            />
          )}
        </View>
      </View>
    </View>
  );
}
