# Clean-room and legal scope

## Constraints accepted for this implementation

1. Clean-room implementation only. No Typora binary, ASAR archive, compiled
   bytecode, printable-string dump, proprietary resource, built-in theme,
   font, or installer is used as an implementation input.
2. No decompilation, disassembly, or debugging-restriction bypass is used.
3. Behavior is derived from public documentation, synthetic fixtures, and
   user-approved Typora 1 captures only. Candidate tests are not parity
   evidence.
4. User themes are runtime data. Their bytes and relative asset URLs are
   preserved; any export-time security transformation is recorded separately.
5. Tests use synthetic documents only. Personal drafts, profiles, credentials,
   and private configuration are never opened.

## Shawon review required

- [ ] Review Typora EULA clause 4.2.7 and applicable law before any future
      reverse-engineering request: https://docs.typora.io/guide/license-agreement
- [ ] Approve Typora 1 reference captures before any parity claim.
- [ ] Review theme licenses before redistributing any theme.

No reverse engineering is performed by this repository, so the Phase 0 legal
stop gate does not block clean-room implementation. Parity claims remain
blocked until reference captures exist.

## Architecture exclusions

The GPUI + WebView2 arrangement tested in the feasibility spike is excluded.
The native shell candidate is Tauri 2 / Wry with OS-native menus and dialogs.
That candidate must still pass the Phase 1 pixel/input gate before it is
considered validated.