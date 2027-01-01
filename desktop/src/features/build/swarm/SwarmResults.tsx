import {
  CodeBlock,
  Disclosure,
  EmptyState,
  PaneLoading,
  PropertyList,
  RowGroupSection,
  RowGroupStack,
  StateMark,
  Text,
} from "@misty-ui/desktop";
import { swarmResult, type SwarmCheck, type SwarmDetails } from "@misty/agent-kit/build/swarms";
import { timeWords } from "./swarmWords";
import { useSwarmRead, type SwarmPlace } from "./useSwarms";

const checkWords: Record<SwarmCheck["state"], string> = {
  passed: "Passed",
  failed: "Failed",
  not_run: "Not run",
};

/** What came out: the coordinator's report, the branch everything is joined in, and the checks on it. */
export function SwarmResults({
  place,
  swarm,
  live,
}: {
  place: SwarmPlace;
  swarm: SwarmDetails;
  live: boolean;
}) {
  const { data, error, refresh } = useSwarmRead(place, live ? "result" : null, () =>
    swarmResult({ swarm: place.swarm }, place.host),
  );
  if (!data)
    return (
      <PaneLoading
        label="Reading the result"
        what="the result"
        error={error}
        onRetry={() => void refresh()}
      />
    );
  const joined = swarm.plan.filter((part) => part.joined).length;
  return (
    <RowGroupStack>
      <RowGroupSection title="Report">
        {data.summary ? (
          <div className="grid gap-2 px-2 py-2">
            <Text size="control" wrap className="whitespace-pre-wrap">
              {data.summary}
            </Text>
            {data.not_checked ? (
              <Text size="meta" tone="muted" wrap>
                {`Not checked: ${data.not_checked}`}
              </Text>
            ) : null}
          </div>
        ) : (
          <EmptyState inline title="The coordinator reports here when it is done" />
        )}
      </RowGroupSection>
      <RowGroupSection
        title="Joined work"
        description="It stays on this branch until you merge it. Misty doesn’t push it."
      >
        <PropertyList
          layout="stacked"
          label="Joined work"
          items={[
            { label: "Branch", value: data.branch },
            ...(swarm.base_branch ? [{ label: "Began from", value: swarm.base_branch }] : []),
            ...(data.checkout ? [{ label: "Folder", value: data.checkout }] : []),
            { label: "Chats joined", value: `${joined} of ${swarm.plan.length}` },
          ]}
        />
      </RowGroupSection>
      <RowGroupSection title="Checks" count={data.checks.length || undefined}>
        {data.checks.length ? (
          data.checks.map((check) => (
            <div key={check.command} className="px-1">
              <Disclosure
                kind="row"
                defaultOpen={check.state === "failed"}
                title={
                  <span className="flex min-w-0 items-center gap-2">
                    {check.state === "not_run" ? null : (
                      <StateMark
                        kind={check.state === "passed" ? "done" : "failed"}
                        label={checkWords[check.state]}
                      />
                    )}
                    <Text size="control" className="flex-1">
                      {check.command}
                    </Text>
                    <Text size="meta" tone="muted">
                      {`${checkWords[check.state]}, ${timeWords(check.at)}`}
                    </Text>
                  </span>
                }
              >
                {check.output ? (
                  <div className="misty-scrollbar-stable max-h-72 overflow-y-auto pb-2">
                    <CodeBlock code={check.output} wrap />
                  </div>
                ) : (
                  <Text size="meta" tone="muted">
                    It wrote nothing
                  </Text>
                )}
              </Disclosure>
            </div>
          ))
        ) : (
          <EmptyState inline title="No check ran yet" />
        )}
      </RowGroupSection>
    </RowGroupStack>
  );
}
