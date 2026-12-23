#ifndef MISTY_SESSION_H
#define MISTY_SESSION_H

// See packages/session/src/phone.rs. All text is JSON or a plain name, and ends with a zero.

void misty_session_set_up(const char *about);

// Returns at once. Calls `done` exactly once, on another thread. The answer is gone once it returns.
void misty_session_start(const char *ask, void *context, void (*done)(void *context, const char *answer));

void misty_session_stop(const char *id);

#endif
