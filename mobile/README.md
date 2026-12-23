# Misty for iPhone and Android

The phone app, in React Native with Expo. It needs Rust and `misty-ui` beside the `misty` folder.

- For iOS: Xcode 26, CocoaPods, and Rust's `aarch64-apple-ios` and `aarch64-apple-ios-sim` targets.
- For Android: JDK 17, Rust's `aarch64-linux-android` target, and Google's SDK in `ANDROID_HOME` with
  platform 37.0, build tools 37.0.0 and NDK 27.1.12297006. The build script runs on a Mac.

```sh
npm install
npm run engines
node modules/session/engine/build.mjs
npm run boards
npm run code
npm run terminal
npm run ios
```

On Android the engines are built with `npm run engines -- --android`, and `npm run android` runs the app.

`npm run engines` builds the Docs, Sheets and Slides engines. Run it once, and again after changing
anything in `packages/office` or the engines under it.

`node modules/session/engine/build.mjs` builds the sign-in engine, from `packages/session`. Run it once,
and again after changing anything there.

`npm run boards` builds the Canvas and Whiteboard page into `assets/boards`, from `packages/boards`.
`npm run code` does the same for the code editor, into `assets/code`, from `packages/code`,
and `npm run terminal` for the terminal's screen, into `assets/terminal`, from `packages/terminal`.
It uses the desktop app's own editors, so run `npm install` in the `misty` folder first, and run it
again after changing any of them. No build is committed.

`npm run ios` generates `ios/`, builds the app and opens it in the simulator, and `npm run android` does
the same with `android/` and an emulator. Neither folder is ever committed: change `app.json` instead, or
`plugins/android.js` for what it has no setting for. The Android app is for 64-bit ARM alone. After that,
`npm start` is enough unless a native package changes.

**The account is real, and the rest runs on sample data.** Signing in, setting up and the settings use a
Misty server. Work, Chats, Tasks and Library don't yet: in `src/model`, `sample.ts`, `chat_sample.ts`,
`task_sample.ts` and `library_sample.ts` hold the invented content, and `sample_computer.ts` answers like a
computer does. `sample_transport.ts` joins it with the computers in `src/places/sample.ts`, and the real
transport replaces both. The Library's files are in `assets/samples`. The real client goes in `store.ts`,
`chat_store.ts`, `task_store.ts` and `library_store.ts` beside them.

A development build signs in to the development Misty Cloud. To use a server on this computer, choose
"Use another server" on the welcome page and enter its address, such as `localhost:8081`.

To see the account pages without a server, hold Misty's mark on the welcome page or in About Misty and
choose the sample account. The same sheet then puts it in each state a page can be in, such as a slow
server or a suspended account, and goes back to a real one. `account_sample.ts` lists the emails and
codes it refuses. An app built before the sign-in engine was added always shows the sample account.

- `src/shell`: the top bar, tabs and search
- `src/work`: conversations, approvals and starting new work. A conversation is kept in the server's
  own format, and `packages/work` reads it for both apps: `src/model/turn_reading.ts` only joins them.
  `src/work/composer` is the message box. What an agent offers comes from the computer that runs it,
  and `src/model/agent_store.ts` keeps it, so it can still be picked while that computer sleeps
- `src/chats`: Spaces, channels, direct messages and threads
- `src/tasks`: task lists, the task page and adding a task
- `src/files`: the folder of a workspace: its list, the code editor and what to do when a file changed
  on the computer. It uses the workspace's rights
- `src/places`: Files, the person's own files on their computers and on this phone, opened from Work.
  `source.ts` is what every place can do, `phone` is this phone, and `computer_source.ts` is a computer.
  `sample.ts` answers for invented computers until the sign-in engine lands. `npm test` runs its tests.
  Signing out calls `forgetComputers` in `sign_out.ts`, which says what to do about unsaved changes
- `src/library`: a Space's files, and what shows each kind. `src/library/edit` holds the editing tools
- `modules/office`: the bridge to the engines, which also draws PDF pages. It decides nothing: what a
  request means is in `packages/office`, which the desktop app edits files with too
- `modules/session`: the bridge to the sign-in engine in `packages/session`. The engine makes the key in the
  Secure Enclave, keeps the tokens in the keychain and sends every request to the server, so no token
  reaches JavaScript. The bridge also asks iOS about notifications
- `src/onboarding`: the welcome, signing in, and setting up a new account
- `src/account`: what the two share, such as the password rules
- `packages/boards`: Canvas and Whiteboard, shown in a web view. They, `packages/code` and
  `packages/terminal` are the only pages that use one, and none of them can leave the app
- `src/terminal`: a shell on one of the owner's computers. The phone has no shell of its own: it draws what
  the computer sends and sends what is typed, over Misty's signed connection
- `src/calls`: voice channels and the call. `live_engine.tsx` carries a real one with LiveKit, and
  `packages/work/src/calls` decides everything about it, as on the desktop. On sample data the calls are
  invented. To try a real one, start Metro with `EXPO_PUBLIC_CALL_SERVER` set to a LiveKit server and
  `EXPO_PUBLIC_CALL_TOKEN` to a token for the room `space:harbor:voice:lounge` as `me`, then join Lounge.
  The simulator has no camera, and a Mac may not lend it a microphone, so check those on a phone
- `src/settings`: the profile, security, computers and the app's own settings
- Components come from `misty-ui/native`. Add a missing one there, not here.

Code for one platform goes in its own file beside the shared one: `Name.android.tsx` beside `Name.tsx`.
Use one only where the phones truly differ. Today those are the views that zoom and scroll both ways.
