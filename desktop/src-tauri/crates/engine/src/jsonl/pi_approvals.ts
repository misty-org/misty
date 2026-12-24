// Misty loads this into Pi so that every tool waits for Misty's answer before it runs.
export default function (pi) {
  pi.registerCommand("misty-approvals", {
    description: "Lets Misty ask you before Pi acts",
    handler: async () => {},
  });
  pi.on("tool_call", async (event, ctx) => {
    let answer;
    try {
      const call = { id: event.toolCallId, tool: event.toolName, input: event.input };
      answer = await ctx.ui.input("misty-approval", JSON.stringify(call), { signal: ctx.signal });
    } catch {
      answer = undefined;
    }
    if (answer === "allow") return;
    return { block: true, reason: answer || "Nobody allowed this." };
  });
}
