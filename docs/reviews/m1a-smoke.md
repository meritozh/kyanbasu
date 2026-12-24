# M1a live smoke

Date: 2026-12-20

## Status

**Blocked by the host display lock.** The application was launched with `apple-ship dev` and built successfully, but CUA Driver reported the macOS display as locked for every window observation. It refused accessibility, pointer, and keyboard delivery to the Kyanbasu window. The CUA permissions themselves are available: Accessibility and Screen Recording both reported `true`.

This is recorded as blocked under R14. No simulated GUI pass is claimed.
Live M1a GUI verification was deferred to the combined post-M1d pass tracked in [m1-deferred-live-verify.md](m1-deferred-live-verify.md).

### Post-M1 live resolution (2026-12-24)

Once the host macOS display was unlocked after M1d (`768ae88`), the deferred M1a checks ran against the live `apple-ship dev` AppKit/Metal window via `cua-driver`, external MCP stdio clients, and `Kyanbasu --cli`, alongside M1b–M1d:
- Detailed M1a/M1b live evidence and defect retests: [m1-live-verify-ab.md](m1-live-verify-ab.md).
- Detailed M1c/M1d live evidence and `Save As` fix: [m1-live-verify-cd.md](m1-live-verify-cd.md).
- Master checklist and final M1 sign-off at `789b345` (`../acp-universe` at `06f8428`, lockfiles frozen at `7afe402`; 168 workspace tests, 4 native tests, `nsh check` clean, 31 TSX tests): [m1-deferred-live-verify.md](m1-deferred-live-verify.md).
- Two M1a live defects were uncovered and fixed in `3af2cce`: preserving exact single-node `Overlay.selection` geometry for rotated fractional `Alt` centre-anchored resize (`crates/kyanbasu-core/src/snapshot.rs`) and recovering physical `Option` shortcut letters (`Key{A,H,D,W,V,S}`) strictly on `<Canvas>` (`ext/kyanbasu-native/src/canvas.rs`). Compound rows with `cua-driver` gesture limits (mid-drag `Shift` toggle, mid-drag `Escape` marquee cancel, hardware trackpad pinch) remain honestly unchecked (`[ ]`) in the master ledger per R14.

## Steps and observations

1. Launched from the repository root with `apple-ship dev`. The host built, signed, and started as `Kyanbasu`.
2. Located the real Kyanbasu window, PID 58490, window ID 958.
3. Requested a fresh CUA window state and screenshot. The driver returned `screen_locked`, an empty accessibility tree, and refused accessibility, window-pointer, and PID-keyboard routes.
4. Retried after keeping the display awake with `caffeinate`; the window remained locked and delivery remained refused.
5. Copied the committed M0 fixture to `smoke/m0-copy.kyan`. The copy still has version 1 before the required open/save migration. Opening, saving, and confirming version 2 were not attempted because the app window was inaccessible.

## Screenshots

- `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a2/smoke/01-initial.png`
- `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a2/smoke/02-after-wake.png`

Both captures document the available screenshot surface while input was blocked. They do not show a completed smoke flow.

## Not verified

Real pointer drawing, inspector rotation, rotate-zone Shift snapping, rotated resize, marquee selection, grouping and ungrouping, align/distribute, group promotion and double-click entry, rotated rounded-frame clipping, per-step undo/redo, opening/saving the M0 copy, and the external MCP/CLI exclusive-control sequence were not verified.

The user read-only and `stopped_by_user` checks were also not run because they require an accessible live window and real input.

## Non-GUI gates

All required repository gates passed with the default `nsh` installation after the 0.10.1 upgrade.

- `cargo test --workspace` passed.
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml` passed.
- `nsh check` passed.
- `nsh test` passed, 9 tests.
- The fixture copy was created at `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a2/smoke/m0-copy.kyan`.

No code defect was discovered in this blocked run, so no fix or commit was made. The working tree remains clean and the committed M0 fixture is untouched.
