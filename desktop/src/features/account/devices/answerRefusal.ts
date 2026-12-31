import { errorText } from "@/shared/lib/format";

const sentences: Record<string, (computer: string) => string> = {
  not_found: () => "That agent isn’t running anymore.",
  failed: (computer) =>
    `${computer} couldn’t use that answer. Open the conversation there to see what the agent asks.`,
  remote_control_off: (computer) =>
    `Remote control is off on ${computer}. Turn it on in its Settings.`,
};

/** Why a computer didn't take the answer to an approval. */
export function answerRefusal(name: string, error: unknown): string {
  const computer = name || "That computer";
  const code =
    error instanceof Error && "code" in error && typeof error.code === "string" ? error.code : "";
  const known = Object.hasOwn(sentences, code) ? sentences[code] : undefined;
  if (known) return known(computer);
  const said = errorText(error);
  return said && said !== code ? said : `${computer} didn’t take the answer. Try again.`;
}
