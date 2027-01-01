import { chatWork, type ChatWork } from "@misty/agent-kit/build/chats";
import { chatPull } from "@misty/agent-kit/build/fixes";
import { chatPlace, machineState } from "@misty/agent-kit/build/machines";
import { chatProof, type ChatProof } from "@misty/agent-kit/build/proof";
import { swarmOf, swarmState } from "@misty/agent-kit/build/swarms";
import { Badge, GroupRow, RowGroup } from "@misty-ui/mobile";
import {
  FlaskConical,
  GitPullRequest,
  Network,
  Repeat,
  SquareDashedBottom,
} from "lucide-react-native";
import type { Conversation } from "@/state/types";
import type { PagesNavigation } from "@/app/shell/pages";
import { swarmState as howItStands } from "@/features/build/swarms/swarmWords";
import { Part, useChatBuild } from "./BuildPage";
import { stageWords } from "./machineWords";
import { pullBadge } from "./pullWords";

/** The proof in a few words. Something that shows older code never counts as shown. */
function proofWords({ checks, items, pictures }: ChatProof): string {
  const running = checks.filter((check) => check.state === "running").length;
  if (running) return `${running} running`;
  const failed = checks.filter(
    (check) => !check.stale && (check.state === "failed" || check.state === "timed_out"),
  ).length;
  if (failed) return `${failed} failed`;
  const stale = checks.filter((check) => check.stale).length;
  if (stale) return `${stale} out of date`;
  if (items.length)
    return `${items.filter((item) => item.done && !item.stale && !item.skipped).length} of ${items.length} shown`;
  const passed = checks.filter((check) => check.state === "passed").length;
  if (passed) return `${passed} passed`;
  return pictures.length
    ? `${pictures.length} ${pictures.length === 1 ? "picture" : "pictures"}`
    : "None yet";
}

function workWords({ waits, loop, goal, paused, limit }: ChatWork): string {
  if (paused) return "Stopped at its limit";
  const parts = [
    loop?.state === "running" ? "Repeats" : undefined,
    goal && goal.state !== "reached"
      ? goal.state === "active"
        ? "Has a goal"
        : "Goal on hold"
      : undefined,
    waits.length
      ? `Waits for ${waits.length === 1 ? "1 thing" : `${waits.length} things`}`
      : undefined,
  ].filter(Boolean);
  if (parts.length) return parts.join(", ");
  return limit.tokens !== null || limit.cost_usd !== null ? "Has a limit" : "Nothing";
}

/** What Misty itself does and keeps for a chat, each row opening its page. */
export function BuildRows({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const { id: conversationId } = conversation;
  const chat = { conversation: conversationId };
  const { asked: proof } = useChatBuild(conversation, "proof", "proof", (host) =>
    chatProof(chat, host),
  );
  const { asked: pull } = useChatBuild(conversation, "fixes", "pull", (host) =>
    chatPull(chat, host),
  );
  const { asked: work } = useChatBuild(conversation, "chats", "work", (host) =>
    chatWork(conversationId, host),
  );
  const { asked: machine } = useChatBuild(conversation, "machines", "row", async (host) => {
    const { place } = await chatPlace(chat, host);
    return place === "machine" ? await machineState(chat, host) : null;
  });
  const { computer, asked: swarm } = useChatBuild(conversation, "swarms", "row", async (host) => {
    const { swarm: id } = await swarmOf(conversationId, host);
    return id ? await swarmState({ swarm: id }, host) : null;
  });
  const linked = pull.answer?.pull;
  const badge = linked && pullBadge(linked);
  return (
    <Part title="Work">
      <RowGroup>
        <GroupRow
          icon={FlaskConical}
          label="Proof"
          value={proof.answer && proofWords(proof.answer)}
          onPress={() => navigation.navigate("ChatProof", { conversationId })}
        />
        <GroupRow
          icon={GitPullRequest}
          label={linked ? `Pull request #${linked.number}` : "Pull request"}
          value={pull.answer && !linked ? "None yet" : undefined}
          end={badge ? <Badge {...badge} /> : undefined}
          spoken={badge?.label}
          onPress={() => navigation.navigate("ChatPull", { conversationId })}
        />
        <GroupRow
          icon={Repeat}
          label="By itself"
          value={work.answer && workWords(work.answer)}
          onPress={() => navigation.navigate("ByItself", { conversationId })}
        />
        {machine.answer ? (
          <GroupRow
            icon={SquareDashedBottom}
            label="Its own computer"
            value={stageWords(machine.answer).short}
            onPress={() => navigation.navigate("ChatMachine", { conversationId })}
          />
        ) : null}
        {swarm.answer && computer ? (
          <GroupRow
            icon={Network}
            label="Swarm"
            value={howItStands(swarm.answer)}
            onPress={() =>
              navigation.navigate("Swarm", {
                computerId: computer.id,
                swarmId: swarm.answer?.id ?? "",
              })
            }
          />
        ) : null}
      </RowGroup>
    </Part>
  );
}
