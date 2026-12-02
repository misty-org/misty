import { describe, it, expect } from "vitest";
import { AgentProfileInputSchema } from "@/shared/schemas/native_agents_schema";
describe("native personal agents", () => {
  it("defaults to personal instructions and no implicit app assignments", () => {
    const agent = AgentProfileInputSchema.parse({
      name: "Communications",
      role: "Launch communications",
    });
    expect(agent.enabled).toBe(true);
    expect(AgentProfileInputSchema.safeParse({ ...agent, app_ids: ["linear"] }).success).toBe(
      false,
    );
  });
});
