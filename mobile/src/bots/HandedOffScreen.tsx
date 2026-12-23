import { delegationIsOpen, delegationStates } from "@misty/work/bots/delegations";
import type { BotDelegationApproval } from "@misty/work/bots/bot_records";
import type { ItemOf, RequestKind } from "@misty/work/turns/turn_item_types";
import { requestWords } from "@misty/work/turns/turn_body";
import { Badge, ConfirmSheet, EmptyState, IconButton, Markdown, Notice, PageHeader, Spinner, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Square } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";
import { ApprovalAsk } from "@/work/Asks";

const asked = ({ requestId, tool, summary }: BotDelegationApproval) =>
  ({
    type: "approval_request",
    requestId,
    kind: tool in requestWords ? (tool as RequestKind) : "permission",
    prompt: summary,
    options: [],
  }) as unknown as ItemOf<"approval_request">;

/** One piece of work a Bot handed to a workspace: what was asked, how it goes, and what it needs. */
export function HandedOffScreen({ route, navigation }: NativeStackScreenProps<Pages, "HandedOff">) {
  const record = useBots((state) => state.handed[route.params.id]);
  const computer = useStore((state) => state.computers.find((item) => item.id === record?.targetDeviceId));
  const { bottom } = useSafeAreaInsets();
  const [stopping, setStopping] = useState(false);
  if (!record)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Handed off" onBack={navigation.goBack} />
        <EmptyState title="This work is gone" />
      </View>
    );
  const { label, tone } = delegationStates[record.status];
  const going = delegationIsOpen(record);
  const approval = going ? record.pendingApprovals.find((item) => item.status === "pending") : undefined;
  const asleep = computer?.online ? undefined : `${record.targetDeviceName} is asleep or offline.`;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={record.targetWorkspaceName}
        line={`Handed off · ${record.targetDeviceName}`}
        onBack={navigation.goBack}
        actions={going ? <IconButton label="Stop this work" icon={Square} onPress={() => setStopping(true)} /> : undefined}
      />
      <ScrollView className="flex-1" contentContainerClassName="gap-4 px-4 pt-4" contentContainerStyle={{ paddingBottom: approval ? 18 : bottom + 18 }}>
        <Text selectable size="body" tone="bright">{record.prompt}</Text>
        <Badge label={label} tone={tone} />
        {record.needsReview ? <Notice message={`Misty lost sight of this work for a while. Check in ${record.targetWorkspaceName} how it ended.`} /> : null}
        {record.output ? <Markdown text={record.output} /> : null}
        {record.error ? <Notice tone="error" message={record.error} /> : null}
        {going && !approval && !record.needsReview ? <Spinner label="Working" /> : null}
      </ScrollView>
      {approval ? (
        <View style={{ paddingBottom: Math.max(bottom, 13.5) }}>
          <ApprovalAsk
            key={approval.requestId}
            item={asked(approval)}
            unreachable={asleep && `${asleep} You can answer when it’s back.`}
            onAnswer={async (answer) => {
              if (answer.kind === "approval") await useBots.getState().answer(record.delegationId, approval.requestId, answer.answer.decision, answer.answer.note);
            }}
          />
        </View>
      ) : null}
      <ConfirmSheet
        open={stopping}
        onClose={() => setStopping(false)}
        title="Stop this work?"
        body="The agent stops where it is. What it changed in the workspace stays."
        confirm="Stop"
        danger
        onConfirm={() => useBots.getState().cancel(record.delegationId)}
      />
    </View>
  );
}
