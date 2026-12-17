import { renderHook } from "@testing-library/react";
import { it, expect } from "vitest";
import { useArtifactList, updatedSince } from "./artifact_list_view";
import type { Artifact } from "./artifact_types";

it("uses local day boundaries plus seven and thirty rolling days", () => {
  const now = new Date(2026, 7, 1, 11, 22).getTime();
  expect(updatedSince("today", now)).toBe(new Date(2026, 7, 1).getTime());
  expect(updatedSince("week", now)).toBe(now - 7 * 86400000);
  expect(updatedSince("month", now)).toBe(now - 30 * 86400000);
  expect(updatedSince("all", now)).toBeNull();
});
it("combines checked types with existing project, agent, name, and sort filters", () => {
  const rows = ["brief.txt", "brief.csv", "brief.png", "work.md", "brief.md"].map(
    (name, i) =>
      ({
        id: String(i),
        name,
        mime: name.endsWith("png") ? "image/png" : "text/plain",
        agent_id: i === 4 ? "other" : "writer",
      }) as Artifact,
  );
  const projects = new Map(rows.map((item) => [item.id, ["project"]]));
  const { result } = renderHook(() =>
    useArtifactList(rows, projects, {
      agent: "writer",
      project: "project",
      needle: "brief",
      kindFilter: ["note", "sheets"],
      order: "name",
      direction: "asc",
      updated: "all",
    }),
  );
  expect(result.current.map((item) => item.name)).toEqual(["brief.csv", "brief.txt"]);
});
