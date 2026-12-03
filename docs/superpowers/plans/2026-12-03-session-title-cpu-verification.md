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
production binary. The package is installed at `/Applications/Cadence.app`; its version and SHA256
were verified after launch, and the About page displayed the same build. All 37 command rows from
the pre-install backup remain byte-for-byte equal as SQLite row values. Integrity and foreign-key
checks passed, with one window, one tab, one terminal pane and 141 migrations. Both test applications
and their workers were stopped before installation; the existing CLI client had already exited.

The independent GUI fixture verified the following title changes without restarting the session:

| Available title source                       | Displayed title                | Result |
| -------------------------------------------- | ------------------------------ | ------ |
| No CLI name; generic terminal title           | 核验 TSP 发布后的服务健康       | Passed |
| Meaningful terminal title; no CLI name         | TSP 签发链路验证                | Passed |
| Independent CLI name and a terminal title      | TSP 发布与签发核验              | Passed |

Screenshots and AX window titles agreed. Receipts are `gui-title-acceptance.json` and
`installed-acceptance.json` in the fixture directory below. The original app bundle and a consistent
database backup are retained there for rollback.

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
and no animated border. After desktop unlock, GUI acceptance and the controlled comparison passed.
Test changes were reverted in the managed checkout before production packaging, and diagnostic path
strings were verified absent from the installed binary.

## Controlled CPU comparison

The same session remained InProgress with rich status enabled throughout all phases. Its database
SHA256 was unchanged. Each phase collected three three-second process CPU samples after warm-up,
and the overlay acknowledged the requested paint mode. The window geometry and text contents were
held fixed for the static phases; the output phases replayed the same terminal content at 10Hz.

| Terminal output       | Border and repaint mode                 | Mean app CPU |
| --------------------- | --------------------------------------- | ------------ |
| Static                | No animated border                      | 1.99%        |
| Static                | Full photon, 24ms repaint requests       | 19.23%       |
| Static                | Static border, same 24ms repaint requests | 18.76%       |
| Static                | No animated border, repeated            | 1.55%        |
| 10Hz synthetic replay | Full photon, 24ms repaint requests       | 31.08%       |
| 10Hz synthetic replay | No animated border                      | 11.12%       |

The near-equal full-photon and static-border results at the same requested frame rate identify
window-wide repaint scheduling as the principal additional cost in this fixture. Photon geometry
alone showed a small difference relative to sample variation. Output processing and redraws also
consume CPU: disabling the photon while replaying output still averaged 11.12%. The original
screenshot's entire CPU percentage cannot be assigned to one component from these fixture numbers.
They are bounded observations on this machine, not a guarantee for every window or CLI workload.

The CPU issue is diagnosed; production animation scheduling is unchanged. The next performance
change should reduce unnecessary window-wide repaint work while preserving session status and
title behavior. Raw samples, per-phase model status, paint acknowledgments and the database hash are
in `verified-results.json`.

Evidence and fixtures are under `/private/tmp/cadence-cpu-audit-20261203/`. The user application's
existing CLI session was preserved during testing. After it exited, the idle app was quit with
window preservation for the verified installation, then relaunched successfully.

## Follow-up: decorated CLI defaults and repaint cadence

The original synthetic title fixture did not reproduce Codex's decorated default title. A title in
the form `first prompt | repository` bypassed the first-prompt filter and shadowed the local fallback.
The selection now removes a suffix only when it matches the working directory or its basename,
then applies the existing default-title filter. Independent CLI names retain priority; unrelated
title separators, including `Build | Codex`, remain intact. No model request was added.

A read-only query of the reported real thread confirmed that its `name`, `title`, first user message
and index name all contain the same initial prompt. There is no independent summary name in these
fields. The fallback still uses the existing local prompt condensation, not semantic summarization
of assistant output. The real database was not renamed or modified.

Two new regressions failed before the fix. The final 181 relevant nextest tests and strict GUI,
all-targets/tests Clippy passed. Scoped Rust formatting ran once after code and lint changes.
The isolated GUI also verified the actual decorated-default shape, followed by a meaningful OSC
name and an independent database name, without restarting the session. AX titles and screenshots
agreed in all three phases. The user application's existing Codex client was preserved.

The production animation timer is now capped at 66 ms (about 15 fps), rather than 24 ms (about
42 fps). The photon revolution and amber pulse still use elapsed time and retain their original
periods. This reduces whole-window repaint requests; it does not introduce a separate ticker or
change session polling, output processing or status selection.

The controlled comparison used one Release probe, a fixed window, InProgress/rich-status metadata,
and three three-second CPU samples per phase after warm-up. Both modes painted the same photon.
The database hash remained fixed within each old/new pair. Process CPU counters were converted
using the machine's Mach timebase (125/3), cross-checked against `ps` cumulative CPU time.

| Terminal output       | Timer interval | Mean app CPU |
| --------------------- | -------------- | ------------ |
| Static                | 24 ms          | 21.89%       |
| Static                | 66 ms          | 8.78%        |
| 10 Hz synthetic replay | 24 ms          | 29.79%       |
| 10 Hz synthetic replay | 66 ms          | 15.25%       |

The reductions are approximately 60% and 49% in this fixture. Remaining output and repaint cost
is expected; these observations do not predict every real CLI workload. The lower timer cadence
also reduces animation smoothness while static text is displayed.

The initial raw-Mach-unit samples were rejected. One replay control write briefly exposed an empty
file and terminated the test CLI; those samples were rejected too. The accepted streaming rerun
uses atomic control-file replacement and verifies that the same replay process remains alive.
Receipts are `verified-static-{old,new}.json`, `atomic-stream-{old,new}.json` and `gui-*.json` under
`/private/tmp/cadence-title-cpu-round3/`. Diagnostic modifications are confined to the probe checkout
and must be removed before formal packaging.
