import { pageWords, type RulePage } from "@misty/live/permissions/pageRules";
import {
  ChoiceGroup,
  GroupRow,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useCurrentSpace } from "@/state/chatStore";
import { usePermissions } from "@/state/permissionStore";
import { SettingsPage } from "@/features/settings/SettingsPage";
import type { Pages } from "@/app/shell/pages";
import { ruleSides, rulesTitle, type RuleSide } from "./ruleSides";
import { PageRuleRows, PlaceRuleSheet, RuleNotes, type Edit } from "./RuleRows";

const placesTitle: Partial<Record<RulePage, string>> = {
  social: "Channels",
  tasks: "Teams",
  library: "Notebooks and notes",
  work: "Shared workspaces",
};

/** What agents may read, change, remember and share on one page. Changes save themselves. */
export function AgentRulesScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "AgentRules">) {
  const { page } = route.params;
  // The Space it was opened in stays, also when another one is picked meanwhile.
  const [space] = useState(useCurrentSpace());
  const sides = ruleSides(page, space);
  const [chosen, setChosen] = useState(sides[0]!.id);
  const side = sides.find((item) => item.id === chosen) ?? sides[0]!;
  return (
    <SettingsPage title={rulesTitle(side.page)} onBack={navigation.goBack} clear={90}>
      {sides.length > 1 ? (
        <View className="px-4">
          <ChoiceGroup
            label="Whose rules"
            value={side.id}
            options={sides.map(({ id, label }) => ({ value: id, label }))}
            onChange={setChosen}
          />
        </View>
      ) : null}
      <SideRules key={side.id} side={side} />
    </SettingsPage>
  );
}

function SideRules({ side: { page, spaceId, line } }: { side: RuleSide }) {
  const permit = usePermissions((state) =>
    state.permits[spaceId]?.find((item) => item.page === page),
  );
  const problem = usePermissions((state) => state.problems[spaceId]);
  const refused = usePermissions((state) => state.refused);
  const { load, change } = usePermissions.getState();
  const [placeKey, setPlaceKey] = useState<string>();
  const [reading, setReading] = useState(false);
  useEffect(() => void load(spaceId), [load, spaceId]);
  useEffect(() => () => usePermissions.setState({ refused: undefined }), []);
  const edit = useCallback<Edit>(
    (next) => void change(spaceId, page, next),
    [change, page, spaceId],
  );
  if (!permit)
    return (
      <PaneLoading label={rulesTitle(page)} problem={problem} onRetry={() => void load(spaceId)} />
    );
  const place = permit.places.find((item) => `${item.kind}:${item.id}` === placeKey);
  return (
    <>
      <Text size="meta" tone="muted" className="px-6">
        {permit.can_edit ? line : `${line} Only people who manage this Space can change it.`}
      </Text>
      {refused || problem ? (
        <Notice tone="error" message={refused ?? problem!} className="mx-3" />
      ) : null}
      <PageRuleRows permit={permit} onEdit={edit} />
      <RuleNotes permit={permit} onEdit={edit} />
      {permit.shared || permit.own || permit.never ? (
        <View className="gap-1">
          <SectionHeading title="What agents remember" />
          <RowGroup>
            {permit.shared ? <GroupRow label="Shared memory" line={permit.shared} /> : null}
            {permit.own ? <GroupRow label="Only your memory" line={permit.own} /> : null}
            {permit.never ? <GroupRow label="Never remembered" line={permit.never} /> : null}
          </RowGroup>
        </View>
      ) : null}
      {permit.places.length ? (
        <View className="gap-1">
          <SectionHeading title={placesTitle[page] ?? pageWords[page].name} />
          <RowGroup note="Each can be stricter than the page. Private ones always ask and are never remembered.">
            {permit.places.map((item) => {
              const key = `${item.kind}:${item.id}`;
              return (
                <GroupRow
                  key={key}
                  acts
                  label={item.name}
                  value={permit.rules.places[key] ? "Stricter" : undefined}
                  onPress={() => setPlaceKey(key)}
                />
              );
            })}
          </RowGroup>
        </View>
      ) : null}
      {permit.text ? (
        <View className="gap-2">
          <RowGroup>
            <GroupRow
              acts
              label={reading ? "Hide what agents read" : "What agents read"}
              onPress={() => setReading((now) => !now)}
            />
          </RowGroup>
          {reading ? (
            <Text selectable size="meta" className="px-6">
              {permit.text}
            </Text>
          ) : null}
        </View>
      ) : null}
      <PlaceRuleSheet
        spaceId={spaceId}
        permit={permit}
        place={place}
        onEdit={edit}
        onClose={() => setPlaceKey(undefined)}
      />
    </>
  );
}
