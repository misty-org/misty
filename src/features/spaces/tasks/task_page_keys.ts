import { notify } from "@misty/ui";
import { type SpaceTask } from "./task_types";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";

export const sortWords: Record<string, string> = {
  created: "date created",
  priority: "priority",
  due: "due date",
  title: "title",
  number: "task number",
};

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

export function taskPageKeys(s: TasksPageState, g: TaskPageGroups, a: TaskPageActions) {
  const {
    me,
    setScope,
    setView,
    filter,
    setFilter,
    openId,
    setOpenId,
    setPageId,
    focusId,
    setFocusId,
    picked,
    setPicked,
    setMakingProject,
    setDisplayOpen,
    setShowingKeys,
    setJumping,
    sequence,
    root,
    search,
    projects,
    wholePage,
    project,
    settingsProject,
    layout,
    findTask,
    openTask,
    pageTask,
    startTask,
    updateDisplay,
    display,
  } = s;
  const { boardColumns, listGroups, ordered } = g;
  const { quietChange, taskLink, copy, remove, open, move, pickedTasks, bulk, bulkDelete } = a;
  const focused = () => findTask(focusId) ?? openTask;
  const shownGroups = (): { key: string; tasks: SpaceTask[] }[] =>
    layout === "board"
      ? boardColumns.map((column) => ({ key: column.id, tasks: column.tasks }))
      : listGroups.map((group) => ({
          key: group.key,
          tasks: display.folded.includes(group.key) ? [] : group.tasks,
        }));
  const groupOf = (task: SpaceTask) =>
    shownGroups().find((group) => group.tasks.some((item) => item.id === task.id));
  const focusOn = (task: SpaceTask) => {
    setFocusId(task.id);
    if (openId) setOpenId(task.id);
    root.current
      ?.querySelector(
        `[data-task-id="${CSS.escape(task.id)}"], [data-reorder-item="${CSS.escape(task.id)}"]`,
      )
      ?.scrollIntoView({ block: "nearest" });
  };
  const reorder = (task: SpaceTask, to: "up" | "down" | "top" | "bottom") => {
    const sort = display.sort;
    if (sort.field !== "manual") {
      notify({
        message: `Sorted by ${sortWords[sort.field] ?? sort.field}. Pick manual order in Display to move tasks.`,
      });
      return;
    }
    const siblings = (groupOf(task)?.tasks ?? []).filter(
      (item) => item.parent_task_id === task.parent_task_id,
    );
    const rest = siblings.filter((item) => item.id !== task.id);
    const at = siblings.findIndex((item) => item.id === task.id);
    if (at < 0) return;
    const place =
      to === "top"
        ? 0
        : to === "bottom"
          ? rest.length
          : to === "up"
            ? Math.max(0, at - 1)
            : Math.min(rest.length, at + 1);
    if (place === at) return;
    quietChange(task, { after: place > 0 ? rest[place - 1].id : "" });
  };
  const sideways = (task: SpaceTask, direction: -1 | 1, carry: boolean) => {
    if (layout !== "board") {
      if (carry || !task.subtask_count) return;
      const isOpen = display.expanded.includes(task.id);
      if (direction > 0 && !isOpen) updateDisplay({ expanded: [...display.expanded, task.id] });
      if (direction < 0 && isOpen)
        updateDisplay({ expanded: display.expanded.filter((item) => item !== task.id) });
      return;
    }
    const at = boardColumns.findIndex((column) => column.tasks.some((item) => item.id === task.id));
    const target = boardColumns[at + direction];
    if (!target) return;
    if (carry) {
      move(task.id, target.id, null);
      return;
    }
    const row = boardColumns[at].tasks.findIndex((item) => item.id === task.id);
    const next = target.tasks[Math.min(row, target.tasks.length - 1)];
    if (next) focusOn(next);
  };
  const goTo = (second: string, first: string) => {
    if (first === "g") {
      const lead = project ?? projects[0];
      if (second === "h") setScope({ kind: "home" });
      else if (second === "m") setScope({ kind: "mine" });
      else if (second === "l") setScope({ kind: "labels" });
      else if (second === "s") {
        if (lead) setScope({ kind: "settings", id: lead.id });
      } else if (second === "a" || second === "b") {
        setView("tasks");
        if (second === "b")
          updateDisplay({
            layout: "list",
            folded: display.folded.filter((item) => item !== "backlog"),
          });
        if (wholePage && lead) setScope({ kind: "project", id: lead.id });
      } else return false;
      setPageId(null);
      return true;
    }
    if (first === "o") {
      if (second === "i") {
        search.current?.focus();
        search.current?.select();
      } else if (second === "p") setJumping(true);
      else return false;
      return true;
    }
    if (first === "n" && second === "p") {
      setMakingProject(true);
      return true;
    }
    if (first === "v") {
      if (second === "c" || second === "g") {
        setView("schedule");
        updateDisplay({ scheduleLayout: second === "c" ? "calendar" : "timeline" });
        return true;
      }
      const pickedLayout = ({ l: "list", b: "board" } as const)[second as "l"];
      if (!pickedLayout) return false;
      setView("tasks");
      updateDisplay({ layout: pickedLayout });
      return true;
    }
    return false;
  };
  const pageKeys = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.defaultPrevented || typingIn(event.target)) return false;
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if ((mod && key === "/") || (!mod && !event.altKey && event.key === "?")) {
      event.preventDefault();
      setShowingKeys(true);
      return true;
    }
    if (mod || event.altKey) return false;
    const first = sequence.current;
    if (first) {
      sequence.current = null;
      if (goTo(key, first)) {
        event.preventDefault();
        event.stopPropagation();
        return true;
      }
    }
    if (!event.shiftKey && (key === "g" || key === "o" || key === "n" || key === "v")) {
      sequence.current = key;
      window.setTimeout(() => {
        if (sequence.current === key) sequence.current = null;
      }, 1500);
      event.preventDefault();
      return true;
    }
    if (event.key === "/") {
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
      return true;
    }
    return false;
  };
  const onPageKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!root.current?.contains(event.target as Node)) return;
    if (event.defaultPrevented) {
      sequence.current = null;
      return;
    }
    if (pageKeys(event)) return;
    if (!(pageTask || settingsProject || wholePage)) onKeyDown(event);
  };
  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.defaultPrevented) return;
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if (mod && key === "f" && !event.shiftKey) {
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
      return;
    }
    if (event.ctrlKey && event.shiftKey && /^Digit[1-9]$/.test(event.code)) {
      const target = projects[Number(event.code.slice(5)) - 1];
      if (target) {
        event.preventDefault();
        setScope({ kind: "project", id: target.id });
      }
      return;
    }
    if (typingIn(event.target)) return;
    const done = () => {
      event.preventDefault();
      event.stopPropagation();
    };
    if (mod && event.altKey && event.code === "KeyA") {
      done();
      const task = focused();
      const group = task ? groupOf(task) : undefined;
      if (group)
        setPicked((previous) => [...new Set([...previous, ...group.tasks.map((item) => item.id)])]);
      return;
    }
    if (mod && key === "a" && !event.shiftKey) {
      done();
      setPicked(ordered.map((task) => task.id));
      return;
    }
    if (mod && event.shiftKey && event.code === "Comma") {
      done();
      const task = focused();
      if (task) copy(taskLink(task), "Link");
      return;
    }
    if (event.altKey && !mod) {
      const task = focused();
      if (event.code === "KeyF" && event.shiftKey) {
        done();
        setFilter({ ...filter, subjects: [] });
        return;
      }
      if (event.code === "KeyT") {
        done();
        const keys = listGroups.map((group) => group.key);
        const allFolded = keys.every((item) => display.folded.includes(item));
        updateDisplay({ folded: allFolded ? [] : keys });
        return;
      }
      if (!task) return;
      if (event.key === "ArrowUp" || event.key === "ArrowDown") {
        done();
        reorder(
          task,
          event.shiftKey
            ? event.key === "ArrowUp"
              ? "top"
              : "bottom"
            : event.key === "ArrowUp"
              ? "up"
              : "down",
        );
        return;
      }
      if ((event.key === "ArrowLeft" || event.key === "ArrowRight") && !event.shiftKey) {
        done();
        sideways(task, event.key === "ArrowLeft" ? -1 : 1, true);
        return;
      }
      return;
    }
    if (mod && key === "b") {
      done();
      setView("tasks");
      updateDisplay({ layout: layout === "board" ? "list" : "board" });
      return;
    }
    if (mod && event.key === "Backspace") {
      done();
      if (pickedTasks.length) bulkDelete();
      else {
        const task = focused();
        if (task) remove(task);
      }
      return;
    }
    if (mod && event.shiftKey && key === "d") {
      done();
      if (pickedTasks.length) bulk({ due_on: "" });
      else {
        const task = focused();
        if (task) quietChange(task, { due_on: "" });
      }
      return;
    }
    if (mod || (event.altKey && !event.shiftKey)) return;
    if (event.shiftKey) {
      if (key === "f") {
        done();
        setFilter({ ...filter, subjects: filter.subjects.slice(0, -1) });
      } else if (key === "v") {
        done();
        setDisplayOpen(true);
      } else if (key === "d") {
        done();
        const task = focused();
        if (task) {
          open(task);
          window.setTimeout(
            () => root.current?.querySelector<HTMLElement>('[data-task-field="due"]')?.click(),
            60,
          );
        }
      }
      return;
    }
    switch (event.key) {
      case "j":
      case "ArrowDown":
      case "k":
      case "ArrowUp": {
        done();
        const direction = event.key === "j" || event.key === "ArrowDown" ? 1 : -1;
        const at = ordered.findIndex((task) => task.id === focusId);
        const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
        if (next) {
          setFocusId(next.id);
          if (openId) setOpenId(next.id);
          root.current
            ?.querySelector(`[data-task-id="${CSS.escape(next.id)}"]`)
            ?.scrollIntoView({ block: "nearest" });
        }
        return;
      }
      case " ": {
        done();
        const task = focused();
        if (task) {
          if (openId === task.id) setOpenId(null);
          else open(task);
        }
        return;
      }
      case "Enter": {
        const task = focused();
        if (task) {
          done();
          setPageId(task.id);
          setOpenId(null);
        }
        return;
      }
      case "Escape":
        if (picked.length) {
          done();
          setPicked([]);
        } else if (openId) {
          done();
          setOpenId(null);
        }
        return;
      case "ArrowLeft":
      case "ArrowRight": {
        const task = focused();
        if (!task) return;
        done();
        sideways(task, event.key === "ArrowLeft" ? -1 : 1, false);
        return;
      }
      case "t": {
        if (layout !== "list") return;
        done();
        const task = focused();
        const group = task
          ? listGroups.find((item) => item.tasks.some((other) => other.id === task.id))
          : listGroups[0];
        if (group)
          updateDisplay({
            folded: display.folded.includes(group.key)
              ? display.folded.filter((item) => item !== group.key)
              : [...display.folded, group.key],
          });
        return;
      }
      case "x": {
        done();
        const task = focused();
        if (task)
          setPicked((previous) =>
            previous.includes(task.id)
              ? previous.filter((id) => id !== task.id)
              : [...previous, task.id],
          );
        return;
      }
      case "c":
        done();
        startTask();
        return;
      case "f":
        done();
        root.current?.querySelector<HTMLElement>("[data-task-filter]")?.click();
        return;
      case "i": {
        done();
        if (pickedTasks.length) bulk({ assignee_user_id: me, assignee_agent_id: "" });
        else {
          const task = focused();
          if (task) {
            quietChange(task, { assignee_user_id: me, assignee_agent_id: "" });
            notify({ message: "Assigned to you" });
          }
        }
        return;
      }
      case "s":
      case "p":
      case "a":
      case "l": {
        done();
        const field = { s: "status", p: "priority", a: "assignee", l: "labels" }[event.key];
        if (pickedTasks.length) {
          root.current?.querySelector<HTMLElement>(`[data-bulk-field="${field}"]`)?.click();
          return;
        }
        const task = focused();
        if (!task) return;
        open(task);
        window.setTimeout(
          () => root.current?.querySelector<HTMLElement>(`[data-task-field="${field}"]`)?.click(),
          60,
        );
        return;
      }
    }
  };
  return onPageKeyDown;
}
