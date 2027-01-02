import { describe, expect, it } from "vitest";
import {
  buildAiTranslationPrompt,
  buildDraftFromExternalWorkflow,
  buildDraftFromLocalSchedule,
  parseExternalWorkflowText,
} from "./externalWorkflowParser";

describe("external_workflow_parser", () => {
  it("parses n8n JSON, strips credentials & secrets, and flags inbound webhooks", () => {
    const n8n = JSON.stringify({
      name: "Inbound Stripe Alert",
      nodes: [
        {
          id: "1",
          name: "Stripe Webhook",
          type: "n8n-nodes-base.webhook",
          parameters: { webhookSecret: "whsec_supersecret1234567890" },
          credentials: {
            stripeApi: { id: "cred-1", apiKey: "sk-live-secretsecretsecretsecret" },
          },
        },
        {
          id: "2",
          name: "Post Slack",
          type: "n8n-nodes-base.slack",
          parameters: { text: "Paid! token xoxb-1234567890-1234567890-abcdef" },
        },
      ],
      connections: {
        "Stripe Webhook": { main: [[{ node: "Post Slack", type: "main", index: 0 }]] },
      },
    });

    const parsed = parseExternalWorkflowText(n8n);
    expect(parsed.format).toBe("n8n");
    expect(parsed.hasInboundWebhook).toBe(true);
    expect(parsed.webhookNotes.length).toBe(1);
    expect(parsed.scrubbedSecretSlots.length).toBeGreaterThan(0);
    expect(parsed.sanitizedSummary).not.toContain("whsec_supersecret");
    expect(parsed.sanitizedSummary).not.toContain("sk-live-secret");
    expect(parsed.sanitizedSummary).not.toContain("xoxb-1234567890");
    expect(parsed.setupChecklist.some((item) => item.kind === "secret")).toBe(true);
    expect(parsed.setupChecklist.some((item) => item.kind === "trigger")).toBe(true);

    const prompt = buildAiTranslationPrompt(parsed, "polling-trigger");
    expect(prompt).toContain("polling trigger");
    expect(prompt).not.toContain("sk-live-secret");

    const draft = buildDraftFromExternalWorkflow(parsed, { webhookReplacement: "schedule" });
    expect(draft.blocks?.start_1?.type).toBe("schedule");
  });

  it("parses Make blueprint JSON and Zapier JSON", () => {
    const make = JSON.stringify({
      name: "Make Sync",
      flow: [
        { id: 1, module: "gateway:CustomWebHook" },
        { id: 2, module: "slack:ActionPostMessage", parameters: { apiKey: "secret-abc" } },
      ],
    });
    const parsedMake = parseExternalWorkflowText(make);
    expect(parsedMake.format).toBe("make");
    expect(parsedMake.hasInboundWebhook).toBe(true);
    expect(parsedMake.edges).toEqual([{ from: "1", to: "2" }]);

    const zap = JSON.stringify({
      zaps: [
        {
          title: "Daily Digest",
          steps: [
            { id: "s1", app: "schedule", action: "every_day" },
            {
              id: "s2",
              app: "gmail",
              action: "send_email",
              authToken: "Bearer secret-token-1234567890123456",
            },
          ],
        },
      ],
    });
    const parsedZap = parseExternalWorkflowText(zap);
    expect(parsedZap.format).toBe("zapier");
    expect(parsedZap.scheduleCron).toBe("0 9 * * *");
    expect(parsedZap.sanitizedSummary).not.toContain("secret-token-1234567890123456");
  });

  it("parses GitHub Actions YAML schedules and converts local schedules to Schedule -> Bot drafts", () => {
    const gha = `
name: Nightly Check
on:
  schedule:
    - cron: '0 3 * * *'
jobs:
  check:
    steps:
      - name: Run lint
      - run: echo "\${{ secrets.DEPLOY_TOKEN }}"
`;
    const parsed = parseExternalWorkflowText(gha);
    expect(parsed.format).toBe("github-actions");
    expect(parsed.scheduleCron).toBe("0 3 * * *");
    expect(parsed.scrubbedSecretSlots).toContain("DEPLOY_TOKEN");

    const botDraft = buildDraftFromLocalSchedule(
      {
        id: "crontab:1",
        source: "crontab",
        name: "Nightly backup",
        cron: "0 2 * * *",
        summary: "/usr/local/bin/backup.sh",
      },
      "bot",
      "bot-1",
    );
    expect(botDraft.blocks?.schedule_1?.type).toBe("schedule");
    expect(botDraft.blocks?.action_1?.type).toBe("bot");
    expect(botDraft.blocks?.action_1?.values?.bot).toBe("bot-1");
  });
});
