// Adapted from T3 Code threadDetailsItems.ts and ThreadDetailsMachineLoad.tsx (3230a8a3, MIT).
// Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { createDeviceSetting } from "@/shared/lib/device_setting";

// Persist IDs only. A device preference must never contain agent or workspace data.
const sections = {
  environment: "Environment",
  session: "Session",
  connectors: "Connectors",
  context: "Context",
  tasks: "Goals and tasks",
  outputs: "Outputs",
  changes: "Changes",
  turns: "Turns",
  machineLoad: "Machine load",
};
export type ActivityId = keyof typeof sections;
const defaultOrder = Object.keys(sections) as ActivityId[];
const visibleByDefault = (id: ActivityId) => id !== "machineLoad";

interface Layout {
  order: ActivityId[];
  visibility: Partial<Record<ActivityId, boolean>>;
}
export const defaultActivity: Layout = { order: [], visibility: {} };

function cleanLayout(stored: unknown): Layout {
  if (!stored || typeof stored !== "object") return defaultActivity;
  const { order, visibility } = stored as Partial<Layout>;
  const visible: Layout["visibility"] = {};
  for (const id of defaultOrder) {
    const value = visibility?.[id];
    if (typeof value === "boolean" && value !== visibleByDefault(id)) visible[id] = value;
  }
  return {
    order: Array.isArray(order)
      ? [...new Set(order.filter((id) => defaultOrder.includes(id)))]
      : [],
    visibility: visible,
  };
}

export const useActivityLayout = createDeviceSetting<Layout>({
  scope: "agent-activity-layout",
  defaults: defaultActivity,
  normalize: cleanLayout,
});

// Keep saved order. Insert newly introduced sections next to their default predecessor.
function resolveOrder(saved: ActivityId[]) {
  const order = saved.slice();
  defaultOrder.forEach((id, index) => {
    if (order.includes(id)) return;
    const previous = defaultOrder[index - 1];
    order.splice(previous === undefined ? 0 : order.indexOf(previous) + 1, 0, id);
  });
  return order;
}

export function activityItems(stored: unknown) {
  const { order, visibility } = cleanLayout(stored);
  return resolveOrder(order).map((id) => ({
    id,
    label: sections[id],
    visible: visibility[id] ?? visibleByDefault(id),
  }));
}

export function moveActivitySection(current: Layout, id: ActivityId, target: ActivityId): Layout {
  const order = resolveOrder(current.order);
  const from = order.indexOf(id);
  const to = order.indexOf(target);
  if (from < 0 || to < 0 || from === to) return current;
  order.splice(from, 1);
  order.splice(to, 0, id);
  return { ...current, order: order.join() === defaultOrder.join() ? [] : order };
}

export function showActivitySection(current: Layout, id: ActivityId, visible: boolean): Layout {
  const visibility = { ...current.visibility };
  if (visible === visibleByDefault(id)) delete visibility[id];
  else visibility[id] = visible;
  return { ...current, visibility };
}
