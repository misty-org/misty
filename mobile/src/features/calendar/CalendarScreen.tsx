import type { CalendarEventRecord } from "@misty/core/calendar/calendarTypes";
import { taskIsOpen } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  afterSheet,
  Button,
  Icon,
  IconButton,
  Notice,
  PageHeader,
  PhoneDayPlan,
  Text,
} from "@misty-ui/mobile";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  CalendarPlus,
  Ellipsis,
  History,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import {
  formatLocalDayKey,
  startOfWeekDayKey,
  useCalendar,
  type DayKey,
} from "@/state/calendarStore";
import { currentUserId } from "@/state/chatStore";
import { isActive, useTasks } from "@/state/taskStore";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import type { Pages } from "@/app/shell/pages";
import { ChangesSheet } from "./ChangesSheet";
import { useDayPlan } from "./dayPlan";
import { ItemForm } from "./ItemForm";
import { ItemSheet } from "./ItemSheet";
import { MoveSheet } from "./MoveSheet";
import { PageSheet } from "./PageSheet";
import { SettingsSheet } from "./SettingsSheet";

type Sheet = "add" | "edit" | "item" | "move" | "page" | "changes" | "settings" | "more";

/** The person's own open tasks with a day, from every Space. */
function useDueTasks() {
  const tasks = useTasks((state) => state.tasks);
  const teams = useTasks((state) => state.teams);
  return useMemo(() => {
    const me = currentUserId();
    const active = new Set(teams.filter(isActive).map((team) => team.id));
    return tasks.filter(
      (task) =>
        task.due_on &&
        task.assignee_user_id === me &&
        taskIsOpen(task) &&
        !task.archived_at &&
        active.has(task.team_id),
    );
  }, [tasks, teams]);
}

