import type { TeamMember, TeamRole } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  BottomSheet,
  Button,
  GroupRow,
  IconButton,
  OptionRow,
  PaneLoading,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { UserMinus, UserPlus } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { me, useChats } from "@/state/chatStore";
import { tasksApi, useTeam, useTasks } from "@/state/taskStore";
import type { Pages } from "@/app/shell/pages";
import { TaskFace } from "@/features/tasks/TaskFace";
import { TeamPage } from "./TeamPage";

const roleNames: Record<TeamRole, string> = { admin: "Admin", member: "Member" };

/** Who is in a team and what they are in it. */
export function TeamPeopleScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "TeamPeople">) {
  const { id } = route.params;
  const { bottom } = useSafeAreaInsets();
  const team = useTeam(id);
  const spaceId = team?.space_id;
  const [members, setMembers] = useState<TeamMember[]>();
  const [unread, setUnread] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [held, setHeld] = useState<{ member: TeamMember; open: boolean }>();
  const people = useChats((state) => state.people);
  const inside =
    useChats((state) => state.spaces.find((space) => space.id === spaceId)?.memberIds) ?? [];
  const { doing, problem, run } = useDoing();
  const load = useCallback(() => {
    if (!spaceId) return;
    setUnread(undefined);
    tasksApi.teamMembers(spaceId, id).then(
      (answer) => setMembers(answer.members),
      (reason) => setUnread(reasonOf(reason)),
    );
  }, [id, spaceId]);
  useEffect(load, [load]);

  const nameOf = (user: string) => people.find((person) => person.id === user)?.name ?? "Someone";
  const called = (user: string) => (user === me ? `${nameOf(user)} (you)` : nameOf(user));
  const has = new Set(members?.map((member) => member.user_id));
  const addable = people.filter(
    (person) => inside.includes(person.id) && !person.ownerId && !has.has(person.id),
  );
  const add = (user: string) => {
    setAdding(false);
    if (spaceId)
      void run(user, async () =>
        setMembers((await tasksApi.addTeamMember(spaceId, id, user)).members),
      );
  };
  const remove = (user: string) =>
    void run(user, async () => {
      if (!spaceId) return;
      await tasksApi.removeTeamMember(spaceId, id, user);
      if (user !== me) return setMembers((now) => now?.filter((member) => member.user_id !== user));
      useTasks.getState().show(spaceId);
      await useTasks.getState().load();
      navigation.popToTop();
    });
  const admin = team?.role === "admin";
  return (
    <TeamPage
      id={id}
      title="People"
      onBack={navigation.goBack}
      problem={problem}
      actions={() =>
        admin && addable.length ? (
          <IconButton
            label="Add someone from the Space"
            icon={UserPlus}
            onPress={() => setAdding(true)}
          />
        ) : null
      }
    >
      {() =>
        members ? (
          <>
            <ScrollView
              className="flex-1"
              contentContainerClassName="pt-1"
              contentContainerStyle={{ paddingBottom: bottom + 18 }}
            >
              <SectionHeading title="Members" count={members.length} />
              <RowGroup>
                {members.map((member) => {
                  const mine = member.user_id === me;
                  return (
                    <GroupRow
                      key={member.user_id}
                      face={<TaskFace personId={member.user_id} size="sm" />}
                      label={called(member.user_id)}
                      value={roleNames[member.role]}
                      acts
                      busy={doing === member.user_id}
                      onPress={admin || mine ? () => setHeld({ member, open: true }) : undefined}
                    />
                  );
                })}
              </RowGroup>
            </ScrollView>
            <ActionSheet
              open={Boolean(held?.open)}
              onClose={() => setHeld((now) => now && { ...now, open: false })}
              label={held ? called(held.member.user_id) : "Member"}
              rows={
                held
                  ? [
                      ...(admin
                        ? (["admin", "member"] as const).map((role) => ({
                            label: roleNames[role],
                            selected: role === held.member.role,
                            onPress: () => {
                              if (role !== held.member.role && spaceId)
                                void run(held.member.user_id, async () =>
                                  setMembers(
                                    (
                                      await tasksApi.setTeamMemberRole(
                                        spaceId,
                                        id,
                                        held.member.user_id,
                                        role,
                                      )
                                    ).members,
                                  ),
                                );
                            },
                          }))
                        : []),
                      {
                        label:
                          held.member.user_id === me ? "Leave the team" : "Remove from the team",
                        icon: UserMinus,
                        danger: true,
                        onPress: () => remove(held.member.user_id),
                      },
                    ]
                  : []
              }
            />
            <BottomSheet
              open={adding}
              onClose={() => setAdding(false)}
              title="Add someone from the Space"
              footer={
                <Button
                  size="lg"
                  variant="secondary"
                  label="Cancel"
                  onPress={() => setAdding(false)}
                  className="mx-3 mt-2"
                />
              }
            >
              <View>
                {addable.map((person) => (
                  <OptionRow
                    key={person.id}
                    label={person.name}
                    mark={<TaskFace personId={person.id} size="sm" />}
                    onPress={() => add(person.id)}
                  />
                ))}
              </View>
            </BottomSheet>
          </>
        ) : (
          <PaneLoading label="Reading who is in it" problem={unread} onRetry={load} />
        )
      }
    </TeamPage>
  );
}
