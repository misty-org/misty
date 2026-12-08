import { addDays, createUiMemory, dayString } from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import type { SpaceTask, TaskLabel, TaskPriority, TaskStatus } from "./task_types";

type Step = {
  title: string;
  status: TaskStatus;
  priority: TaskPriority;
  start?: number;
  due?: number;
  description: string;
  subtasks?: [string, boolean][];
};

const labelName = "Getting started";
const labelTone = 3;

const steps: Step[] = [
  {
    title: "Welcome to Projects",
    status: "done",
    priority: "none",
    start: -5,
    due: -5,
    description: [
      "This Project is where your team's work with agents lives: its tasks, its agents, their memory and the artifacts everyone shares.",
      "These tasks walk you through it. Tick each one off as you go, or delete them all once you know your way around.",
    ].join("\n\n"),
  },
  {
    title: "Make your first agent",
    status: "done",
    priority: "high",
    start: -4,
    due: -3,
    subtasks: [
      ["Pick its engine", true],
      ["Give it a name and instructions", true],
    ],
    description: [
      "An agent is yours to make: a name, instructions and a face, running on one engine (Claude Code, Codex, Grok or Antigravity).",
      "1. In the sidebar, press **+** next to Agents.\n2. Pick this Project, and an engine, or install one if you don't have it yet.\n3. Tell it what it's for in a sentence or two.",
    ].join("\n\n"),
  },
  {
    title: "Chat with your agent",
    status: "in_progress",
    priority: "high",
    start: 0,
    due: 1,
    subtasks: [
      ["Send your agent a first message", false],
      ["Watch its steps as it works", false],
    ],
    description: [
      "Every chat works in a folder of its own on this computer, so your agents can work side by side without stepping on each other.",
      "1. Open your agent and send it a first message.\n2. Open its steps to see what it did, one by one.",
    ].join("\n\n"),
  },
  {
    title: "Add what it made to artifacts",
    status: "in_review",
    priority: "medium",
    start: 1,
    due: 3,
    description: [
      "What an agent makes stays on this computer until you add it to the Project's artifacts, where everyone in the Project sees it and every upload is a new version you can go back to.",
      '1. Ask your agent for something to keep, like "make a logo for this project".\n2. Add it to artifacts, or ask the agent to.\n3. Find it under Artifacts, with every version.',
    ].join("\n\n"),
  },
  {
    title: "Give a task to an agent",
    status: "todo",
    priority: "medium",
    start: 5,
    due: 5,
    description: [
      "Tasks can go to an agent as well as a person. Giving it one starts a thread of its chat with the task as its brief.",
      "1. Open any task and set its assignee to your agent.\n2. What the thread adds to artifacts shows on the task.",
    ].join("\n\n"),
  },
  {
    title: "Look at what your agent remembers",
    status: "backlog",
    priority: "none",
    description: [
      "Your agents keep notes in this Project as they work: what you prefer, what they learned. You can read and change every one.",
      "1. Open this Project's menu at the top of the rail.\n2. Choose **Memory** and pick an agent.",
    ].join("\n\n"),
  },
  {
    title: "Plan a week on the schedule",
    status: "backlog",
    priority: "none",
    description:
      "Give tasks a start and a due date and they show on Schedule, as a month or as a timeline. Drag a bar to move its dates.",
  },
  {
    title: "Sort your tasks with labels",
    status: "backlog",
    priority: "none",
    description: `Labels group tasks across statuses. These tasks wear **${labelName}**; make your own from Labels in this Project's menu.`,
  },
];

export const gettingStartedCards = [
  { step: 1, label: "Make an agent" },
  { step: 2, label: "Chat with your agent" },
  { step: 3, label: "Add to artifacts" },
  { step: 4, label: "Give a task to an agent" },
] as const;

type Started = { tasks: string[]; hidden?: boolean };

export const gettingStarted = createUiMemory<Started>({
  scope: "projects-getting-started",
  normalize: (stored) =>
    stored && typeof stored === "object" && Array.isArray((stored as Started).tasks)
      ? (stored as Started)
      : undefined,
});

async function labelIn(spaceId: string, known: TaskLabel[]): Promise<TaskLabel> {
  const found = known.find((label) => label.name === labelName);
  if (found) return found;
  const fresh = (await tasksAPI.labels(spaceId)).labels.find((label) => label.name === labelName);
  return fresh ?? tasksAPI.createLabel(spaceId, labelName, labelTone);
}

export async function addGettingStarted(
  spaceId: string,
  projectId: string,
  options: { labels?: TaskLabel[]; assignee?: string } = {},
): Promise<SpaceTask[]> {
  const label = await labelIn(spaceId, options.labels ?? []);
  const now = new Date();
  const on = (offset?: number) =>
    offset === undefined ? undefined : dayString(addDays(now, offset));
  const made: SpaceTask[] = [];
  for (const step of steps) {
    const task = await tasksAPI.createTask(spaceId, {
      project_id: projectId,
      title: step.title,
      description: step.description,
      status: step.status,
      priority: step.priority,
      label_ids: [label.id],
      assignee_user_id: options.assignee,
      start_on: on(step.start),
      due_on: on(step.due),
    });
    made.push(task);
    for (const [title, done] of step.subtasks ?? []) {
      await tasksAPI.createTask(spaceId, {
        project_id: projectId,
        title,
        status: done ? "done" : "todo",
        parent_task_id: task.id,
      });
    }
  }
  gettingStarted.set(projectId, {
    tasks: gettingStartedCards.map((card) => made[card.step].id),
  });
  return made;
}
