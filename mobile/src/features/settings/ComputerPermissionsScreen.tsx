import { askApp } from "@misty/agent-kit/host/appRequests";
import type {
  AgentFolder,
  ComputerRequests,
  RememberedApproval,
} from "@misty/agent-kit/host/computerRequests";
import {
  ConfirmSheet,
  EmptyState,
  GroupRow,
  PaneLoading,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { agoText } from "@/features/account/words";
import type { Pages } from "@/app/shell/pages";
import { folderAccessNames } from "./computerWords";
import { SettingsPage } from "./SettingsPage";
import { useAsked } from "./useAsked";

type Taking = {
  title: string;
  body: string;
  what: ComputerRequests["computer.permissions.forget"]["args"];
};
const approval = ({ id, agent, label }: RememberedApproval): Taking => ({
  title: "Take this approval back?",
  body: `${agent} asks again before: ${label}.`,
  what: { approval: id },
});
const folder = ({ agentId, agent, path }: AgentFolder): Taking => ({
  title: "Take this folder back?",
  body: `${agent} asks again before it opens ${path}. If it is working there now, it stops.`,
  what: { agentId, path },
});

/** What agents on a computer may do without asking. It can be taken back here, and is given only on that computer. */
export function ComputerPermissionsScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ComputerPermissions">) {
  const { id } = route.params;
  const ask = useCallback(() => askApp(id, "computer.permissions", {}), [id]);
  const { value, problem, reload } = useAsked(ask);
  const [taking, setTaking] = useState<Taking>();
  const [asked, setAsked] = useState(false);
  const take = (next: Taking) => {
    setTaking(next);
    setAsked(true);
  };
  return (
    <SettingsPage title="Approvals and folders" onBack={navigation.goBack}>
      {!value ? (
        <PaneLoading
          label="Reading what agents may do"
          problem={problem}
          onRetry={() => void reload()}
        />
      ) : !value.approvals.length && !value.folders.length ? (
        <EmptyState
          title="Agents ask about everything"
          line="What you let them remember on that computer shows here."
        />
      ) : (
        <>
          {value.approvals.length ? (
            <View>
              <SectionHeading title="Remembered approvals" />
              <RowGroup>
                {value.approvals.map((item) => (
                  <GroupRow
                    key={item.id}
                    acts
                    label={item.label}
                    line={`${item.agent}, ${item.lastUsedAt ? `last used ${agoText(Date.parse(item.lastUsedAt))}` : "not used yet"}`}
                    onPress={() => take(approval(item))}
                  />
                ))}
              </RowGroup>
            </View>
          ) : null}
          {value.folders.length ? (
            <View>
              <SectionHeading title="Folders" />
              <RowGroup>
                {value.folders.map((item) => (
                  <GroupRow
                    key={`${item.agentId} ${item.path}`}
                    acts
                    label={item.path}
                    line={[item.agent, folderAccessNames[item.allowed]].join(", ")}
                    onPress={() => take(folder(item))}
                  />
                ))}
              </RowGroup>
            </View>
          ) : null}
        </>
      )}
      <ConfirmSheet
        danger
        open={asked}
        onClose={() => setAsked(false)}
        title={taking?.title ?? ""}
        body={taking?.body}
        confirm="Take back"
        onConfirm={async () => {
          if (taking) await askApp(id, "computer.permissions.forget", taking.what);
          await reload();
        }}
      />
    </SettingsPage>
  );
}
