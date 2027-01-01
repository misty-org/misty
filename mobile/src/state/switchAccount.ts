import * as engine from "../../modules/session";
import { clearAllNotices } from "../../modules/notices";
import { phoneWord } from "@/app/shell/thisPhone";
import { forgetAccountFolder } from "./accountFolder";
import { save, saved } from "./accountSaved";
import { client, useAccount } from "./accountStore";
import { usePhoneCall } from "./callStore";
import { dropPictures } from "./phoneStorage";
import { startAgainAs } from "./startAgain";

/**
 * Opens another account on this phone, or nobody's, to add one. The one that was open stays signed in, with everything
 * it keeps here, and gets no notifications until it is open again. It throws when a change couldn't be kept.
 */
export async function openAccount(id?: string) {
  const { others, server, account } = useAccount.getState();
  const next = others.find((other) => other.account.id === id);
  if (id && !next) throw new Error(`That account isn't on this ${phoneWord} any more. Add it again.`);
  if (account) {
    usePhoneCall.getState().controls?.leave();
    await dropPictures();
    engine.stopNotifying();
    clearAllNotices();
    // Without a connection its server hears it the next time Misty opens.
    if (!(await client.dropNotifications(server, account.id))) save({ stillTold: [...(saved.stillTold ?? []), { server, id: account.id }] });
  }
  await startAgainAs(next);
}

/** Signs out of an account that isn't open, and takes what it kept off this phone. */
export async function signOutOther(id: string) {
  const other = useAccount.getState().others.find((item) => item.account.id === id);
  if (!other) return;
  await client.signOutOther(other.server, id);
  forgetAccountFolder(id);
  useAccount.setState(({ others }) => ({ others: others.filter((item) => item.account.id !== id) }));
}
