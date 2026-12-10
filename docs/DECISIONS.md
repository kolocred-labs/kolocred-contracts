# Decisions

Architecture and product decisions for this repo, newest first. Add an entry whenever a choice is made that the PRD, SPEC or standards do not already settle. Never edit an old entry; if a decision changes, add a new entry that supersedes it.

## 2026-12-10: Keep Summary.saved as a deprecated legacy sum alongside per-asset totals

- Status: accepted
- Context: `Summary.saved` adds up contributions across every circle regardless of asset, which mixes units once circles use more than one asset (such as XLM and USDC).
- Decision: keep `Summary.saved` populated for backwards compatibility with existing clients, and add per-asset persistent storage `Saved(member, asset) -> i128` plus a bounded `MemberAssets(member) -> Vec<Address>` (capped at `MAX_MEMBER_ASSETS = 32`), exposed via `saved(member, asset)` and `assets(member)`. Once a member reaches 32 distinct assets, `MemberAssets` stops appending so `log` (and therefore `circle.contribute`) can never revert, while `Saved(member, asset)` continues to record exact totals for any asset.
- Consequences: existing callers of `record.summary(member)` continue to work without breaking XDR decoding; lenders and `kolocred-credit-api` should read `assets(member)` and `saved(member, asset)` for multi-asset totals.

## 2026-12-08: Public organization branding and education reference

