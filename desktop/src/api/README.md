# api

The neutral transport. Nothing here belongs to one feature; each feature keeps its own server
calls in its `api/` folder (or an `api.ts`) and builds them on this layer.

| Folder            | Holds                                                                                                                                                                 |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `client/`         | `apiRequest`, `httpRequest`, the session, errors, rate limits and retry rules                                                                                         |
| `deployment/`     | The server address the person chose, and the probe that checks it                                                                                                     |
| `cache/`          | Saved copies of answers (`cachedRequest`), kept in plain text on the computer                                                                                         |
| `realtime/`       | The in-process bus for the messages a Space's realtime socket carries beyond its own events, used by spaces, permissions, the account's devices and shared workspaces |
| `account_events*` | The account event stream                                                                                                                                              |

Rules:

- `api/` imports no feature and no app code (`.config/eslint.config.js` enforces it).
- Use `apiRequest` for the account server and `spaceRequest` (in `features/spaces/api`) for a Space.
- A client for one feature's endpoints lives in that feature, such as `account/api`, `agents/api`,
  `devices/api`, `files/api`, `spaces/api`.
