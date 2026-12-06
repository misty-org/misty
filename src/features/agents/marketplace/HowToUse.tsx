import { useEffect, useState } from "react";
import { StoreSheetSection, Text } from "@misty/ui";
import { SkillMarkdown, skillsHubAPI } from "@/features/engine-config/skills";
import { invocationOf } from "./explore_installs";

export function HowToUse({
  kind,
  name,
  engines,
}: {
  kind: "skills" | "plugins";
  name: string;
  engines: { id: string; name: string }[];
}) {
  const slash = engines.filter((engine) => engine.id !== "codex").map((engine) => engine.name);
  const dollar = engines.some((engine) => engine.id === "codex");
  const listed = (names: string[]) =>
    names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}` : names[0];
  return (
    <StoreSheetSection title="How to use it">
      {kind === "skills" ? (
        <div className="grid gap-2">
          <Text as="p" size="body" wrap className="m-0">
            Your agents use it on their own: when a request fits what it does, the engine reads its
            instructions and follows them. There's nothing to turn on.
          </Text>
          {slash.length ? (
            <Text as="p" size="body" wrap className="m-0">
              To use it on purpose in {listed(slash)}, type {invocationOf("claude", name)} in your
              message.
            </Text>
          ) : null}
          {dollar ? (
            <Text as="p" size="body" wrap className="m-0">
              In Codex, type {invocationOf("codex", name)} in your message.
            </Text>
          ) : null}
        </div>
      ) : (
        <div className="grid gap-2">
          <Text as="p" size="body" wrap className="m-0">
            It adds what's inside to your engines, each in the engine's own way: its skills work on
            their own when a request fits, and its commands are yours to run.
          </Text>
          {slash.length ? (
            <Text as="p" size="body" wrap className="m-0">
              In {listed(slash)}, type / and its name, {invocationOf("claude", name)}, to see its
              commands and skills.
            </Text>
          ) : null}
          {dollar ? (
            <Text as="p" size="body" wrap className="m-0">
              In Codex, type {invocationOf("codex", name)} to see its skills.
            </Text>
          ) : null}
        </div>
      )}
    </StoreSheetSection>
  );
}

type Contents = { path: string; markdown: string; truncated: boolean };

export function SkillInstructions({ directory }: { directory: string }) {
  const [content, setContent] = useState<Contents | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    skillsHubAPI.content(directory).then(
      (found) => live && setContent(found),
      (reason: unknown) => live && setError(String(reason)),
    );
    return () => {
      live = false;
    };
  }, [directory]);
  return (
    <StoreSheetSection title="Its instructions">
      <SkillMarkdown
        loading={!content && !error}
        error={error}
        content={content}
        loadingLabel="Loading the skill's instructions"
        failed={
          <Text size="meta" tone="muted" wrap>
            Its instructions couldn't be read.
          </Text>
        }
      />
    </StoreSheetSection>
  );
}
