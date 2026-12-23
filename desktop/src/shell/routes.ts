export const routes = {
  root: "/",
  work: "/work",
  editor: "/editor",
  tasks: "/tasks",
  hub: "/hub",
  automations: "/automations",
  skills: "/skills",
  mobile: "/mobile",
  chats: "/chats",
  library: "/library",
  files: "/files",
  agents: "/agents",
  invite: "/invite",
  newTab: "/new",
  spaces: "/spaces",
  register: "/register",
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
    pathname === routes.update
  );
}

export function isAuthPath(pathname: string): boolean {
  return isSignedOutPath(pathname) || pathname === routes.setup;
}
