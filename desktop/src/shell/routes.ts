export const routes = {
  root: "/",
  build: "/build",
  work: "/work",
  tasks: "/tasks",
  hub: "/hub",
  automations: "/automations",
  skills: "/skills",
  mobile: "/mobile",
  browser: "/browser",
  files: "/files",
  bots: "/bots",
  calendar: "/calendar",
  chats: "/chats",
  library: "/library",
  agents: "/agents",
  invite: "/invite",
  newTab: "/new",
  spaces: "/spaces",
  register: "/register",
  serverSetup: "/server-setup",
  settings: "/settings",
  setup: "/setup",
  signIn: "/signin",
  update: "/update",
  welcome: "/welcome",
} as const;

export function isSignedOutPath(pathname: string): boolean {
  return (
    pathname === routes.welcome ||
    pathname === routes.signIn ||
    pathname === routes.register ||
    pathname === routes.serverSetup ||
    pathname === routes.update
  );
}

export function isAuthPath(pathname: string): boolean {
  return isSignedOutPath(pathname) || pathname === routes.setup;
}
