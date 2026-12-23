#pragma once

/// Answers one JSON request with JSON text, which must be given back to `misty_office_free`.
char *misty_office_call(const char *ask);
void misty_office_free(char *answer);
