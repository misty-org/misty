import {
  transferExpiryLabel,
  type SharedWorkspaceTransfer,
} from "@misty/live/spaces/sharedWorkspaceAccess";
import type { SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";
import { Button, ButtonPair, Notice, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { me } from "@/state/chatStore";
import { reasonOf } from "@/state/reason";
import { useShared } from "@/state/sharedStore";
import { say } from "@/features/settings/notices/passing";
import { nameTo, usePersonOf } from "./people";

/** Shows an incoming or outgoing pending ownership transfer for a shared workspace. */
export function SharedTransferBanner({
  workspace,
  transfer,
  onReview,
  onChanged,
}: {
  workspace: SharedWorkspace;
  transfer: SharedWorkspaceTransfer;
  onReview?: () => void;
  onChanged?: () => void;
}) {
  const personOf = usePersonOf();
  const [busy, setBusy] = useState<"accept" | "decline" | "cancel">();
  const [problem, setProblem] = useState<string>();
  const { respondTransfer } = useShared.getState();

  const resolveName = (id: string | undefined, fallback: string | undefined, empty: string) => {
    const known = id ? nameTo(personOf(id)) : "Someone";
    if (known !== "Someone") return known;
    return fallback || empty;
  };
  const fromName =
    transfer.from_user_id === me
      ? "You"
      : resolveName(transfer.from_user_id, transfer.from_username, "Someone");
  const targetName = transfer.to_team_id
    ? transfer.to_team_name || "the chosen team"
    : transfer.to_user_id === me
      ? "you"
      : resolveName(transfer.to_user_id, transfer.to_username, "the recipient");
  const expiry = transferExpiryLabel(transfer.expires_at, Date.now());

  const headline = transfer.can_accept
    ? transfer.to_team_id
      ? `${fromName} asked ${targetName} to take over this workspace`
      : `${fromName} asked you to take over this workspace`
    : transfer.can_cancel
      ? `Waiting for ${targetName} to accept ownership`
      : `Ownership transfer to ${targetName} is pending`;

  const detail = transfer.can_accept
    ? `Accepting transfers conversation history and shared branch setup, and narrows access to ${targetName}. ${expiry}.`
    : `The workspace stays editable until accepted. ${expiry}.`;

  const act = async (action: "accept" | "decline" | "cancel") => {
    if (busy) return;
    setBusy(action);
    setProblem(undefined);
    try {
      await respondTransfer(workspace.space_id, transfer.id, action);
      say({
        id: `transfer-${action}-${transfer.id}`,
        message:
          action === "accept"
            ? `Ownership of “${workspace.name}” transferred`
            : action === "decline"
              ? "Transfer request declined"
              : "Transfer request canceled",
      });
      onChanged?.();
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(undefined);
    }
  };

  return (
    <View className="mx-3 gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
      <View className="gap-1">
        <Text weight="medium" tone="bright">
          {headline}
        </Text>
        <Text size="meta" tone="muted">
          {detail}
        </Text>
        {transfer.message ? <Text size="meta">{transfer.message}</Text> : null}
      </View>
      {problem ? <Notice tone="error" message={problem} /> : null}
      {transfer.can_accept ? (
        <ButtonPair>
          <Button
            variant="secondary"
            label="Decline"
            busy={busy === "decline"}
            disabled={Boolean(busy)}
            onPress={() => void act("decline")}
          />
          <Button
            variant="primary"
            label="Accept"
            busy={busy === "accept"}
            disabled={Boolean(busy)}
            onPress={() => void act("accept")}
          />
        </ButtonPair>
      ) : transfer.can_cancel ? (
        <View className="flex-row gap-2">
          <Button
            variant="secondary"
            label="Cancel request"
            busy={busy === "cancel"}
            disabled={Boolean(busy)}
            onPress={() => void act("cancel")}
          />
          {onReview ? (
            <Button variant="quiet" label="Details" disabled={Boolean(busy)} onPress={onReview} />
          ) : null}
        </View>
      ) : onReview ? (
        <View className="flex-row">
          <Button variant="quiet" label="Details" onPress={onReview} />
        </View>
      ) : null}
    </View>
  );
}
