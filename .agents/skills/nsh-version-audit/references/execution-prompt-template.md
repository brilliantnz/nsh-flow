Copy-paste this to the agent that will execute the update. Fill every
`{{placeholder}}` before appending it to `docs/UPDATE-NOTICE.md` and before
presenting it to the user.

```text
You are executing the NSH {{from}} → {{to}} update for this repo on branch
{{branch}} (create it from the audited state if it does not exist; carry all
uncommitted changes forward, never discard user work).

1. Read docs/UPDATE-NOTICE.md fully (report path: {{report_path}}) plus the
   repo AGENTS.md. Load skills: `nsh` (+ `nsh-design-guides` for any visible
   change, `rust-best-practices` for Rust edits). The report's P0 list is:
   {{p0_list}} — re-verify each P0 still reproduces before fixing.

2. Analyze the report against the current code. Re-check each P0's file:line
   and error text; confirm the trees in scope: {{trees}}.

3. Produce a plan, then ASK the user via the question tool with 2-4 options
   (recommended first, marked "(Recommended)", each with one-line
   consequence). Suggested options:
   - Minimal (Recommended): P0s + version bump only; nothing else changes.
     Consequence: smallest diff, lands fastest, leaves adoptions for later.
   - Phased: P0s first, then workaround retirements, then adoptions.
     Consequence: reviewable chunks, takes longer, lower regression risk.
   - Full: all of it, including new-API adoption in §6.
     Consequence: biggest improvement, biggest diff and review load.
   Wait for the user's choice before executing.

4. Execute the chosen plan on {{branch}}: fixes, version bump (Cargo.toml /
   Cargo.lock / nsh.json / nsh.lock as §4 directs), workaround retirements
   and adoptions in scope. One concern per commit-sized chunk. For Rust
   changes run the fix→review loop (`rust-reviewer`, i.e. `rust-reviewer`
   subagent) until clean.

5. Verification gates before declaring done (all must pass):
   - `cargo fmt --all --check`
   - `cargo check --all-targets`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test`
   - `pnpm fmt:check` (repo root)
   - Per TSX app touched: `nsh check` and `nsh test` in the app dir
   Export absolute `CARGO_TARGET_DIR={{repo}}/target` first in every shell;
   never delete `target/`. `nsh test --target macos` only for native proof.

6. Update or align the relevant docs in `docs/` (for example divergence,
   backlog, or porting/checklist records, if the repo keeps them) so no doc
   describes shipped work as missing or missing work as shipped. Mark the
   UPDATE-NOTICE checklist items done (or note status in its header).

7. Follow the repo's own commit/PR rules (see AGENTS.md if present) and do
   not commit, push, or open a PR unless the user explicitly asks. Never
   commit the generated report (`docs/UPDATE-NOTICE.md` / `docs/AUDIT.md`)
   or other local-only docs and artifacts.

8. Report back: what changed per tree, gate results exact (commands +
   pass/fail counts + durations), and remaining follow-ups.

Gates for this update: {{gates}}. Report path: {{report_path}}.
Range: {{range}}. Trees: {{trees}}.
```
