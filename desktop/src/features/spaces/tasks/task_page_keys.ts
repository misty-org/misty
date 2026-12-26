import { notify } from "@misty/ui";
import type { KeyPress } from "@/shared/hooks/use_unfocused_keys";
import { sortedBy, type TaskLayout } from "@misty/work/tasks/task_display";
import { resetFilters } from "@misty/work/tasks/task_filters";
import { nudge, type Nudge } from "@misty/work/tasks/task_moves";
import { currentCycle, cyclesInOrder } from "@misty/work/tasks/cycles";
import { taskBranch, taskMarkdown } from "@misty/work/tasks/task_copy";
import { taskPrompt } from "@misty/work/tasks/task_prompt";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { inboxKeys } from "./inbox_keys";
import { startOfProject } from "./NewProjectDialog";
import { placeKeys } from "./task_scope";
import { tasksSidebar } from "./tasks_sidebar";
import type { CommandPage, LinkPage, TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";

type KeyEvent = KeyPress;

const layoutKeys: Record<string, TaskLayout> = {
  l: "list",
  b: "board",
  c: "calendar",
  g: "timeline",
};
/** Where it goes in the team at hand: its lists, its triage and its cycles. */
const listKeysOfTeam: Record<string, string> = { a: "active", b: "backlog", e: "all" };
const commandKeys: Record<string, CommandPage> = {
  s: "status",
  p: "priority",
  a: "assignee",
  l: "labels",
  e: "estimate",
};

/** What M and then a key ties the task at hand to. */
const linkKeys: Record<string, LinkPage> = {
  b: "blocked_by",
  x: "blocks",
  r: "related",
  m: "duplicate",
};

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

export function taskPageKeys(s: TasksPageState, g: TaskPageGroups, a: TaskPageActions) {
  const { root, sequence, layout, display, updateDisplay, openId, hovered } = s;
  const { groups, ordered, isFolded } = g;
  const { focused, targets } = a;

  const search = () => {
    s.setSearching(true);
    window.requestAnimationFrame(() => {
      s.search.current?.focus();
      s.search.current?.select();
    });
  };
  const command = (page: CommandPage) => {
    if (page !== "root" && !targets.length) return;
    // The pointer may leave the row while the menu is open, and the menu stays about it.
    if (focused) s.setFocusId(focused.id);
    s.setCommanding(page);
  };
  const focusOn = (task: SpaceTask) => {
    hovered.current = null;
    s.setFocusId(task.id);
    if (openId) s.setOpenId(task.id);
    root.current
      ?.querySelector(
        `[data-task-id="${CSS.escape(task.id)}"], [data-reorder-item="${CSS.escape(task.id)}"]`,
      )
      ?.scrollIntoView({ block: "nearest" });
  };
  const groupOf = (task: SpaceTask) =>
    groups.find((group) => !isFolded(group) && group.tasks.some((item) => item.id === task.id));

  const reorder = (task: SpaceTask, to: Nudge) => {
    const words = sortedBy(display.sort);
    if (words) {
      notify({ message: `Sorted by ${words}. Pick manual order in Display to move tasks.` });
      return;
    }
    const change = nudge(task, groupOf(task)?.tasks ?? [], to);
    if (change) a.quietChange(task, change);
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
    const at = groups.findIndex((group) => group.tasks.some((item) => item.id === task.id));
    const target = groups[at + direction];
    if (at < 0 || !target) return;
    if (carry) {
      a.move(task.id, target.key, null);
      return;
    }
    const row = groups[at]!.tasks.findIndex((item) => item.id === task.id);
    const beside = direction < 0 ? groups.slice(0, at).reverse() : groups.slice(at + 1);
    const held = beside.find((group) => group.tasks.length)?.tasks;
    if (held) focusOn(held[Math.min(row, held.length - 1)]!);
  };

  /** The second key of a pair, such as G then M. */
  const pair = (first: string, second: string) => {
    if (first === "g") {
      const place = placeKeys[second];
      const list = listKeysOfTeam[second];
      const team = s.team ?? s.ownTeams[0];
      const setup = s.data.setups.find((item) => item.team_id === team?.id);
      if (place) s.go({ kind: place });
      else if (list) s.go(team ? { kind: "team", id: team.id } : { kind: "all" }, list);
      else if (second === "t" && team && setup?.triage) s.go({ kind: "triage", id: team.id });
      else if (second === "w" && team && setup?.cycle_weeks) {
        const [next] = cyclesInOrder(s.work.cycles, team.id).upcoming;
        s.go(next ? { kind: "cycle", id: next.id } : { kind: "cycles", id: team.id });
      } else if (second === "c" && team && setup?.cycle_weeks) {
        const now = currentCycle(s.work.cycles, team.id);
        s.go(now ? { kind: "cycle", id: now.id } : { kind: "cycles", id: team.id });
      } else if (second === "s" && team) s.go({ kind: "settings", id: team.id });
      else return false;
      return true;
    }
    if (first === "o") {
      if (second === "i") s.setFinding(true);
      else if (second === "t") s.setJumping("team");
      else if (second === "p") s.setJumping("project");
      else if (second === "v") s.setJumping("view");
      else if (second === "c" && s.work.cycles.length) s.setJumping("cycle");
      else return false;
      return true;
    }
    if (first === "n") {
      if (second === "p") s.setMakingProject(startOfProject(s));
      else if (second === "t" && s.maker) s.setMakingTeam(true);
      else return false;
      return true;
    }
    if (first === "m") {
      const page = linkKeys[second];
      if (page) command(page);
      return Boolean(page);
    }
    if (first === "v") {
      if (s.listing && layoutKeys[second]) updateDisplay({ layout: layoutKeys[second] });
      else return false;
      return true;
    }
    return false;
  };

  /** Keys that work wherever the page is. */
  const pageKeys = (event: KeyEvent) => {
    const mod = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    if ((mod && key === "/") || (!mod && !event.altKey && event.key === "?")) {
      s.setShowingKeys(true);
      return true;
    }
    if (mod && key === "z" && !event.shiftKey && !event.altKey) return a.undo();
    if (mod || event.altKey) return false;
    // An open task has the same keys for what it is tied to.
    const linking = s.listing && !openId && !s.pageTask && targets.length > 0;
    if (!event.shiftKey && (["g", "o", "n", "v"].includes(key) || (key === "m" && linking))) {
      sequence.current = key;
      window.setTimeout(() => {
        if (sequence.current === key) sequence.current = null;
      }, 1500);
      return true;
    }
    if (event.key === "/") s.setFinding(true);
    else if (event.key === "." && (s.listing || targets.length)) command("root");
    else if (key === "c" && !event.shiftKey && !(s.listing && layout === "calendar")) s.startTask();
    else if (event.key === "[") tasksSidebar.toggle();
    else return false;
    return true;
  };

  const modKeys = (event: KeyEvent) => {
    const key = event.key.toLowerCase();
    if (event.altKey) {
      if (event.code === "KeyC" && targets.length) {
        a.copy(targets.map(taskMarkdown).join("\n\n"), "Markdown");
        return true;
      }
      if (event.code === "KeyP" && targets.length) {
        const prompts = targets.map((task) =>
          taskPrompt(
            task,
            s.teams.find((team) => team.id === task.team_id),
          ),
        );
        a.copy(prompts.join("\n\n---\n\n"), "Prompt");
        return true;
      }
      if (event.code !== "KeyA") return false;
      const group = focused ? groupOf(focused) : undefined;
      if (group)
        s.setPicked((previous) => [
          ...new Set([...previous, ...group.tasks.map((item) => item.id)]),
        ]);
      return true;
    }
    if (event.shiftKey) {
      if (event.code === "Comma") {
        if (focused) a.copy(a.taskLink(focused), "Link");
      } else if (event.code === "Period") {
        if (focused) a.copy(taskBranch(focused), "Branch name");
      } else if (key === "d") a.changeTargets(targets, () => ({ due_on: "" }));
      else if (key === "m") command("team");
      else return false;
      return true;
    }
    switch (key) {
      case "a":
        s.setPicked(ordered.map((task) => task.id));
        return true;
      case "b":
        updateDisplay({ layout: layout === "board" ? "list" : "board" });
        return true;
      case "i":
        s.setBreakdown(!s.breakdown);
        return true;
      case ".":
        if (focused) a.copy(focused.key, "Key");
        return true;
      case "backspace":
        a.remove(targets.filter((task) => task.can_manage));
        return true;
      default:
        return false;
    }
  };

  const altKeys = (event: KeyEvent) => {
    if (event.code === "KeyF" && event.shiftKey) {
      s.setFilter(resetFilters(s.filter));
      return true;
    }
    if (!event.shiftKey && event.code === "KeyV") {
      s.startView();
      return true;
    }
    if (!event.shiftKey && event.code === "KeyF" && focused) {
      s.work.toggleFavorite("task", focused.id);
      return true;
    }
    if (!event.shiftKey && /^Digit[1-9]$/.test(event.code)) {
      const tab = s.list.tabs[Number(event.code.slice(5)) - 1];
      if (tab) s.list.openTab(tab.id);
      return Boolean(tab);
    }
    if (event.code === "KeyT") {
      const keys = [...new Set(groups.map((group) => group.foldKey))];
      const allFolded = keys.every((item) => display.folded.includes(item));
      updateDisplay({ folded: allFolded ? [] : keys });
      return true;
    }
    if (!focused) return false;
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      const up = event.key === "ArrowUp";
      reorder(focused, event.shiftKey ? (up ? "top" : "bottom") : up ? "up" : "down");
      return true;
    }
    if (event.shiftKey || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return false;
    sideways(focused, event.key === "ArrowLeft" ? -1 : 1, true);
    return true;
  };

  const shiftKeys = (key: string) => {
    if (key === "f") s.setFilter({ ...s.filter, subjects: s.filter.subjects.slice(0, -1) });
    else if (key === "v") s.setDisplayOpen(true);
    else if (key === "d") command("due");
    else if (key === "p") command("project");
    else if (key === "m") command("milestone");
    else if (key === "e") command("estimate");
    else if (key === "c") command("cycle");
    else if (key === "h") command("remind");
    else if (key === "s") {
      if (!focused) return false;
      const on = s.work.subscriptions.includes(focused.id);
      void s.work.follow(focused.id, !on);
      notify({ message: on ? "You won't hear about it" : "You'll hear about it" });
    } else return false;
    return true;
  };

  const plainKeys = (event: KeyEvent) => {
    const page = commandKeys[event.key];
    if (page) {
      command(page);
      return true;
    }
    switch (event.key) {
      case "j":
      case "ArrowDown":
      case "k":
      case "ArrowUp": {
        const direction = event.key === "j" || event.key === "ArrowDown" ? 1 : -1;
        const at = ordered.findIndex((task) => task.id === s.focusId);
        const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
        if (next) focusOn(next);
        return true;
      }
      case " ":
        if (focused && openId === focused.id) s.setOpenId(null);
        else if (focused) a.peek(focused);
        return true;
      case "Enter":
        if (!focused) return false;
        a.open(focused);
        return true;
      case "Escape":
        if (s.picked.length) s.setPicked([]);
        else if (openId) s.setOpenId(null);
        else if (s.breakdown) s.setBreakdown(false);
        else return false;
        return true;
      case "ArrowLeft":
      case "ArrowRight":
        if (!focused) return false;
        sideways(focused, event.key === "ArrowLeft" ? -1 : 1, false);
        return true;
      case "t": {
        if (layout !== "list") return false;
        const group = focused
          ? groups.find((item) => item.tasks.some((other) => other.id === focused.id))
          : groups[0];
        if (group)
          updateDisplay({
            folded: isFolded(group)
              ? display.folded.filter((item) => item !== group.foldKey)
              : [...display.folded, group.foldKey],
          });
        return true;
      }
      case "x":
        if (focused) a.toggle(focused);
        return true;
      case "1":
      case "2":
      case "3":
        if (s.scope.kind !== "triage" || !targets.length) return false;
        if (event.key === "1") a.changeTargets(targets, () => ({ status: "todo" }));
        else if (event.key === "2") a.changeTargets(targets, () => ({ status: "canceled" }));
        else command("duplicate");
        return true;
      case "h":
        if (s.scope.kind !== "triage") return false;
        command("remind");
        return true;
      case "f":
        s.setFilterOpen(true);
        return true;
      case "i":
        a.changeTargets(targets, () => ({ assignee_user_id: s.me }));
        if (targets.length === 1) notify({ message: "Assigned to you" });
        return true;
      default:
        return false;
    }
  };

  const listKeys = (event: KeyEvent) => {
    const mod = event.metaKey || event.ctrlKey;
    if (event.ctrlKey && event.shiftKey && /^Digit[1-9]$/.test(event.code)) {
      const target = s.ownTeams[Number(event.code.slice(5)) - 1];
      if (target) s.go({ kind: "team", id: target.id });
      return Boolean(target);
    }
    if (mod) return modKeys(event);
    if (event.altKey) return altKeys(event);
    if (event.shiftKey) return shiftKeys(event.key.toLowerCase());
    return plainKeys(event);
  };

  /** What narrows and arranges a list of projects. */
  const projectsKeys = (event: KeyEvent) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return false;
    const key = event.key.toLowerCase();
    if (key === "f" && !event.shiftKey) s.setFilterOpen(true);
    else if (key === "v" && event.shiftKey) s.setDisplayOpen(true);
    else return false;
    return true;
  };

  const projectKeys = (event: KeyEvent) => {
    const mod = event.metaKey || event.ctrlKey;
    if (!mod || event.shiftKey || event.altKey || event.key.toLowerCase() !== "i") return false;
    s.setDetails(!s.details);
    return true;
  };

  /** The keys that still do what they do elsewhere while the calendar has the rest. */
  const calendarKeys = (event: KeyEvent) => {
    const key = event.key.toLowerCase();
    if (event.shiftKey || event.altKey) return false;
    if (event.metaKey || event.ctrlKey) return key === "i" && modKeys(event);
    if (key === "f") s.setFilterOpen(true);
    else if (event.key === "Escape" && s.breakdown) s.setBreakdown(false);
    else return false;
    return true;
  };

  const taken = (event: KeyEvent) => {
    event.preventDefault();
    event.stopPropagation();
  };
  // The second key of a pair comes before whatever the open task or the calendar does with it.
  const onKeyDownCapture = (event: KeyEvent) => {
    const first = sequence.current;
    sequence.current = null;
    if (!first || event.metaKey || event.ctrlKey || event.altKey || typingIn(event.target)) return;
    if (pair(first, event.key.toLowerCase())) taken(event);
  };
  const press = (event: KeyEvent) => {
    if (event.defaultPrevented) return;
    const mod = event.metaKey || event.ctrlKey;
    if (mod && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "f") {
      taken(event);
      search();
      return;
    }
    if (typingIn(event.target)) return;
    const listsProjects =
      s.scope.kind === "projects" ||
      s.scope.kind === "team_projects" ||
      (s.scope.kind === "view" && s.list.view?.kind === "projects");
    const keysOfView =
      s.scope.kind === "inbox"
        ? inboxKeys(s, a)
        : listsProjects
          ? projectsKeys
          : s.scope.kind === "project" && !s.listing
            ? projectKeys
            : layout === "calendar"
              ? calendarKeys
              : listKeys;
    const here =
      s.scope.kind === "inbox" || s.scope.kind === "project" || listsProjects || s.listing;
    if (pageKeys(event) || (!s.pageTask && here && keysOfView(event))) taken(event);
  };
  return {
    keys: {
      onKeyDownCapture,
      // An open menu or dialog has keys of its own, and React passes them up to here.
      onKeyDown: (event: KeyEvent) => {
        if (root.current?.contains(event.target as Node)) press(event);
      },
    },
    /** A key pressed while nothing on the page has the focus. */
    onUnfocusedKey: (event: KeyEvent) => {
      onKeyDownCapture(event);
      press(event);
    },
  };
}
