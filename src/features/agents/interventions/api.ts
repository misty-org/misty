export interface AgentInterventionWait {
  id: string;
  runId: string;
  scopeId: string;
  deviceId: string;
  targetLabel: string;
  action: "sign_in" | "account_confirmation" | "challenge" | "open_target" | "review";
  reason: string;
  state: "pending";
  expiresAt: string;
}
