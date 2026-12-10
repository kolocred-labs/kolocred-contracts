# Threat model

What KoloCred protects, who could attack it, what the design already does about each attack, and what is still open. It covers the three contracts in this repo, the member app ([`kolocred-app`](https://github.com/kolocred-labs/kolocred-app)) and the credit API ([`kolocred-credit-api`](https://github.com/kolocred-labs/kolocred-credit-api)).

Status: unaudited, testnet only. Open problems link to Wave issues; fixing them is part of the path to mainnet.

Last reviewed: 2026-12-05, against `main` at the M1 contracts and the M3 app.

## What is protected

| Asset | Where it lives | Why it matters |
| --- | --- | --- |
| Collateral and contributions | each `circle` contract's balance of its asset | members' money |
| The pot of each round | the `circle`, paid to `members[round - 1]` | the reason people join |
| The savings record | `record` contract: `Outcome(circle, member, round)`, `Summary(member)`, `Finished` | what lenders rely on; it must be true and unchangeable |
| Consents | credit API database, each with the member's SEP-53 signature | who may read a member's record through the API |
| The member's key | the phone's secure store (the browser's `localStorage` in the web preview) | signs every payment and consent |

## Actors

| Actor | Can do | Trusted for |
| --- | --- | --- |
| Member | join, contribute, withdraw in circles they are invited to; sign consents | nothing beyond their own actions |
| Organizer | choose the rules and the payout order; start the circle | nothing after creation: a circle has no admin |
| Anyone | call `close_round` once a round has closed; read every contract | nothing |
| Admin of `record` and `factory` | `set_factory` once; `set_circle_wasm`; upgrade both contracts after a 2-day time lock; transfer admin | not changing past entries (enforced only by the time lock and public events) |
| Asset issuer | for an asset with those flags: freeze accounts, claw back balances | keeping the asset transferable |
| Credit API operator | run the indexer and the API, register lenders | relaying `record.summary` honestly, keeping the access log |
| Lender | read a member's record through the API while a consent is active | nothing |

## Trust assumptions

1. Stellar validators close ledgers with honest timestamps, give or take a few seconds. Due and close times compare against the ledger's clock.
2. The admin key of `record` and `factory` is held safely. Today it is one testnet key (`kolocred-admin`); see [`docs/ADMIN.md`](ADMIN.md) and `scripts/multisig-admin-testnet.sh` for the 2-of-3 multisig setup required before mainnet.
3. The asset a circle saves in stays transferable for the life of the circle.
4. A lender treats the record as evidence of behaviour, not as identity: an address is not a person.

## Attacks and mitigations

### Writing false entries to the record

**Attack:** a contract that is not a real circle calls `record.log` to give an address a perfect history.

**Mitigation:** `log` and `log_finish` require the calling circle's own authorization and refuse any circle the factory did not register (`NotCircle`). Registration happens only inside `factory.create_circle`, in the same transaction as the deployment, and `set_factory` can run only once. There is no function that edits or deletes an entry, for anyone. Tests: `contracts/record/src/test.rs`.

**Open:** see [Factory admin swaps the circle code](#factory-admin-swaps-the-circle-code).

### Factory admin swaps the circle code

**Attack:** the factory admin calls `set_circle_wasm` with code that logs whatever it likes to the record, or sends collateral elsewhere. Every circle created afterwards runs that code, and `set_circle_wasm` takes effect at once. Circles created before the change keep their code.

**Mitigation today:** `set_circle_wasm` publishes `circle_wasm_set`, so a watcher can see it; the app refuses contracts that do not point at this deployment's record.

**Open:** put `set_circle_wasm` behind the same 2-day time lock as upgrades ([kolocred-contracts#1](https://github.com/kolocred-labs/kolocred-contracts/issues/1)), and hold the admin role in a 2-of-3 multisig account ([`docs/ADMIN.md`](ADMIN.md), `scripts/multisig-admin-testnet.sh`).

### Admin upgrades the record to rewrite history

**Attack:** the admin upgrades `record` to code that changes past summaries.

**Mitigation:** upgrades wait `UPGRADE_DELAY_LEDGERS` (about 2 days) after `propose_upgrade`, which emits an event, so members, lenders and the credit API can see a pending upgrade and react. `transfer_admin` needs both the old and the new admin to sign.

**Open:** a single key can still do this after the delay. Run the admin role from a 2-of-3 multisig account ([`docs/ADMIN.md`](ADMIN.md), `scripts/multisig-admin-testnet.sh`); in the long run, a record with no upgrade path at all.

### A member takes an early pot and stops paying

**Attack:** this is the oldest risk in any Ajo. The member who receives the pot in round 1 or 2 stops contributing afterwards.

**Mitigation:**
- Each member posts one contribution as collateral when joining. The first missed round is paid from it, so that round's recipient still gets a full pot.
- Anything beyond the collateral becomes the member's debt, and the member is marked `defaulted`. If their own payout is still to come, the debt is withheld from it and handed to the members who were short.
- The record logs every missed round and, at the end, the circle as defaulted (`circles_defaulted`). That is the deterrent: the member's record now shows it to every lender they ask.

**Open:** one contribution of collateral covers one missed round. A member who receives the pot in round 1 and then misses several rounds leaves later recipients short, and only the record punishes it. Options are a larger collateral chosen by the organizer ([kolocred-contracts#4](https://github.com/kolocred-labs/kolocred-contracts/issues/4)), and putting members with a weaker record later in the payout order, which the organizer can already do.

### The organizer arranges the payout order to their own benefit

**Attack:** the organizer puts themself or friends first in the payout order, then they stop paying.

**Mitigation:** the order is fixed in the circle's config at creation, and the app's Join screen shows each member their own turn and the full order before they pay collateral. Joining is a choice. The early-pot attack above then applies, with its mitigations.

### Self-dealing to build a fake record

**Attack:** one person creates circles among accounts they control, pays on time from all of them, and builds a perfect record cheaply, because the pot comes back to them.

**Mitigation:** the record shows behaviour, not identity, and the credit API returns each circle with its members, so a lender can see circles made of fresh accounts that only ever save with each other. Every round costs real fees and locks real money for its duration.

**Open:** nothing in the summary itself separates a circle of strangers from a circle of one person. Recording per-circle size and contribution, so lenders can weight circles ([kolocred-contracts#5](https://github.com/kolocred-labs/kolocred-contracts/issues/5)), and showing a member's distinct co-members in the credit API ([kolocred-credit-api#9](https://github.com/kolocred-labs/kolocred-credit-api/issues/9)), are the next steps. Lenders should combine the record with their own checks.

### A circle never fills and the collateral is stuck

**Attack (or plain accident):** one invited member never joins. The circle cannot start, and the members who did join have their collateral locked with no way out.

**Mitigation:** none today. The app shows "Waiting for everyone to join", and the organizer can only wait.

**Open:** let the organizer cancel a forming circle, or let anyone cancel it after a deadline, refunding every member's collateral ([kolocred-contracts#2](https://github.com/kolocred-labs/kolocred-contracts/issues/2)).

### The asset is frozen or clawed back

**Attack:** the issuer of the circle's asset freezes the circle's balance or a recipient's account, or claws funds back. `close_round` pays the recipient in the same transaction as it moves the circle forward, so one failed transfer stops the whole circle, and every member's collateral stays locked.

**Mitigation:** on testnet circles save in XLM, which has no issuer. The record never depends on the asset.

**Open:** an asset allowlist in the factory, so circles use only assets whose issuers cannot freeze or claw back, or whose risk is known ([kolocred-contracts#3](https://github.com/kolocred-labs/kolocred-contracts/issues/3)).

### Timing: paying late but being recorded as on time

**Attack:** a member pays after the due time and hopes for an on-time entry, or a validator skews the clock.

**Mitigation:** the circle compares `env.ledger().timestamp()` with `due_at(r)` and `closes_at(r)` itself; the member chooses nothing. A payment after `closes_at` fails with `RoundClosed`. Validator clock drift is seconds, against rounds of at least a minute (at least a day in real use).

### Nobody closes the round

**Attack:** members delay `close_round` to keep the pot from the recipient.

**Mitigation:** anyone can call `close_round` once the round's late period is over, including the recipient, whose app shows the button. Late payments are refused after the close time whether or not the round has been closed.

### Storage expires

**Attack (or neglect):** record entries or `Paid` entries are archived after their time to live, and an outcome looks missing.

**Mitigation:** every write extends the entry to 90 days and the contract instances are extended on use. Archived Soroban entries can be restored; they are not deleted.

**Open:** a cheap way for anyone to extend a member's record entries, and a restore step in the app when it meets an archived entry ([kolocred-contracts#7](https://github.com/kolocred-labs/kolocred-contracts/issues/7)).

### Privacy of the record

**Attack:** someone links an address to a person and reads their saving behaviour.

**Mitigation:** the contracts and the app hold no names, phone numbers or documents; circle names stay on the phone. The credit API serves the record only to lenders the member consented to, and logs every request.

**Open, by design:** the record is on a public ledger. A consent controls access through the credit API, not to the chain. Anyone who knows a member's address can read `record.summary` directly. The app says so on the Lender access screen, and members should share their address only with people in their circles and lenders they choose.

### Forged or replayed consents

**Attack:** someone sends the credit API a consent the member never signed, or reuses one.

**Mitigation:** the API rebuilds the exact consent message (network, member, lender, scope, expiry, nonce) and verifies the member's SEP-53 signature over it. It refuses an expiry in the past or more than `CONSENT_MAX_DAYS` away, and a nonce the member has used before. Sign-in is SEP-10, and whether the caller is a lender is checked against the database on every request. The app shows the exact message before the member signs.

### A dishonest credit API

**Attack:** the operator returns a better summary than the record holds, or hides reads from the access log.

**Mitigation:** the API relays `record.summary` by simulating the contract and returns the ledger it read at, so a lender can check the same value on any Stellar RPC. Consents carry the member's signature, so the lender keeps proof of permission.

**Open:** the access log is only as honest as the operator. Signing and chaining every entry, so a member can detect a removed or altered one ([kolocred-credit-api#6](https://github.com/kolocred-labs/kolocred-credit-api/issues/6)).

### Losing the phone or the key

**Attack:** the phone is lost, stolen or reset.

**Mitigation:** the key is in the phone's secure store, readable only after the phone's fingerprint, face or PIN check, and is never shown or sent anywhere.

**Open:** there is no backup, so a lost phone is a lost account, including its collateral and its record. Key backup and recovery ([kolocred-app#1](https://github.com/kolocred-labs/kolocred-app/issues/1)) and signing with a wallet app the member already has ([kolocred-app#5](https://github.com/kolocred-labs/kolocred-app/issues/5)). The web preview keeps the key in `localStorage`, where any script on the page could read it; it is for testnet only.

## Out of scope

- Bugs in Soroban, the Stellar Asset Contract or Stellar RPC.
- Phones that are already compromised (rooted, with malware that reads the screen or the secure store).
- Disputes about who agreed to what outside the contract, such as a promise to pay someone back off-chain.

## Reporting

Report a vulnerability privately through the Security tab of the affected repo ([`SECURITY.md`](../SECURITY.md)). Do not open a public issue.
