import { useEffect, useState } from "react";
import { StoreSheetSection, Text } from "@misty/ui";
import { SkillMarkdown, skillsHubAPI } from "@/features/engine-config/skills";

export function HowToUse({ kind, name }: { kind: "skills" | "plugins"; name: string }) {
  return (
    <StoreSheetSection title="How to use it">
      {kind === "skills" ? (
        <div className="grid gap-2">
          <Text as="p" size="body" wrap className="m-0">
            Your agents use it on their own: when a request fits what it does, the engine reads its
            instructions and follows them. There's nothing to turn on.
          </Text>
          <Text as="p" size="body" wrap className="m-0">
            To use it on purpose, name it in your message, such as “Use the {name} skill to …”.
          </Text>
        </div>
      ) : (
        <div className="grid gap-2">
          <Text as="p" size="body" wrap className="m-0">
            It adds what's inside to your engines: its skills work on their own when a request fits,
            and its commands are yours to run.
          </Text>
          <Text as="p" size="body" wrap className="m-0">
            In a chat with an agent on an engine that has it, type / to see its commands, then pick
            one or type its name.
          </Text>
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
