import { useCallback, useMemo, useState } from "react";
import { Play } from "lucide-react";
import {
  AgentLogo,
  Badge,
  Button,
  Field,
  FieldError,
  ListRow,
  OptionSelect,
  Spinner,
  Text,
  type SelectOption,
} from "@misty-ui/desktop";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { supportsAccountProfiles } from "@misty/agent-kit/engines/engineNames";
import type { AccountProfileView } from "@api/native/accountProfiles";
import { hasTauriInternals } from "@shared/platform/tauri";
import { ROUTING_PROBLEM_OPTIONS } from "./modelRoutingEngine";
import { probeAndTestModelRouting, type ModelProbeResult } from "./modelRoutingProbe";
import type { ModelRoutingConfig, RoutingProblemKind } from "./modelRoutingStore";
import { useRoutingUsageSnapshots } from "./routingUsage";

const LOCAL_PROFILE_VALUE = "__local__";
const DEFAULT_MODEL_VALUE = "__default__";

export function ModelRoutingTester({
  config,
  engineOptions,
  modelsByEngine,
  profilesByEngine,
}: {
  config: ModelRoutingConfig;
  engineOptions: readonly SelectOption[];
  modelsByEngine: Record<string, EngineModel[]>;
  profilesByEngine: Record<string, AccountProfileView[]>;
}) {
  const usageSnapshots = useRoutingUsageSnapshots(true);
  const [testEngine, setTestEngine] = useState<string>("claude");
  const [testProfileId, setTestProfileId] = useState<string>(LOCAL_PROFILE_VALUE);
  const [testModel, setTestModel] = useState<string>(DEFAULT_MODEL_VALUE);
  const [testProblem, setTestProblem] = useState<RoutingProblemKind>("rate_limit");
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<ModelProbeResult | null>(null);
  const [testError, setTestError] = useState<string>("");

  const testProfileOptions = useMemo(() => {
    const list = profilesByEngine[testEngine] ?? [];
    const options = [{ value: LOCAL_PROFILE_VALUE, label: "Local sign-in" }];
    if (supportsAccountProfiles(testEngine)) {
      for (const profile of list) {
        options.push({
          value: profile.id,
          label: profile.signedIn === false ? `${profile.name} (signed out)` : profile.name,
        });
      }
    }
    return options;
  }, [profilesByEngine, testEngine]);

  const testModelOptions = useMemo(() => {
    const list = modelsByEngine[testEngine] ?? [];
    const options = [{ value: DEFAULT_MODEL_VALUE, label: "Engine default model" }];
    for (const model of list) {
      options.push({ value: model.id, label: model.runs || model.label || model.id });
    }
    return options;
  }, [modelsByEngine, testEngine]);

  const handleRunTest = useCallback(async () => {
    if (testing) return;
    setTesting(true);
    setTestError("");
    try {
      const profileObj =
        testProfileId !== LOCAL_PROFILE_VALUE
          ? (profilesByEngine[testEngine] ?? []).find((p) => p.id === testProfileId)
          : undefined;
      const result = await probeAndTestModelRouting({
        config,
        engine: testEngine,
        profileId: profileObj ? profileObj.id : null,
        profileLabel: profileObj ? profileObj.name : "Local sign-in",
        modelId: testModel === DEFAULT_MODEL_VALUE ? "" : testModel,
        problem: testProblem,
        usageSnapshots,
      });
      setTestResult(result);
    } catch (reason) {
      setTestError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setTesting(false);
    }
  }, [
    config,
    profilesByEngine,
    testEngine,
    testModel,
    testProblem,
    testProfileId,
    testing,
    usageSnapshots,
  ]);

  return (
    <div className="grid w-full gap-3">
      <div className="grid gap-2 sm:grid-cols-2">
        <Field label="Engine">
          <OptionSelect
            aria-label="Test engine"
            value={testEngine}
            options={engineOptions}
            onValueChange={(next) => {
              setTestEngine(next);
              setTestProfileId(LOCAL_PROFILE_VALUE);
              setTestModel(DEFAULT_MODEL_VALUE);
            }}
          />
        </Field>
        <Field label="Account">
          <OptionSelect
            aria-label="Test account"
            value={testProfileId}
            options={testProfileOptions}
            onValueChange={setTestProfileId}
          />
        </Field>
        <Field label="Model">
          <OptionSelect
            aria-label="Test model"
            value={testModel}
            options={testModelOptions}
            onValueChange={setTestModel}
          />
        </Field>
        <Field label="Simulated problem">
          <OptionSelect
            aria-label="Simulated problem"
            value={testProblem}
            options={[...ROUTING_PROBLEM_OPTIONS]}
            onValueChange={(value) => setTestProblem(value as RoutingProblemKind)}
          />
        </Field>
      </div>

      <div className="flex items-center gap-2">
        <Button
          variant="primary"
          icon={Play}
          disabled={testing || !hasTauriInternals()}
          onClick={() => void handleRunTest()}
        >
          Test model
        </Button>
        {testing ? <Spinner /> : null}
        {!hasTauriInternals() ? (
          <Text size="caption" tone="muted" wrap>
            Live CLI probes are available in the desktop app.
          </Text>
        ) : null}
      </div>

      <FieldError message={testError || undefined} />

      {testResult ? (
        <div className="grid gap-2.5">
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              <Badge
                tone={
                  testResult.readiness === "ready"
                    ? "green"
                    : testResult.readiness === "error" || testResult.readiness === "not_installed"
                      ? "red"
                      : "amber"
                }
              >
                {testResult.readinessLabel}
              </Badge>
              <AgentLogo agent={testResult.engine} />
              <Text size="control" weight="medium" tone="bright" full>
                {testResult.engineLabel} ({testResult.profileLabel})
              </Text>
            </div>
            <Text size="caption" tone="muted" className="tabular-nums">
              {testResult.latencyMs} ms
            </Text>
          </div>

          <Text size="meta" tone="muted" wrap>
            {testResult.detail}
          </Text>

          {testResult.plan.matchedTierName ? (
            <Text size="caption" tone="muted" wrap>
              Matched tier: {testResult.plan.matchedTierName}
            </Text>
          ) : null}

          <div className="grid">
            {testResult.plan.trace.map((step) => (
              <ListRow
                key={step.id}
                leading={step.engine ? <AgentLogo agent={step.engine} /> : undefined}
                label={step.candidateLabel}
                description={`${step.stepLabel}, ${step.why}`}
                badge={
                  step.status === "chosen" ? (
                    <Badge tone="green">Goes here</Badge>
                  ) : (
                    <Badge variant="outline">Skipped</Badge>
                  )
                }
              />
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
