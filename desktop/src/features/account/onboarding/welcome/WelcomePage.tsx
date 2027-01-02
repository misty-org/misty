import { routes } from "@app/shell";
import {
  openWhatsNewTourDialog,
  WhatsNewTourDialog,
} from "@features/account/updater/WhatsNewTourDialog";
import { mistyPublicPage } from "@shared/platform/mistyPublicUrl";
import { Button, HeroPage, InlineLink, MistyMark } from "@misty-ui/desktop";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useLocation, useNavigate } from "react-router-dom";

const legalLinks = [
  { label: "Terms", href: mistyPublicPage("/terms") },
  { label: "Privacy policy", href: mistyPublicPage("/privacy") },
].flatMap(({ label, href }) => (href ? [{ label, href }] : []));

const crew = ["engine:claude", "engine:codex", "engine:gemini", "bot:triage"];

export function WelcomePage() {
  const navigate = useNavigate();
  const location = useLocation();
  const routeState = location.state as { from?: string; addingAccount?: boolean } | null;
  const addingAccount = Boolean(routeState?.addingAccount);
  const signIn = () => navigate(routes.signIn, { state: location.state });
  const createAccount = () => navigate(routes.register, { state: location.state });

  return (
    <>
      <HeroPage
        onBack={
          addingAccount
            ? () => navigate(routeState?.from ?? routes.build, { replace: true })
            : undefined
        }
        mark={<MistyMark size={72} />}
        title="Welcome to Misty"
        tagline="Build together with AI."
        crew={crew}
        actions={
          addingAccount ? (
            <>
              <Button variant="primary" size="lg" onClick={signIn}>
                Sign in
              </Button>
              <Button size="lg" onClick={createAccount}>
                Create account
              </Button>
            </>
          ) : (
            <>
              <Button variant="primary" size="lg" onClick={createAccount}>
                Get started
              </Button>
              <Button size="lg" onClick={signIn}>
                Sign in
              </Button>
              <Button variant="quiet" size="lg" onClick={() => navigate(routes.serverSetup)}>
                Use my own server
              </Button>
              <Button variant="quiet" size="lg" onClick={openWhatsNewTourDialog}>
                What’s new tour
              </Button>
            </>
          )
        }
        legal={
          legalLinks.length ? (
            <>
              By continuing you agree to our{" "}
              {legalLinks.map(({ label, href }, index) => (
                <span key={label}>
                  {index > 0 ? " and " : null}
                  <InlineLink onClick={() => void openUrl(href)}>{label}</InlineLink>
                </span>
              ))}
            </>
          ) : null
        }
      />
      <WhatsNewTourDialog />
    </>
  );
}
