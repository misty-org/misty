# Misty for iPhone

The phone app, in React Native with Expo. It needs Xcode 26, CocoaPods, and `misty-ui` beside the
`misty` folder.

```sh
npm install
npm run ios
```

`npm run ios` generates `ios/`, builds the app and opens it in the simulator. `ios/` is never
committed: change `app.json` instead. After that, `npm start` is enough unless a native package changes.

**It runs on sample data.** Nothing connects to a server yet. `src/model/sample.ts` holds the invented
content and `src/model/store.ts` is where the real client goes.

- `src/shell`: the top bar, tabs and search
- `src/work`: conversations, approvals and starting new work
- `src/settings`: the account, and settings such as devices
- Components come from `misty-ui/native`. Add a missing one there, not here.

Code for one platform goes in its own file beside the shared one: `Name.ios.tsx`, `Name.android.tsx`.
Only iOS is built today.
