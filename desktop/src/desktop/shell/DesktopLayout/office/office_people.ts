import type { OfficeAgent, OfficeBuilding, OfficeRoom } from "@misty/ui";
import type { IdleAgent } from "./office_seats";

/** One of the person's agents, before the office decides where it goes. */
export interface OfficeWorker {
  agent: OfficeAgent;
  /** The computer it lives on. */
  hostId: string;
  roomId: string;
  roomName: string;
  /** When it last did something. */
  at: number;
  /** When it was made, which sets the order of the desks. */
  made: number;
  /** Where its chat opens. */
  route: string;
  /** "Claude in web-app, on MacBook Pro". */
  where: string;
  /** The agent that started it. */
  parentId?: string;
}

export interface OfficeComputer {
  id: string;
  name: string;
  portable: boolean;
  online: boolean;
}

/** A project, in the order Build has them. */
export interface OfficeProject {
  id: string;
  name: string;
  hostId: string;
}

export interface OfficePlan {
  buildings: OfficeBuilding[];
  idle: IdleAgent[];
  /** Everyone, by id, for the lounge and the card. */
  workers: ReadonlyMap<string, OfficeWorker>;
  /** Which agent stands for another: a helper beside the desk of the one that started it. */
  standsFor: ReadonlyMap<string, string>;
}

/** Of an offline computer's agents, the ones shown asleep at their desks. */
const mostAsleep = 3;
export const botsRoom = "bots";

const waitsForPerson = ({ agent }: OfficeWorker) =>
  agent.state === "needs_you" || agent.state === "done" || agent.state === "failed";
const isActive = (worker: OfficeWorker) =>
  worker.agent.state === "working" || waitsForPerson(worker);

/**
 * Puts everyone in their place. Those at work, asking, or done with something not yet seen have a desk in
 * their project's room. A helper at work stands beside the desk of the agent that started it, unless it
 * needs the person itself. The rest are idle, and the lounge decides which of them have a seat.
 */
export function planOffice(
  all: readonly OfficeWorker[],
  computers: readonly OfficeComputer[],
  projects: readonly OfficeProject[],
  mayAddIn: (projectId: string) => boolean,
): OfficePlan {
  const workers = new Map(all.map((worker) => [worker.agent.id, worker]));
  const standsFor = new Map<string, string>();
  const helpers = new Map<string, number>();
  const online = new Set(computers.filter((item) => item.online).map((item) => item.id));
  const desks: OfficeWorker[] = [];
  const idle: IdleAgent[] = [];

  for (const worker of all) {
    const { id, state } = worker.agent;
    if (!online.has(worker.hostId)) continue;
    const parent = worker.parentId ? workers.get(worker.parentId) : undefined;
    if (state === "working" && parent && isActive(parent) && online.has(parent.hostId)) {
      let top = parent;
      const seen = new Set([id]);
      while (top.parentId && !seen.has(top.agent.id)) {
        seen.add(top.agent.id);
        const above = workers.get(top.parentId);
        if (!above || top.agent.state !== "working" || !isActive(above)) break;
        top = above;
      }
      standsFor.set(id, top.agent.id);
      helpers.set(top.agent.id, (helpers.get(top.agent.id) ?? 0) + 1);
    } else if (isActive(worker)) desks.push(worker);
    // A helper that is done has nothing more to do, so it goes home at once.
    else if (!worker.parentId) idle.push({ id, idleSince: worker.at });
  }

  const order = new Map(projects.map((project, index) => [project.id, index]));
  const buildings = computers.flatMap((computer, index): OfficeBuilding[] => {
    const here = all.filter((worker) => worker.hostId === computer.id && !worker.parentId);
    const shown = computer.online
      ? desks.filter((worker) => worker.hostId === computer.id)
      : here
          .toSorted((a, b) => Number(isActive(b)) - Number(isActive(a)) || b.at - a.at)
          .slice(0, mostAsleep)
          .map((worker) => ({ ...worker, agent: asleep(worker) }));
    if (index > 0 && !here.length && !shown.length) return [];

    const names = new Map<string, string>();
    for (const project of projects)
      if (project.hostId === computer.id) names.set(project.id, project.name);
    for (const worker of here)
      if (!names.has(worker.roomId)) names.set(worker.roomId, worker.roomName);
    const place = (id: string) => (id === botsRoom ? Infinity : (order.get(id) ?? projects.length));
    const ids = [...names.keys()].sort(
      (a, b) => place(a) - place(b) || names.get(a)!.localeCompare(names.get(b)!),
    );

    const rooms: OfficeRoom[] = [];
    const quiet: string[] = [];
    for (const id of ids) {
      const inside = shown.filter((worker) => worker.roomId === id).toSorted(byArrival);
      if (!inside.length) {
        quiet.push(names.get(id)!);
        continue;
      }
      rooms.push({
        id: `${computer.id}/${id}`,
        name: names.get(id)!,
        offersNew: computer.online && mayAddIn(id),
        agents: inside.map(({ agent }) => {
          const extra = (agent.helpers ?? 0) + (helpers.get(agent.id) ?? 0);
          return extra ? { ...agent, helpers: extra } : agent;
        }),
      });
    }
    // With nobody at work there is still one desk to start somebody at.
    if (!rooms.length && index === 0) {
      const first = projects.find(
        (project) => project.hostId === computer.id && mayAddIn(project.id),
      );
      if (first) {
        rooms.push({
          id: `${computer.id}/${first.id}`,
          name: first.name,
          agents: [],
          offersNew: true,
        });
        quiet.splice(quiet.indexOf(first.name), 1);
      }
    }
    return [
      {
        id: computer.id,
        name: computer.name,
        portable: computer.portable,
        offline: !computer.online,
        rooms,
        quiet,
      },
    ];
  });
  return { buildings, idle, workers, standsFor };
}

/** The same order whatever they do, and a new one comes last, so nobody changes desks for it. */
const byArrival = (a: OfficeWorker, b: OfficeWorker) =>
  a.made - b.made || a.agent.id.localeCompare(b.agent.id);

const asleep = (worker: OfficeWorker): OfficeAgent => ({
  ...worker.agent,
  state: "offline",
  asks: undefined,
  helpers: undefined,
  doing: isActive(worker) && worker.agent.state !== "done" ? "Waits until it’s back" : "Asleep",
});
