import { notify } from "@misty-ui/desktop";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import { incomingPrompt } from "@/shared/lib/promptLinks";
import { usePromptReview } from "@/shared/lib/promptReview";

let nextReview = 0;

export function openPromptLink(url: URL) {
  const parsed = incomingPrompt(url.search);
  if (!parsed.ok || url.hash) {
    notify({ tone: "error", message: parsed.ok ? "This prompt link is invalid." : parsed.error });
    return;
  }
  const account = readAPIAccountId();
  const generation = readAPISessionGeneration();
  const spaceId = spaceWindow().spaceId;
  if (!account || !spaceId || isAPISessionTransitioning()) {
    notify({ message: "Sign in and open a Space before opening the prompt link again." });
    return;
  }
  const profile = currentProfile().id;
  const { pending } = usePromptReview.getState();
  if (
    pending &&
    pending.profile === profile &&
    pending.generation === generation &&
    pending.spaceId === spaceId &&
    pending.account === account
  ) {
    notify({ message: "Finish reviewing the open prompt before opening another link." });
    return;
  }
  usePromptReview.setState({
    pending: { id: ++nextReview, link: parsed.value, account, generation, profile, spaceId },
  });
}