- Status: accepted
- Context: the organization profile and project READMEs need a visible, factual pointer to the owner's Stellar education evidence for the Wave application.
- Decision: store the original square SVG at [`kolocred-labs/.github/brand/kolocred-labs-logo.svg`](https://github.com/kolocred-labs/.github/blob/main/brand/kolocred-labs-logo.svg), embed it from the organization profile and project READMEs, and describe the Quest URL as an external education reference without adding credential, endorsement or audit claims.
- Consequences: the Quest page remains the source of truth for its contents; the organization avatar still has to be selected separately in GitHub settings.

## 2026-12-04: Circle members' state in one instance entry

- Status: accepted
- Context: `close_round` touches every member. With per-member persistent entries, a 20-member circle reads and writes dozens of entries in one transaction, close to Soroban's per-transaction entry limits.
- Decision: keep every member's collateral, debt, shortfall, claimable amount, default flag and last paid round in one `Map` in instance storage; only each contribution's outcome is a persistent entry.
- Reason: the circle's own state is one entry whatever the size; a map of 20 small structs is well within the instance size limit.
- Consequences: the remaining per-member cost of `close_round` is the call to `record` for each member who missed, and of the last `close_round` the `log_finish` call for every member. Splitting finishing into its own call for large circles is a candidate Wave issue.

## 2026-12-04: Compensation goes first to members who never defaulted

- Status: accepted (refines "Collateral, debts and compensation")
- Context: a defaulted member can also have received a short pot, for example when they missed their own round. Paying them compensation from what was withheld from them would reward the default.
- Decision: when a circle finishes, what was withheld is handed out to members with a shortfall who never defaulted, in payout order, and only then to defaulted members.
- Consequences: covered by the scenario tests, including one where a debt is never recovered and the last recipient bears it.

## 2026-12-04: Test USDC issued by the deployer on testnet

- Status: accepted
- Context: circles need an asset; Circle's testnet USDC cannot be minted on demand for scripted runs.
- Decision: `scripts/deploy-testnet.sh` uses `USDC` issued by the admin identity, wrapped in its Stellar Asset Contract; `scripts/rotation-testnet.sh` mints it to five member identities.
- Consequences: the asset id is in `deployments/testnet.json`; circles accept any asset, so the app can use another one later.

## 2026-12-04: Prior art and what the record must guarantee

- Status: accepted
- Context: about nine savings-circle repos are already in the Stellar Wave. Their contracts were read (public functions and reputation logic only; no code copied) before writing `SPEC.md`. CircleUp's reputation is a count of completed rounds written by callers an admin authorizes; OpenAjo stores completions and defaults, written by admin-set reporters, and its admin can rewrite a member's numbers (`correct`). None record late versus on-time payments or the amount saved, and none tie access to the member's consent.
- Decision: the `record` accepts writes only from circles the factory deployed and registered in the same transaction; it has no edit or delete function for anyone; it keeps on-time, late and missed rounds, the amount saved and circles completed or defaulted; circles have no admin or upgrade.
- Reason: a credit record is only useful to a lender if no operator can inflate or erase it. This is what makes KoloCred different, so it is enforced by the contracts, not by policy.
- Consequences: a mistake in the record cannot be corrected on chain; the credit API may show context next to an entry but never changes it. Bugs in `circle` logic are fixed for future circles by changing the factory's wasm hash.

## 2026-12-04: Collateral, debts and compensation

- Status: accepted
- Context: the PRD fixes collateral at one contribution and says a member whose collateral runs out is defaulted and their later payouts are reduced. It does not say where the withheld money goes.
- Decision: a missed contribution is taken from collateral; any part not covered becomes the member's `Debt`. A defaulted member's later payout is withheld up to their debt into `Recovered`. When the circle finishes, `Recovered` is paid to members who received a short pot, in payout order, with their remaining collateral.
- Reason: members who were shorted by someone else's default are made whole first, every token is accounted for, and the rule is deterministic with at most 20 members.
- Consequences: tests must show that everything paid in equals everything paid out in every scenario (SPEC.md, "Conservation").

## 2026-12-04: One-minute minimum round

- Status: accepted
- Context: the PRD speaks of rounds in days, but M1 must script a full rotation on testnet.
- Options: a minimum of one day (a 5-member testnet rotation takes 5 days); a separate testnet build; a one-minute minimum.
- Decision: `MIN_ROUND_SECS` is 60 seconds and `MAX_ROUND_SECS` 90 days; the app offers whole days.
- Reason: one build for testnet and production, and a full rotation scripted in minutes.
- Consequences: nothing on chain stops an organizer from choosing very short rounds; the app is where sensible defaults live.

## 2026-12-04: Local Windows builds use the GNU toolchain

- Status: accepted
- Context: the maintainer's Windows machine has no Visual Studio C++ build tools, so the default MSVC toolchain cannot link build scripts.
- Decision: build and test locally with `1.100.0-x86_64-pc-windows-gnu` via `RUSTUP_TOOLCHAIN`; CI uses Linux and the pinned `1.100.0`.
- Reason: same compiler version, no extra install of several gigabytes.
- Consequences: documented in the README quick start; CI remains the reference build.

## 2026-12-04: Two audit advisories accepted until soroban-sdk upgrades

- Status: accepted
- Context: `cargo audit` reports RUSTSEC-2026-0387 (crypto-bigint 0.5.5) and RUSTSEC-2026-0620 (curve25519-dalek 4.1.3), both reached only through `soroban-env-host`, which runs in tests and tooling, never in the deployed wasm.
- Decision: ignore both in `.cargo/audit.toml`, with the dependency path written there.
- Reason: the patched versions need a soroban-sdk release that does not exist yet; the contracts on chain do not link either crate.
- Consequences: remove each ignore as soon as soroban-sdk moves past it.

## 2026-12-04: Renamed to KoloCred, organization kolocred-labs

- Status: accepted (supersedes the 2026-11-28 names entry)
- Context: before creating the organization, the owners checked the Stellar Wave list. `esusuproof` was still free, but savings circles were already well covered in the Wave (about nine approved repos, including Ajosave, OpenAjo, CircleUp, Moistello and EsuStellar).
- Options: keep EsusuProof; pick a fresh name that is free on GitHub and in the Wave.
- Decision: product name KoloCred ("kolo" is the Nigerian piggy bank); GitHub organization `kolocred-labs`, owned by OTimileyin and Pafekzy; repos `kolocred-contracts`, `kolocred-app`, `kolocred-credit-api`.
- Reason: a distinct name for a project whose focus is the credit record, not the circle itself.
- Consequences: every document and link uses the new names.

## 2026-11-28: Project and repo names

- Status: accepted
- Context: The first names proposed were already used on GitHub.
- Options: keep the original names; choose new names that are free.
- Decision: `esusuproof` for the organization and `esusuproof-contracts` for this repo.
- Reason: on 2026-11-28 no GitHub account, organization or repo used the name, and no Stellar Wave repo did.
- Consequences: re-check right before creating the organization; names can be taken at any time.
