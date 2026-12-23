import { CalendarClock, Plus, Trash2 } from "lucide-react";
import {
  ActivityRow,
  ActivitySection,
  Button,
  IconButton,
  Input,
  RowTools,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { errorText } from "@/shared/lib/format";
import { whenText } from "@misty/work/bots/schedule_times";
import { useBotControllerStore } from "./bot_controller";
import type { BotScheduleRecord } from "@misty/work/bots/bot_records";
import type { BotScheduleForm } from "./use_bot_schedule_form";

function onSchedule(work: Promise<void>) {
  void work.catch((err: unknown) => notify({ tone: "error", message: errorText(err) }));
}

/** When a Bot starts on its own, and a form to add another time. */
export function BotSchedules({
  schedules,
  deviceOnline,
  working,
  form,
}: {
  schedules: readonly BotScheduleRecord[];
  deviceOnline: boolean;
  working: boolean;
  form: BotScheduleForm;
}) {
  return (
    <ActivitySection
      title="Schedules"
      subject={schedules.length > 0 ? String(schedules.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Add" onClick={() => form.setAddingSchedule((v) => !v)}>
            <Plus />
          </IconButton>
        </RowTools>
      }
    >
      {form.addingSchedule ? (
        <Surface tone="none" edge="hairline" radius="lg" className="mb-2 flex flex-col gap-2 p-2.5">
          <Input
            placeholder="Schedule name"
            value={form.scheduleName}
            onChange={(e) => form.setScheduleName(e.target.value)}
          />
          <Input
            placeholder="Cron (e.g. 0 9 * * *)"
            value={form.scheduleCron}
            onChange={(e) => form.setScheduleCron(e.target.value)}
          />
          <Input
            placeholder="Prompt to run"
            value={form.schedulePrompt}
            onChange={(e) => form.setSchedulePrompt(e.target.value)}
          />
          <div className="flex items-center justify-end gap-1.5">
            <Button size="sm" variant="secondary" onClick={() => form.setAddingSchedule(false)}>
              Cancel
            </Button>
            <Button size="sm" variant="primary" onClick={() => void form.save()}>
              Save
            </Button>
          </div>
        </Surface>
      ) : null}
      {schedules.length === 0 ? (
        <Text size="meta" tone="muted" className="px-1 py-1">
          No recurring schedules yet.
        </Text>
      ) : (
        schedules.map((sched) => (
          <ActivityRow
            key={sched.id}
            icon={CalendarClock}
            label={sched.name}
            value={
              sched.lastOutcome === "failed"
                ? `Last run failed: ${sched.lastError ?? "unknown reason"}`
                : whenText(sched.cron)
            }
            end={
              <div className="flex items-center gap-1">
                <Button
                  size="sm"
                  variant="quiet"
                  disabled={!deviceOnline || working}
                  onClick={() =>
                    onSchedule(useBotControllerStore.getState().runScheduleNow(sched.id))
                  }
                >
                  Run now
                </Button>
                <Button
                  size="sm"
                  variant={sched.enabled ? "secondary" : "quiet"}
                  disabled={!deviceOnline}
                  onClick={() =>
                    onSchedule(
                      useBotControllerStore.getState().setScheduleEnabled(sched.id, !sched.enabled),
                    )
                  }
                >
                  {sched.enabled ? "Enabled" : "Paused"}
                </Button>
                <IconButton
                  size="sm"
                  label="Delete schedule"
                  disabled={!deviceOnline}
                  onClick={() =>
                    onSchedule(useBotControllerStore.getState().deleteSchedule(sched.id))
                  }
                >
                  <Trash2 />
                </IconButton>
              </div>
            }
          />
        ))
      )}
    </ActivitySection>
  );
}
