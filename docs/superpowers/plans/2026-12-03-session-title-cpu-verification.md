# Session titles and CPU verification

Implementation: `07afe7ecb`.

## Session title restoration

Commit `2c002ab7c` supplied a local concise-title fallback for Codex metadata. Commit `d387584b9`
removed that fallback to stop prompt-derived names from shadowing meaningful terminal titles.
Filtering ellipsized prompt defaults alone did not restore this capability.

The restored flow keeps these sources separate: a genuine CLI session name takes priority, then a
meaningful OSC terminal title, then the existing local concise-title fallback. Codex's first user
message is now carried into session metadata separately from the latest prompt. The local fallback
is cached when metadata changes, and the same selection logic serves pane headers, vertical tabs and
Cockpit. Prompt-derived OSC titles are filtered too. A transient metadata read failure preserves the
last known session name. This restores the existing local labeling behavior without introducing an
additional model request or restoring the removed cloud Agent runtime.

Two regression tests failed against the previous implementation. The final relevant nextest run
passed all 69 selected tests; strict GUI/all-targets/tests Clippy passed. Scoped formatting and
`git diff --check` passed. Logs are `/private/tmp/cadence-title-restore-final-tests.log` and
`/private/tmp/cadence-title-restore-final-clippy.log`.

The production Release package `0.1.0+git.07afe7ecb3f5` passed native version and strict codesign
verification. The signed binary is 116,015,776 bytes, with SHA256 recorded in
`/private/tmp/cadence-title-restoration-validation.json`. Diagnostic path strings are absent from the
production binary. The package is prepared; installation and GUI read-back remain pending desktop
unlock and safe closure of the existing CLI client.

## CPU evidence and limits

The first 0.75% versus 23.56% experiment also changed session status from Success to InProgress.
It demonstrates a cost associated with running-state UI, but does not isolate the photon effect.

The exact production Codex query/parser code was replayed with process CPU time measurement, using
40 read-only queries per case. The fixed active fixture used 2.009ms CPU per query; an existing real
session used 1.902ms. At the current one-second polling interval this is approximately 0.2% of one
CPU core, excluding GUI rendering, callbacks and PTY output processing. These measurements are local
observations rather than a bound for every database or transcript.

The first independent-window runs returned approximately 0.5% with static output and 4.5% with a
10Hz text replay. They did not confirm that the photon paint path was executing and are not accepted
as photon attribution. Subsequent logs reported occluded windows; the desktop then became locked.
Both `IOConsoleLocked` and `CGSSessionScreenIsLocked` were observed as true.

The instrumented test bundle uses a separate app identity, data profile and synthetic Codex database.
It records incoming session status, rich-status support, overlay layout and the photon mode actually
painted. The required comparison keeps the same InProgress session, database, window and output
rate, changing only the overlay between full photon, static border at the same requested frame rate,
and no animated border. Visible GUI acceptance and this controlled comparison remain pending desktop
unlock. Test code is confined to the managed checkout and is excluded from production commits.

Evidence and fixtures are under `/private/tmp/cadence-cpu-audit-20261203/`. The user application's
existing process and CLI session were preserved throughout this follow-up.
