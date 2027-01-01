import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { formatDollarsCents } from "@misty/agent-kit/bots/botCardWords";
import type { BotExchangeKind, BotExchangeRecord } from "@misty/agent-kit/bots/botExchangeTypes";
import { formatDurationSeconds } from "@misty/agent-kit/bots/botJobWords";
import { exchangeIsOpen, exchangeStates } from "@misty/agent-kit/bots/delegations";
import {
  Badge,
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  Field,
  Notice,
  OptionRow,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { BotFace } from "./BotRow";
import { useBotName, useDeviceName } from "./names";
import { Quiet, Section } from "./parts";

/** What a Bot was asked by my other Bots, and what it asked of them. */
export function ExchangesPart({ bot }: { bot: SignedBotRecord }) {
  const all = useBots((state) => state.exchanges);
  const exchanges = all.filter((item) => item.from_bot_id === bot.id || item.to_bot_id === bot.id);
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Section
        title="Between my Bots"
        count={exchanges.length}
        add={{ label: "Ask another Bot", onPress: () => setAsking(true) }}
      >
        {exchanges.length ? (
          <View className="gap-2 px-3">
            {exchanges.map((item) => (
              <ExchangeCard key={item.id} exchange={item} />
            ))}
          </View>
        ) : (
          <Quiet>No questions or jobs between this Bot and your others yet.</Quiet>
        )}
      </Section>
      <AskSheet bot={bot} open={asking} onClose={() => setAsking(false)} />
    </>
  );
}

function ExchangeCard({ exchange }: { exchange: BotExchangeRecord }) {
  const nameOfBot = useBotName();
  const nameOf = useDeviceName();
  const { doing, problem, run } = useDoing();
  const [whole, setWhole] = useState(false);
  const { label, tone } = exchangeStates[exchange.state];
  const spent = [
    exchange.working_seconds > 0 && formatDurationSeconds(exchange.working_seconds),
    formatDollarsCents(exchange.cost_cents),
  ].filter(Boolean);
  const long = exchange.response.length > 400;
  return (
    <View className="gap-2 rounded-xl bg-row-hover p-3.5">
      <View className="flex-row flex-wrap items-center gap-2">
        <Text
          weight="semibold"
          tone="bright"
          className="min-w-0 shrink"
        >{`${nameOfBot(exchange.from_bot_id)} → ${nameOfBot(exchange.to_bot_id)}`}</Text>
        <Badge label={exchange.kind === "ask" ? "Question" : "Job"} />
        <Badge label={label} tone={tone} />
      </View>
      <Text>{exchange.prompt}</Text>
      {exchange.response ? (
        <View className="gap-1.5 rounded-lg bg-charcoal-bg px-3 py-2">
          <Text size="meta">
            {whole || !long ? exchange.response : `${exchange.response.slice(0, 400)}…`}
          </Text>
          {long ? (
            <Button
              size="sm"
              variant="quiet"
              label={whole ? "Show less" : "Show all"}
              className="self-start"
              onPress={() => setWhole(!whole)}
            />
          ) : null}
        </View>
      ) : null}
      {exchange.taint_private || exchange.taint_outside ? (
        <View className="flex-row flex-wrap gap-1.5">
          {exchange.taint_private ? <Badge label="Private" tone="amber" /> : null}
          {exchange.taint_outside ? <Badge label="From outside" tone="amber" /> : null}
        </View>
      ) : null}
      <Text size="caption" tone="muted">
        {[
          exchange.device_id && nameOf(exchange.device_id),
          ...spent,
          new Date(exchange.created_at).toLocaleString(),
        ]
          .filter(Boolean)
          .join(", ")}
      </Text>
      {problem ? <Notice tone="error" message={problem} /> : null}
      {exchangeIsOpen(exchange) ? (
        <Button
          label="Cancel"
          busy={Boolean(doing)}
          className="self-end"
          onPress={() => void run("cancel", () => useBots.getState().cancelExchange(exchange.id))}
        />
      ) : null}
    </View>
  );
}

function AskSheet({
  bot,
  open,
  onClose,
}: {
  bot: SignedBotRecord;
  open: boolean;
  onClose: () => void;
}) {
  const bots = useBots((state) => state.bots);
  const others = bots.filter((item) => item.id !== bot.id && !item.disabled_at);
  const [kind, setKind] = useState<BotExchangeKind>("ask");
  const [picked, setPicked] = useState<string>();
  const [text, setText] = useState("");
  const { doing, problem, run } = useDoing();
  const target = others.find((item) => item.id === picked) ?? others[0];
  const send = () =>
    run("send", async () => {
      if (!target) return;
      await useBots
        .getState()
        .startExchange({ kind, fromBotId: bot.id, toBotId: target.id, text: text.trim() });
      setText("");
      onClose();
    });
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={`From ${bot.name}`}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button
            size="lg"
            variant="quiet"
            label="Cancel"
            disabled={Boolean(doing)}
            onPress={onClose}
          />
          <Button
            size="lg"
            variant="primary"
            label={kind === "ask" ? "Ask" : "Give job"}
            busy={Boolean(doing)}
            disabled={!target || !text.trim()}
            onPress={() => void send()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 pb-2">
        <View className="gap-3 px-3">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <ChoiceGroup
            label="What it sends"
            value={kind}
            options={[
              { value: "ask", label: "Ask" },
              { value: "delegate", label: "Give job" },
            ]}
            onChange={setKind}
          />
        </View>
        {others.length ? (
          <View>
            <SectionHeading title="To" />
            <View accessibilityRole="radiogroup" accessibilityLabel="To">
              {others.map((item) => (
                <OptionRow
                  key={item.id}
                  label={item.name}
                  mark={<BotFace bot={item} />}
                  selected={item.id === target?.id}
                  onPress={() => setPicked(item.id)}
                />
              ))}
            </View>
          </View>
        ) : (
          <Quiet>You have no other Bot yet. Make a second one first.</Quiet>
        )}
        <View className="px-3">
          <Field
            multiline
            label={kind === "ask" ? "Question" : "Job"}
            value={text}
            onChangeText={setText}
            className="min-h-24"
          />
        </View>
      </View>
    </BottomSheet>
  );
}
