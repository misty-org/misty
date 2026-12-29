import { routes } from "@/shell";
import { InlineLink, StepPage } from "@misty/ui";
import { useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "@/features/account/AuthContext";
import RegisterForm from "@/features/account/components/RegisterForm";
import ServerLine from "@/features/account/components/ServerLine";
import { useFinishSignIn } from "@/features/account/sign-in-sheet/use_finish_sign_in";

export default function RegisterPage() {
  const location = useLocation();
  const navigate = useNavigate();
  const { user } = useAuth();
  const routeState = location.state as { from?: string; addingAccount?: boolean } | null;
  const rawFrom = routeState?.from;
  const from =
    rawFrom && !rawFrom.startsWith("/signin") && !rawFrom.startsWith("/register")
      ? rawFrom
      : routes.agents;
  const addingAccount = Boolean(routeState?.addingAccount || user);
  const finishSignIn = useFinishSignIn(from, !user);

  const [confirming, setConfirming] = useState(false);

  return (
    <StepPage
      onBack={() => navigate(routes.welcome, { state: location.state })}
      title={
        confirming ? "Check your email" : user ? "Create another account" : "Create your account"
      }
      foot={
        <>
          Already have an account?{" "}
          <InlineLink onClick={() => navigate("/signin", { state: { from, addingAccount } })}>
            Sign in
          </InlineLink>
          <ServerLine />
        </>
      }
    >
      <RegisterForm onSuccess={finishSignIn} onConfirming={() => setConfirming(true)} />
    </StepPage>
  );
}