/** The person's own calendar: a week of days, and what is due, planned and happening on the chosen one. Tasks of every Space are on it. */
export function CalendarScreen({ navigation }: NativeStackScreenProps<Pages, "Calendar">) {
  const { bottom } = useSafeAreaInsets();
  const tasks = useDueTasks();
  const {
    weekStart,
    selectedDay,
    events,
    suggestions,
    problem: loadProblem,
    clearProblem,
    setSelectedDay,
    setWeekStart,
    loadWeek,
    toggleSessionDone,
    restoreEvent,
  } = useCalendar();
  const plan = useDayPlan(tasks);
  const [sheet, setSheet] = useState<Sheet>();
  // What a sheet is about stays while the sheet leaves.
  const [itemId, setItemId] = useState<string>();
  const [pageId, setPageId] = useState<string>();
  const [trashed, setTrashed] = useState<CalendarEventRecord>();
  const { doing, problem, setProblem, run } = useDoing();
  const event = events.find((item) => item.id === itemId);
  const today = formatLocalDayKey(new Date());
  const close = () => setSheet(undefined);

  useFocusEffect(
    useCallback(() => {
      void loadWeek();
    }, [loadWeek]),
  );

  // The chance to bring something back is there for a moment, and trashed items also stay on the server for a while.
  useEffect(() => {
    if (!trashed) return;
    const timer = setTimeout(() => setTrashed(undefined), 8000);
    return () => clearTimeout(timer);
  }, [trashed]);

  const goTo = (day: DayKey) => {
    const [year, month, date] = day.split("-").map(Number);
    setWeekStart(startOfWeekDayKey(new Date(year!, month! - 1, date!)));
    setSelectedDay(day);
  };
  const openItem = (planId: string) => {
    const task = plan.taskOf(planId);
    if (task) {
      useTasks.getState().setOrder(tasks.map((item) => item.id));
      return navigation.navigate("Task", { id: task.id, spaceId: task.space_id });
    }
    const id = plan.eventIdOf(planId);
    const found = events.find((item) => item.id === id);
    if (!found) {
      const due = plan.dueItems.find((item) => item.id === planId);
      if (due) goTo(due.dueDay as DayKey);
      return;
    }
    setItemId(id);
    setSheet("item");
  };
  const openPage = (id: string) => {
    setPageId(id);
    setSheet("page");
  };

  const shownProblem = problem ?? loadProblem;

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Calendar"
        onBack={navigation.goBack}
        actions={<AgentRulesButton page="calendar" />}
      />
      {shownProblem ? (
        <Notice
          tone="error"
          message={shownProblem}
          action={
            problem
              ? { label: "Dismiss", onPress: () => setProblem(undefined) }
              : {
                  label: "Try again",
                  onPress: () => {
                    clearProblem();
                    void loadWeek();
                  },
                }
          }
          className="mx-3 mt-1"
        />
      ) : null}
      {trashed ? (
        <Notice
          message={`“${trashed.title}” is in the trash.`}
          action={{
            label: doing === "restore" ? "Bringing it back…" : "Undo",
            onPress: () =>
              void run("restore", async () => {
                await restoreEvent(trashed.id);
                setTrashed(undefined);
              }),
          }}
          className="mx-3 mt-1"
        />
      ) : null}
      {suggestions.length ? (
        <View className="mx-3 mt-2 flex-row items-center gap-2 rounded-xl border-[0.5px] border-state-waiting bg-composer px-3 py-2.5">
          <Icon icon={Sparkles} color="state-waiting" />
          <View className="min-w-0 flex-1">
            <Text
              weight="semibold"
              tone="bright"
            >{`${suggestions.length} Bot ${suggestions.length === 1 ? "suggestion" : "suggestions"}`}</Text>
            <Text size="caption" tone="muted" numberOfLines={1}>
              {suggestions[0]?.note || "Review schedule changes proposed by your Bots."}
            </Text>
          </View>
          <Button size="sm" variant="primary" label="Review" onPress={() => setSheet("changes")} />
        </View>
      ) : null}

      <View className="flex-1" style={{ paddingBottom: bottom }}>
        <PhoneDayPlan
          weekStart={weekStart}
          selectedDay={selectedDay}
          today={today}
          actions={
            <>
              {selectedDay === today ? null : (
                <Button size="sm" variant="quiet" label="Today" onPress={() => goTo(today)} />
              )}
              <IconButton
                label="Add to calendar"
                icon={CalendarPlus}
                onPress={() => setSheet("add")}
              />
              <IconButton
                label="Calendar options"
                icon={Ellipsis}
                onPress={() => setSheet("more")}
              />
            </>
          }
          onSelectDay={(day) => setSelectedDay(day as DayKey)}
          onWeekChange={(next) => {
            setWeekStart(next as DayKey);
            setSelectedDay(next as DayKey);
          }}
          dueItems={plan.dueItems}
          events={plan.events}
          sessions={plan.sessions}
          onOpenDueItem={(item) => openItem(item.id)}
          onOpenEvent={(item) => openItem(item.id)}
          onSelectSession={(session) => openItem(session.id)}
          onToggleSessionComplete={(id, done) =>
            void run(`done:${id}`, () => toggleSessionDone(plan.eventIdOf(id), done))
          }
          onMoveSession={(session) => {
            setItemId(plan.eventIdOf(session.id));
            setSheet("move");
          }}
          onOpenAttachedPage={(page) => openPage(page.id)}
        />
      </View>

      <ItemForm open={sheet === "add"} day={selectedDay} onClose={close} />
      <ItemForm open={sheet === "edit"} day={selectedDay} event={event} onClose={close} />
      <ItemSheet
        open={sheet === "item"}
        event={event}
        onClose={close}
        onEdit={() => setSheet("edit")}
        onMove={() => setSheet("move")}
        onPage={openPage}
        onTrashed={setTrashed}
      />
      <MoveSheet open={sheet === "move"} event={event} onClose={close} />
      <PageSheet open={sheet === "page"} pageId={pageId} onClose={close} />
      <ChangesSheet open={sheet === "changes"} onClose={close} />
      <SettingsSheet open={sheet === "settings"} onClose={close} />
      <ActionSheet
        open={sheet === "more"}
        onClose={close}
        label="Calendar"
        rows={[
          {
            label: "Usable hours and settings",
            icon: SlidersHorizontal,
            onPress: () => afterSheet(() => setSheet("settings")),
          },
          {
            label: "Bot changes",
            icon: History,
            detail: suggestions.length ? String(suggestions.length) : undefined,
            onPress: () => afterSheet(() => setSheet("changes")),
          },
          { label: "Refresh calendar", icon: RefreshCw, onPress: () => void loadWeek() },
        ]}
      />
    </View>
  );
}
