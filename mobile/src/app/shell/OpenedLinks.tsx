import { readMistyLink } from "@misty/core/links/mistyLink";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { useChats } from "@/state/chatStore";
import { defaultChatId } from "@/state/chatTypes";
import { useLibrary } from "@/state/libraryStore";
import { useOpenedLink } from "@/state/openedLink";
import { NewSpaceSheet } from "@/features/spaces/NewSpaceSheet";
import { goHome } from "./goHome";
import type { PagesNavigation } from "./pages";

/** While someone sets up, only the page a computer's code is typed on is there. Any other link waits for the app. */
export function OpenedCodeLink() {
  const navigation = useNavigation<PagesNavigation>();
  const url = useOpenedLink((state) => state.url);
  useEffect(() => {
    if (!url || readMistyLink(url)?.kind !== "approve") return;
    useOpenedLink.setState({ url: undefined });
    navigation.navigate("ApproveSignIn");
  }, [navigation, url]);
  return null;
}

/** Shows the page a link from outside leads to. An invitation is only filled in: joining stays a press. */
export function OpenedLinks() {
  const navigation = useNavigation<PagesNavigation>();
  const url = useOpenedLink((state) => state.url);
  const [invite, setInvite] = useState("");
  const [inviting, setInviting] = useState(false);
  useEffect(() => {
    if (!url) return;
    useOpenedLink.setState({ url: undefined });
    const link = readMistyLink(url);
    if (!link) return;
    if (link.kind === "approve") return navigation.navigate("ApproveSignIn");
    if (link.kind === "invite") {
      goHome(navigation);
      setInvite(link.link);
      setInviting(true);
      return;
    }
    // It leads into its own Space, so that one opens first.
    useChats.getState().openSpace(link.spaceId);
    if (link.kind === "task") return navigation.navigate("Task", { id: link.id, spaceId: link.spaceId });
    if (link.kind === "file") {
      const open = () => navigation.navigate("File", { id: link.id });
      // The page takes a file it can't find for a deleted one, so its Space is read first.
      if (useLibrary.getState().files.some((file) => file.id === link.id)) open();
      else void useLibrary.getState().load(link.spaceId).then(open, open);
      return;
    }
    if (link.kind === "space") return goHome(navigation, "social");
    if (link.threadId) return navigation.navigate("Thread", { id: link.threadId, spaceId: link.spaceId, messageId: link.messageId });
    navigation.navigate("Chat", { id: link.conversationId || defaultChatId(link.spaceId), messageId: link.messageId });
  }, [navigation, url]);
  return <NewSpaceSheet open={inviting} invite={invite} onClose={() => setInviting(false)} />;
}
