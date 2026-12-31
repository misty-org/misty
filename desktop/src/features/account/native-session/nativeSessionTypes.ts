export type CurrentUser = {
  id: string;
  username: string;
  email: string;
};

export type NativeSession = {
  currentUser: CurrentUser | null;
};
