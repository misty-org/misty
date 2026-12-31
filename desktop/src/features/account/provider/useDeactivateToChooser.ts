import { flushWorkspaceRecovery } from "@/features/app-windows";
import { useNativeSessionStore } from "@/features/account/native-session";
import { routes } from "@/shell";
import { deviceDataErasers } from "@/features/account/accountSeams";
import {
  localAccountScope,
  removeAccountWorkspace,
  restoreAccountWorkspace,
  saveAccountWorkspace,
} from "@/features/app-windows";
import { reportSystemError } from "@/shared/platform/systemErrors";
import { useCallback } from "react";
import { useNavigate } from "react-router-dom";
import { resetAccountScopedState } from "@/features/account/sessions/authSession";
import { accountLogout } from "@/features/account/sessions/useAccountStore";
import {
  deactivateActiveAccount,
  listSavedAccountSessions,
  removeSavedAccountSession,
} from "@/features/account/sessions/useAuthTokenStore";
import type { AccountStateSetters } from "./providerTypes";

async function eraseDeviceBrowsingData() {
  await deviceDataErasers.runAsync();
  await removeAccountWorkspace(localAccountScope);
}

export function useDeactivateToChooser(
  activeUserId: string | undefined,
  { setUserState, setAccounts }: AccountStateSetters,
) {
  const signOut = useNativeSessionStore((state) => state.signOut);
  const navigate = useNavigate();
  return useCallback(
    async ({
      endSession = false,
      removeData = false,
    }: {
      endSession?: boolean;
      removeData?: boolean;
    } = {}) => {
      const accountId = activeUserId ?? "";
      const failures: unknown[] = [];
      const attempt = async (step: () => unknown) => {
        try {
          await step();
        } catch (error) {
          failures.push(error);
        }
      };
      await attempt(flushWorkspaceRecovery);
      if (accountId && !endSession) await attempt(() => saveAccountWorkspace(accountId));
      if (removeData) await attempt(eraseDeviceBrowsingData);
      if (endSession && accountId) await attempt(() => accountLogout(accountId));
      await attempt(deactivateActiveAccount);
      if (endSession && accountId) {
        await attempt(async () => {
          if (!(await removeSavedAccountSession(accountId)))
            throw new Error("Could not remove the saved account.");
          await removeAccountWorkspace(accountId);
        });
      }
      await attempt(signOut);
      resetAccountScopedState(accountId);
      await attempt(() => restoreAccountWorkspace(localAccountScope));
      setUserState(null);
      setAccounts(listSavedAccountSessions());
      navigate(routes.signIn, { replace: true });
      for (const error of failures) {
        reportSystemError({
          scope: "account:sign-out",
          title: "Part of signing out did not finish",
          error,
        });
      }
    },
    [activeUserId, navigate, signOut, setUserState, setAccounts],
  );
}
