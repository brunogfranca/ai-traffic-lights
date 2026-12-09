# CI failures and debugging

## The rule

Don't re-run a red job and hope. Every "flaky" test on this project so far was a real race:
- the WSL relay said "hello" before its hook socket was listening;
- parallel tests rewrote one shared temp script;
- the fake Herdr server's shutdown let a reconnect queue on a dying server;
- the app ended a Herdr session as "Failed" instead of "Lost" when Herdr vanished right after its snapshot, so it never reported Herdr gone. That one was an app bug.

## Reading a failure

```
gh run list --branch <branch> --limit 3
gh run view <run-id>                                    # which job failed
gh run view <run-id> --job <job-id> --log-failed \
  | sed 's/\x1b\[[0-9;]*m//g' | grep -E "error|panicked|FAILED" -A4
```

- **The macOS job failing alone** usually means a macOS-only compile or clippy error in `#[cfg(target_os = "macos")]` code. You can't compile that locally on Windows or Linux, so read the error carefully. Clippy stops at the first error per crate, so expect a second round.
- **The Linux job failing on a timing test:** reproduce it before changing anything.

## Reproducing a race

CI machines are slower than a dev machine, so squeeze the test onto one CPU with background load:

```
BIN=$(cargo test -p aitl-sources --test <file> --no-run 2>&1 | grep -o '(/[^)]*<file>[^)]*)' | tr -d '()')
taskset -c 0 sh -c 'while :; do :; done' & HOG=$!
for i in $(seq 1 40); do taskset -c 0 "$BIN" <test-name> --test-threads=1 || echo FAIL; done
kill $HOG
```

Then:
1. **Prove the cause.** Run the same stress against the old code (`git show HEAD~1:<file> > <file>`) and against the fixed code. Put the counts in the commit message, for example "2/15 on one CPU before, 0/30 after".
2. **Find the real bug.** If the stress doesn't reproduce it, read the code path for steps that happen in the wrong order. The real bug was "snapshot sent, *then* the subscription opened". Write a unit test with a fake that fails at exactly that step; `crates/aitl-sources/tests/herdr_session.rs` has a `Fake` transport with `fail_from` for this.
3. **Fix the cause:** product code if it's a real bug, test helpers if it's a test-only race. Never fix it by raising the timeout.

## Test helpers to know

- **`crates/aitl-sources/tests/common/mod.rs`:** `FakeHerdr`, `FakeCore`, and `sock(name)` for per-test socket paths. On kill, the fakes delete the socket file first, then shut connections under the same lock the accept loop uses.
- **`crates/aitl-sources/tests/wsl_relay.rs`:** gives each relay its own script file (tests run in parallel).
- **Pure-function tests over glue tests.** If something is hard to test, pull the decision into a small function and test that.
