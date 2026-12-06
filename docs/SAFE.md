# Niscoa Safe v1 (design)

Status: design. Nothing in this document is built. Nothing in it has been audited. No contract is deployed on any network.
The Safe guards money. Where this document and a convenience disagree, the document wins.

This document is the contract between the teams that build the Safe: the Rust cores, the Solidity contracts, the wasm package, the web app and the CLI. `docs/PROTOCOL.md`, `docs/ARCHITECTURE.md` and `docs/API.md` stay the source for everything else. Section 11 lists the exact additions those three documents need.

## Conventions

- MUST, MUST NOT and MAY are normative. Byte layouts, field rules in tables and numbered checks are normative as written, with or without one of these words.
- `a || b` is byte concatenation. A quoted string such as `"niscoa/safe/v1"` means its ASCII bytes, with no terminator and no length prefix. `0x0e` is one byte. `[n]` is a byte array of exactly n bytes.
- A **word** is 32 bytes, big-endian, as in the EVM ABI. An address in a word is 12 zero bytes followed by the 20 address bytes. An unsigned integer in a word is left-padded with zero bytes.
- **Times in a Safe message and in a Safe contract are Unix seconds**, because `block.timestamp` counts seconds. Rust names end in `_s` and TypeScript names end in `S`. Everywhere else Niscoa counts milliseconds.
- **Amounts in the Safe are integers in the smallest unit of the asset** (wei for ETH), from 0 to 2^256 - 1. The Niscoa scale of 10^-8 does not apply here. JSON carries them as decimal strings. No float holds an amount.
- Long decimal numbers are written with a comma between groups of three digits. The commas are not part of the value.
- A name in code font such as `BadNonce` is a contract error. A name such as `bad_nonce` is the matching reason in the wasm package and the CLI (section 5.7).
- Marks on facts. **[S]** read from a standard or a specification. **[P]** a measurement published by someone else, not reproduced by the project. **[M]** measured by the project's studies on 5 and 6 December 2026. **[E]** an estimate. **[U]** not confirmed from a primary source. Every [E] and [U] is an open item (section 12) or a prototype step (section 8).
- The label **estimate until measured** means: no contract has been built, the number comes from arithmetic, and the prototype of section 8 replaces it.

## 1. What the Safe is

### 1.1 In three sentences

1. A Safe is a small contract on Ethereum that holds one person's coins.
2. It pays out only when it sees a valid SLH-DSA signature (FIPS 205, parameter set SLH-DSA-SHA2-128s) made by that person's Safe key, which is derived on their own device from their 24 Niscoa words.
3. Niscoa holds no key, runs no server for it, and cannot move, freeze, change or recover anything in it.

### 1.2 What it is not

| It is not | Because |
|---|---|
| Custody | No key of Niscoa has any power. There is no administrator, no pause, no upgrade and no fee. |
| A wallet or a smart account | It cannot trade, approve, call other contracts or sign messages. It holds and it pays out. |
| A pool | Each person has their own contract with its own address and balance. Nothing is shared and nothing is hidden. Every Safe, balance and request is public on the chain. |
| A part of the Niscoa ledger | It lives on Ethereum. No Niscoa node sees a Safe, a Safe key or a Safe balance. |
| Protection for Ethereum, a token or a bridge | The chain's own signatures and consensus are not post-quantum today (section 6.2). The Safe protects one thing: the right to take assets out. |
| Approved, certified or validated by NIST | It uses an algorithm that NIST standardized. NIST has not looked at Niscoa (section 2.3). |
| Audited | Not until stage 2 of section 9 is complete. |
| A Safe for Bitcoin or Solana | Bitcoin Script cannot verify SLH-DSA. A Solana transaction holds 4,096 bytes and the signature is 7,856 bytes [S]. Neither is in scope. |
| A way to earn | It pays no yield and offers no reason to deposit other than holding. |

### 1.3 How the fixed principles are met

| Principle | In this design |
|---|---|
| Niscoa never holds money or keys | The Safe key is derived and used inside the wallet worker or the CLI. The contracts have no owner. The factory can create Safes and nothing else. |
| No server of Niscoa sees a secret, an order or a balance | The page reads the chain through the user's own wallet and public RPC endpoints that need no key. The Niscoa node has no Safe route. |
| No paid infrastructure and no server-side API key | None is needed for stages 0 and 1. Chain reads need no key (section 5.4). The one cost that cannot be avoided before real funds is an independent audit (section 9.3). Deployment gas on a network that carries value is paid once by the owner: about 16 to 28 million gas under the Glamsterdam rules and 2.3 to 4.0 million under today's rules [E], which is about 63 to 111 US dollars at the 7-day average base fee of section 4.5 under the Glamsterdam rules. Each user pays the gas to create their own Safe (section 4.4). |
| Rust where it makes sense | Derivation, the signed message, signing, self-verification, ABI encoding, address computation, state decoding and every pre-signing check are Rust, compiled to WebAssembly. The on-chain verifier has to be EVM code. A Rust EVM runs it inside `cargo test`. |
| Security first, unaudited software | Section 5.8 lists the rails. Section 6 says what remains at risk. |
| Testable without real funds | Section 10. Local chain, then Sepolia. The code contains no deployment on a network that carries value. |

### 1.4 Components and owners

| Component | Lives in | Owns |
|---|---|---|
| Safe key types, derivation, the signed message, typed signing and verifying | crate `niscoa-crypto`, modules `derive` and `safe` | every byte that is signed (sections 2 and 5.1) |
| Deployment records, Safe address, ABI encoding and decoding, pre-signing checks, building of calls | new crate `niscoa-safe` (sans-I/O, builds for wasm32) | everything the page sends to or reads from the chain for a Safe (section 5.2) |
| Verifier contract | `contracts/src/SlhDsaSha2128sVerifier.sol` | FIPS 205 verification on chain (section 3.13) |
| Safe contract | `contracts/src/NiscoaSafe.sol` | custody rules of one Safe (sections 3.4 to 3.12) |
| Factory contract | `contracts/src/NiscoaSafeFactory.sol` | creation of Safes at addresses that commit to their settings (section 3.3) |
| Deployment files | `contracts/deployments/<deployment id>.json` | the exact deployer calldata, the expected addresses and the expected runtime code hashes of one deployment (section 9.1) |
| Wallet group exports for the Safe | crate `niscoa-wasm` | the worker interface (section 5.3) |
| Chain access, flows, records, pages | `web/src/lib/safe/`, `web/src/app/safe/` | all I/O and all screens (sections 5.4 to 5.6) |
| Reference signer | crate `niscoa-cli`, command group `safe` | the same Rust code without a browser (section 5.9) |
| Contract tests, fuzzing, gas reports | `contracts/test/` | section 10 |

### 1.5 Scope

| Release | Content |
|---|---|
| First release. Test networks only. | The three contracts with the native-coin path and the ERC-20 path. The Rust module and crate. The wasm exports. The web flow for the native coin: create, check, deposit, balance, take out to the owner's wallet, send to another address after the delay, cancel, close, move to a new Safe, forward, find a Safe again. The CLI commands of section 5.9, which also take tokens out. Every test of section 10. Deployments: a local chain and Sepolia. |
| After an independent audit, by the owner alone | A capped pilot on a network that carries value (section 9). |
| Later | Tokens in the app, one by one from a pinned list, each with its issuer risk shown. A category 5 Safe if a SHA-512 verifier is measured to fit. Rollups. Mobile wallets. A Safe key from a second phrase. A Safe key that pays its own gas through frame transactions (EIP-8141, Draft) [U]: the draft lets a public-mempool node spend at most 100,000 gas (`MAX_VERIFY_GAS`) on validation, and validation may read only the sender's storage [S] https://eips.ethereum.org/EIPS/eip-8141 . One SLH-DSA-SHA2-128s verification needs at least 443,560 gas (section 4.2). So this needs an SLH-DSA verifier in the protocol, or a private relay, and neither exists. |
| Not planned | Bitcoin. Solana. Any administrator function. Any yield. |

## 2. Cryptography

### 2.1 Algorithm and parameter set

**SLH-DSA-SHA2-128s. FIPS 205, pure (not pre-hash), hedged signing.** [S] https://doi.org/10.6028/NIST.FIPS.205

| Parameter (FIPS 205 Table 2) | Value |
|---|---|
| n | 16 |
| h, d, h' | 63, 7, 9 |
| a, k | 12, 14 |
| lg w, len | 4, 35 |
| m | 30 |
| Security category | **1** |
| Public key | 32 bytes: `PK.seed [16] \|\| PK.root [16]` |
| Signature | exactly 7,856 bytes: `R [16] \|\| SIG_FORS [2,912] \|\| SIG_HT [4,928]` |
| Signatures per key | 2^64. The scheme is stateless. |

Hash functions of this set (FIPS 205 section 11.2.1). Every one is SHA-256. `ADRS_c` is the 22-byte compressed address. `0^48` is 48 zero bytes. `Trunc16` keeps the first 16 bytes.

| Function | Definition | Input bytes |
|---|---|---|
| `H_msg(R, PK.seed, PK.root, M')` | `MGF1-SHA-256( R \|\| PK.seed \|\| SHA-256(R \|\| PK.seed \|\| PK.root \|\| M'), 30 )` | inner hash: 48 + length of `M'`. One MGF1 block: 68. |
| `F(PK.seed, ADRS, M1)` | `Trunc16( SHA-256( PK.seed \|\| 0^48 \|\| ADRS_c \|\| M1 ) )`, `M1 [16]` | 102 |
| `H(PK.seed, ADRS, M2)` | the same with `M2 [32]` | 118 |
| `T_l(PK.seed, ADRS, M_l)` | the same with `M_l [16 * l]` | 646 for l = 35, 310 for l = 14 |
| `PRF`, `PRF_msg` | SHA-256 and HMAC-SHA-256. Used by the signer only. | |

The algorithms used are FIPS 205 Algorithm 18 (`slh_keygen_internal`), 22 (`slh_sign`), 24 (`slh_verify`) and 20 (`slh_verify_internal`) with their subroutines 17, 13, 11, 8, 5 and 4.

### 2.2 Why this set

| Criterion | SLH-DSA-SHA2-128s |
|---|---|
| Standard | A final NIST standard, used bit for bit. No hash function is swapped and no parameter is changed. |
| Fit to the EVM | SHA-256 is the only NIST hash function the EVM offers as a cheap built-in: precompile `0x02`, 60 gas plus 12 per word [S]. No SHA-512, SHAKE, SHA-3, Keccak-f, NTT or post-quantum signature precompile exists in Osaka, Amsterdam or Bogota [S] https://github.com/ethereum/execution-specs |
| Security basis | SHA-256 only. No lattice assumption. It shares no hash function with the Niscoa account key, which uses Keccak inside ML-DSA. |
| Stateless | One phrase can be restored on several devices with no counter to keep. A stateful scheme in a browser wallet loses money when state is lost or copied. |
| Key on chain | 32 bytes. |
| Cost | About 1.0 million gas per withdrawal. Estimate until measured (section 4). |
| Rust | `slh-dsa` 0.2.0, type `Sha2_128s`, already a workspace dependency. `fips205` 0.5.0 is the second implementation for differential tests. For this set the two give the same public key and byte-identical deterministic signatures [M]. |

The weak point is the category. Category 1 means at least as hard to break as AES-128. For a hash-based scheme the known quantum attack is Grover search on a 128-bit hash output, about 2^64 hash evaluations that must run one after another on a fault-tolerant machine [E]. Category 1 is the lowest of NIST's five. The recovery key (SLH-DSA-SHA2-256s) and the ML-DSA-87 part of the account key are category 5. The ML-DSA-65 part of the session key is category 3. Both composites also contain Ed25519, which is not post-quantum (PROTOCOL 2). The US national-security profile CNSA 2.0 allows only ML-DSA-87 for general signatures, so SLH-DSA is outside it at any category [U]. The owner accepts category 1 on purpose or the Safe waits (section 13).

Options that are not used

| Option | Reason |
|---|---|
| SLH-DSA-SHA2-192s, -256s | They need SHA-512, which the EVM lacks. Estimated 9 to 18 million and 13 to 25 million gas [E] against a hard cap of 16,777,216 gas per transaction [S] EIP-7825. Listed under "Later". |
| SLH-DSA SHAKE sets | At least 88.5 million gas [E]. |
| ML-DSA-44, -65, -87 | The best published exact ML-DSA-44 verifier costs 1.23 million gas and needs a 20,545-byte expanded key stored per user for 4.11 million gas [P]. No ML-DSA-87 verifier was found [U]. Lattice assumption. A larger verifier to audit. |
| Falcon, FN-DSA | No FIPS 206 text exists. |
| LMS, XMSS (SP 800-208) | Stateful. A second signature under one one-time key lets an attacker forge. NIST allows them only inside hardware modules. |
| SLH-DSA-SHA2-128-24 (draft SP 800-230) | A draft. One signature needs about 1.07 billion hash calls [P], about four minutes in WebAssembly [E]. |
| Keccak variants, bare WOTS+ or Lamport | Cheaper. Not a NIST standard. |
| A zero-knowledge proof of a signature | Groth16 and KZG are not post-quantum. A hash-based proof verifier costs 5.65 million gas and proving takes minutes [P]. |
| EIP-7702 | The ECDSA key keeps full authority over the account. |

### 2.3 Standard status and what may be claimed

- FIPS 205 is final. The Safe follows it without change.
- Departure 1, on purpose: FIPS 205 says key seeds shall come from an approved random bit generator. The Safe key is derived from the phrase, so that 24 words restore it. PROTOCOL 6.1 makes the same departure for the other keys.
- Departure 2: no part of the implementation is a validated cryptographic module. The `slh-dsa` crate is unaudited and its 0.2.0 release dates from 3 December 2026.
- The only wording about NIST that users may see is the text of section 7.5 and line 2 of section 7.6. Neither is shown before gate rows G1 to G3 of section 8 pass. Until then section 7.6 shows its lines 1 and 3 only.
- These words MUST NOT appear in text that users see about the Safe: "NIST approved", "NIST certified", "NIST validated", "NIST compliant", "under NIST", "secured by NIST", "category 5", "256-bit", "quantum-proof", "unbreakable", "unhackable", "guaranteed", "risk-free", "insured", "your money is safe". Text that users see means strings in the app, output of the CLI, and public pages and posts about the Safe. A CI check searches `web/src/app/safe/`, `web/src/lib/safe/` and `crates/niscoa-cli/src/safe/` for each term, without regard to case, and fails on a match. Public pages and posts are checked by the person who publishes them. Design documents MAY use "category 5" and "256-bit" for other keys and for options that are not used.
- No text that users see may say when quantum computers arrive or that a given curve is broken.

### 2.4 The Safe key

The Safe key is a separate key. It is not the account key, not the recovery key and not a session key. It signs Safe messages (section 2.7) and nothing else.

Derivation extends PROTOCOL 6.1. `seed` is the 64-byte BIP-39 seed of the Niscoa phrase and `PRK` is the same value as today.

```
PRK       = HKDF-Extract( SHA-512, salt = "NISCOA-KDF-V1", ikm = seed )
info      = "niscoa/v1/" || account_index_be32 || "/" || safe_index_be32 || "/" || "safe-evm/slhdsa-sha2-128s/seed"
out       = HKDF-Expand( PRK, info, 48 )
SK.seed   = out[0..16]
SK.prf    = out[16..32]
PK.seed   = out[32..48]
(SK, PK)  = slh_keygen_internal( SK.seed, SK.prf, PK.seed )          FIPS 205 Algorithm 18
safe_pk   = PK.seed || PK.root                                        32 bytes
```

| label (ASCII) | Bytes | L | Counter used | Output |
|---|---|---|---|---|
| `safe-evm/slhdsa-sha2-128s/seed` | 30 | 48 | `safe_index` | `SK.seed [16]`, then `SK.prf [16]`, then `PK.seed [16]` |

Worked layout of `info` for `account_index = 0` and `safe_index = 0` (50 bytes):

| Offset | Length | Bytes (hex) | Meaning |
|---|---|---|---|
| 0 | 10 | `6e 69 73 63 6f 61 2f 76 31 2f` | ASCII `niscoa/v1/` |
| 10 | 4 | `00 00 00 00` | `account_index` = 0 |
| 14 | 1 | `2f` | ASCII `/` |
| 15 | 4 | `00 00 00 00` | `safe_index` = 0 |
| 19 | 1 | `2f` | ASCII `/` |
| 20 | 30 | `73 61 66 65 2d 65 76 6d 2f 73 6c 68 64 73 61 2d 73 68 61 32 2d 31 32 38 73 2f 73 65 65 64` | ASCII `safe-evm/slhdsa-sha2-128s/seed` |

For `account_index = 1` and `safe_index = 2` the 50 bytes are `6e6973636f612f76312f` `00000001` `2f` `00000002` `2f` `736166652d65766d2f736c686473612d736861322d313238732f73656564`.

Rules

- The label is new, so the output is independent of every other Niscoa key. An implementation MUST NOT feed the recovery seed, account-key bytes or session-key bytes to any Safe function.
- The Safe key MUST NOT sign with any ctx other than `niscoa/safe/v1`. The account, recovery and session keys MUST NOT sign with that ctx.
- A phrase of another wallet MUST NOT be used. The Safe key comes from a Niscoa phrase only (PROTOCOL 6.1).
- The key exists only inside the wallet worker or the CLI process. Expanded keys are rebuilt in memory and zeroized after use (PROTOCOL 6.5).
- Derivation does not depend on the network. The same phrase and index give the same Safe key on every chain. A signed message names its chain and its Safe, so a signature works in one place only (section 2.7).
- PROTOCOL 6.1 says that a phrase typed into a devnet web page MUST NOT be used on a network that carries value, and PROTOCOL 6.5 says the browser wallet is for devnet keys. Rule R7 of `docs/LIVE-TRADING.md` says the Niscoa phrase never derives a key that holds real funds on another chain. A Safe on a test network conflicts with none of these rules. A Safe that holds real value, keyed from a phrase used in the devnet web app, conflicts with all three. That conflict is an owner decision (section 13, item 6). No Safe may exist on a value network before the decision is recorded in PROTOCOL.md and in `docs/LIVE-TRADING.md`.

### 2.5 Generation rules

`safe_index` is a 32-bit counter kept by the wallet. It is the third counter beside `account_generation` and `recovery_generation` and is independent of both. It is not stored on the Niscoa ledger.

1. `safe_index` starts at 0.
2. One index gives one Safe key. Within one deployment and one owner address, one index gives one Safe. The same Safe key MAY also control a Safe of another owner or of another deployment. Each of these is a different Safe at a different address. The same Safe MAY exist on more than one chain at the same address.
3. A Safe key is fixed for the life of its Safe. There is no key rotation inside a Safe. To change the key, the user moves to a new Safe made from the next index, or from a new phrase, and closes the old one (section 3.8).
4. For a new Safe a wallet MUST use the lowest index that its records and its discovery scan (section 5.6.8) show as unused for that deployment and that owner. Within one deployment and one owner an index is never reused, also after its Safe is closed.
5. Before a wallet signs with a Safe key it MUST read the Safe from the chain and check that the derived public key equals the key in the Safe (section 5.5). It MUST refuse to sign when the check fails, and tell the user that these words do not control this Safe.
6. Use of one index with several owners or several deployments is allowed and harmless. So is reuse by a wallet that lost its records. Every signed message names exactly one Safe by chain and address, so a signature for one of them is refused by every other.

### 2.6 Key identifiers

| Identifier | Bytes | Text form | Use |
|---|---|---|---|
| `safe_pk` | 32 | 64 lower-case hex digits, no prefix | The Safe key's identity. On chain it is one `bytes32`: `PK.seed` in the high 16 bytes, `PK.root` in the low 16. It is the indexed topic of `SafeCreated`. |
| `safe_index` | 4 | decimal number | Which key of the phrase. Never leaves the device except inside a Safe record file (section 5.4), where it is not secret. |
| Safe address | 20 | `0x` and 40 lower-case hex digits in JSON. A reader also accepts mixed case with a correct EIP-55 checksum. The UI shows the EIP-55 mixed-case form. | Where the Safe lives. It commits to the factory, the contract code, `safe_pk`, the owner and every deployment parameter (section 3.3). |
| `SafeRef` | | `(chain_id, Safe address)` | Names one Safe in the app, in records and in every signed message. |

No shorter fingerprint of a Safe key is defined. An implementation MUST NOT match keys by a truncated value. Signature bytes MUST NOT be used as an identifier: SLH-DSA signing is randomized, so one message has many valid signatures. A request is identified by `(chain_id, Safe address, delayed nonce)`.

### 2.7 The signed message

Domain separation uses the context string of FIPS 205, so it is part of the standard algorithm.

```
ctx = "niscoa/safe/v1"                          14 bytes: 6e 69 73 63 6f 61 2f 73 61 66 65 2f 76 31
M   = eight words, exactly 256 bytes           the SafeMessage below
sig = slh_sign( M, ctx, SK )                   FIPS 205 Algorithm 22, hedged: addrnd = 16 fresh random bytes
ok  = slh_verify( M, sig, ctx, PK )            FIPS 205 Algorithm 24
```

`SafeMessage`, the bytes of `M`:

| Offset | Length | Field | Solidity type | Content |
|---|---|---|---|---|
| 0 | 32 | `kind` | `uint256` | one value of the registry in section 2.8 |
| 32 | 32 | `chainId` | `uint256` | `block.chainid`, read when the call runs |
| 64 | 32 | `safe` | `address` | `address(this)` of the Safe |
| 96 | 32 | `nonce` | `uint256` | the Safe's current counter for this kind (section 2.8) |
| 128 | 32 | `token` | `address` | the zero address for the native coin, else the ERC-20 contract |
| 160 | 32 | `amount` | `uint256` | smallest units |
| 192 | 32 | `recipient` | `address` | who is paid, or the successor of a close |
| 224 | 32 | `deadline` | `uint256` | Unix seconds. The Safe refuses the signature in a later block. |

`M` equals Solidity `abi.encode(kind, chainId, safe, nonce, token, amount, recipient, deadline)` of these static types.

`M'`, the bytes that FIPS 205 Algorithm 24 passes to `slh_verify_internal` (272 bytes):

| Offset | Length | Bytes | Meaning |
|---|---|---|---|
| 0 | 1 | `00` | domain byte of pure SLH-DSA |
| 1 | 1 | `0e` | length of ctx, 14 |
| 2 | 14 | `6e 69 73 63 6f 61 2f 73 61 66 65 2f 76 31` | ctx |
| 16 | 256 | | `M` |

Rules

- **The Safe builds `M` itself** from its own chain id, its own address, its stored counter, its stored owner or pending request, and the call arguments. No function accepts `M`, `M'`, a digest, a public key or a verifier address from the caller.
- The length is fixed. Every field is static. There is one encoding of each message.
- `chainId` and `safe` stop replay on another chain, in another Safe and in another deployment. `kind` stops a signature for one action being read as another. `nonce` lets a signature be accepted once. `deadline` limits how long a withheld signature lives.
- The contract bounds `deadline` only against the block that includes the call: `deadline - block.timestamp <= SIG_TTL_MAX`. It cannot know when a signature was made. A signature with a far deadline is refused today and becomes valid once the chain's time comes within `SIG_TTL_MAX` of it. The signer's own clock bounds the deadline at signing time: an honest signer (the wallet worker or the CLI) sets a deadline at most 900 seconds plus the chosen time to live after its own clock, so at most 12 hours 15 minutes after signing (section 5.2).
- A limit that cannot be removed: if Ethereum splits into two chains that keep the same chain id, a signature is valid on both.

### 2.8 Message kinds

This is the complete registry in v1. A Safe MUST NOT build a message with any other `kind`.

| `kind` | Name | `nonce` | `token` | `amount` | `recipient` | `deadline` | Built by |
|---|---|---|---|---|---|---|---|
| 0 | Probe | 0 | zero | 0 | zero | 0 | `check` (read-only) |
| 1 | Withdraw | `instantNonce` | argument | argument, above 0 | the Safe's `OWNER` | argument | `withdraw` |
| 2 | Close | `instantNonce` | zero | 0 | the Safe's `OWNER` | argument | `close` |
| 3 | RequestWithdraw | `delayedNonce` | argument | argument, above 0 | argument | argument | `requestWithdraw` |
| 4 | RequestClose | `delayedNonce` | zero | 0 | argument (the successor) | argument | `requestClose` |
| 5 | Cancel | `delayedNonce` | of the pending request | of the pending request | of the pending request | argument | `cancel` |

- A Safe keeps two counters. `instantNonce` is used by the two kinds that only the owner's wallet can submit. `delayedNonce` is used by the three kinds that anyone can submit. Whoever holds the Safe key without the owner's wallet can move `delayedNonce` only, so they cannot make a signature for the instant path stale. PROTOCOL 4 separates `recovery_nonce` from the account nonce for the same reason.
- The two counters can hold equal values. The `kind` differs, so no message of one path equals a message of the other.
- A Probe signature proves that a key, a signer and the on-chain verifier agree. No state-changing function builds kind 0, so a Probe signature can do nothing.
- A Cancel signature names the request it cancels through the three fields copied from the pending request. It cannot cancel a different request.

### 2.9 Signing and verifying rules

1. Signing is hedged. `addrnd` is 16 fresh bytes from `Entropy`, because `n` is 16 for this parameter set. The 32 bytes that ARCHITECTURE 3.2 states for the other keys are `n` of SLH-DSA-SHA2-256s and ML-DSA's `rnd` (section 11.2). If the generator fails, signing returns an error. There is no deterministic fallback.
2. A signer MUST verify every signature it produced before it releases it, and MUST discard one that does not verify (PROTOCOL 3.5). For a hash-based scheme this also catches a computation fault that could leak a one-time key.
3. There is one typed signing function. It takes a `SafeMessage`, checks the field rules of section 2.8 for its kind, encodes it and signs. No public function signs caller-chosen bytes or a caller-chosen ctx with a Safe key.
4. Lengths are checked before a slice is given to the `slh-dsa` library. `slh_keygen_internal` and `try_sign_with_context` abort when a seed or `addrnd` is not exactly 16 bytes.
5. A verifier accepts a signature of exactly 7,856 bytes and a public key of exactly 32 bytes. Any other length is rejected before any hashing.
6. Secret types are zeroized on drop, have no `Clone`, `Serialize` or `Display`, and print only their type name in `Debug`.

## 3. The contracts

### 3.1 Overview

Three contracts. None has an owner, an administrator, a pause switch, an upgrade path or a fee.

| Contract | Instances | State | Job |
|---|---|---|---|
| `SlhDsaSha2128sVerifier` | one per chain | none | Answers one question: is this an SLH-DSA-SHA2-128s signature of this message under this key. |
| `NiscoaSafeFactory` | one per chain and version | a counter | Creates Safes with CREATE2. |
| `NiscoaSafe` | one per user | two counters, one pending request, a successor | Holds assets. Pays out by the rules below. |

A Safe has two fixed parties, set at creation and never changed:

- `SAFE_KEY`, the 32-byte Safe public key (section 2.4).
- `OWNER`, an Ethereum address. It is the user's existing wallet.

Two ways out

| Path | Needs | Pays whom | When |
|---|---|---|---|
| To the owner's wallet | a transaction sent by `OWNER` **and** a valid Safe-key signature | `OWNER` only | at once |
| To any address | a valid Safe-key signature. Any account may submit it. | the signed recipient | after `DELAY`, unless a Safe-key signature cancels it first |

Why two paths, and why the first one pays only the owner

| Event | Result |
|---|---|
| The owner's wallet key is stolen or forged, by a quantum computer or otherwise | Nothing can leave the Safe. The owner address alone has no power at all. |
| The 24 words are stolen | The thief can only start a delayed request. The owner has `DELAY` to take everything out to the owner's wallet, and the thief cannot block that. This needs the owner to look. |
| The on-chain verifier accepts a forged signature | The same as a stolen phrase: only the delayed path is open to the attacker. |
| The page is hostile and tricks the user into approving a transaction | The instant path can pay only the owner's own wallet. Any other payment waits `DELAY` in public. |
| The owner's wallet key is lost | The delayed path still works with the Safe key alone. |
| The 24 words are lost | The assets stay locked for ever. No recovery exists, by design. |
| The 24 words and the wallet key are both stolen | Total loss, at once. |

There is no instant payment to an arbitrary address. An instant path to any address is the path an attacker takes.

### 3.2 Deployment parameters

These values are constructor arguments of the factory. The factory passes them to every Safe it creates. They are immutable in both.

| Name | Type | Meaning | Bounds checked by the factory's constructor | Value |
|---|---|---|---|---|
| `VERIFIER` | `address` | the verifier contract | has code | set at deployment |
| `DELAY` | `uint64` | seconds between a request and its earliest execution | 3,600 to 31,536,000 | owner decision. Proposed for a pilot: 604,800 (7 days). |
| `EXECUTE_WINDOW` | `uint64` | seconds after `readyAt` during which a request can be executed | 3,600 to 31,536,000 | proposed: 604,800 |
| `SIG_TTL_MAX` | `uint64` | largest accepted distance between a block's time and a signed `deadline` | 60 to 86,400 | 86,400 |
| `NATIVE_CAP` | `uint256` | `receive()` refuses a deposit that would lift the Safe's native balance above it | | owner decision for a pilot |
| `MAX_SAFES` | `uint256` | the factory creates at most this many Safes | | owner decision for a pilot |

Constants in code: `CTX = "niscoa/safe/v1"`, `SIG_LEN = 7856`, the six `kind` values of section 2.8.

- A value outside its bounds makes the constructor revert with `BadParameter`. A `DELAY` of 0 would make the delayed path instant. A very large `EXECUTE_WINDOW` would make `readyAt + EXECUTE_WINDOW` overflow a `uint64`. Every sum of times in the Safe is computed in `uint256`.
- A deployment on a test network MAY use a short `DELAY`, down to 3,600 seconds, so that testers can finish a flow. The app always shows the `DELAY` of the Safe it is looking at.
- On a network that carries value the Rust registry also refuses a `DELAY` below `VALUE_MIN_DELAY_S` (section 5.2). This floor is an owner decision (section 13, item 8). Proposed: 86,400.
- A cap cannot be raised. A higher cap is a new factory, after audit.
- A contract cannot cap ETH that is forced into it or tokens that are sent to it. The caps limit what the app's own deposit path can add. The UI says so with the line "Deposit, limit note" of section 7.3.
- `MAX_SAFES` can be used up by anyone who pays the gas to create Safes. That blocks new Safes from this factory. It harms no existing Safe.

### 3.3 The Safe address

```
args      = abi.encode( safeKey, owner, VERIFIER, DELAY, EXECUTE_WINDOW, SIG_TTL_MAX, NATIVE_CAP )     seven words, 224 bytes
init_hash = Keccak-256( SAFE_CREATION_CODE || args )
address   = last 20 bytes of Keccak-256( 0xff || factory [20] || salt [32] || init_hash [32] )         salt is 32 zero bytes
```

- The address commits to the factory, the Safe's code, the Safe key, the owner and every parameter. A Safe with other keys or other rules has another address.
- Anyone may call `createSafe(safeKey, owner)`. Creating someone else's Safe is harmless: the same inputs give the same contract at the same address.
- The wallet computes the address in Rust from pinned values (section 5.2). It does not take the address from the page or from an RPC answer.
- The verifier and the factory MUST each be deployed with CREATE2 through a deployer contract that nobody holds a key for, so that their addresses commit to their code on every chain. The deployer is the one of EIP-7997 (Deterministic Factory Contract, Last Call), at `0x4e59b44847b379578588920cA78FbF26c0B4956C`. Its input is a 32-byte salt followed by the init code. It returns the new address as exactly 20 bytes, and reverts with empty data on failure. EIP-7997 is scheduled for Glamsterdam in EIP-7773 and says that developer tools use this address as their default deterministic factory [S] https://eips.ethereum.org/EIPS/eip-7997 . The salt is 32 zero bytes. That the same code is at that address on Sepolia and on Ethereum mainnet today is confirmed by reading it, in gate row G12 [U].
- ETH sent to the Safe address on a chain where no deployment is pinned cannot be signed for by the app or the CLI (section 5.2). It can be reached only if the same verifier and factory, with the same parameters, are placed at the same addresses on that chain through the same deployer, and a deployment for that chain is pinned. Otherwise it is lost.
- ETH sent to a Safe address before the Safe exists stays at that address and belongs to the Safe once it is created. The app MUST NOT show a Safe address before the checks of section 5.5 pass.

### 3.4 Storage

The Safe's parties and parameters are immutable values in its code. Its variables are:

| Variable | Type | Initial | Changes |
|---|---|---|---|
| `instantNonce` | `uint64` | 0 | plus 1 for each accepted `withdraw` and `close` |
| `delayedNonce` | `uint64` | 0 | plus 1 for each accepted `requestWithdraw`, `requestClose` and `cancel` |
| `successor` | `address` | zero | set once, when the Safe closes |
| `pendingKind` | `uint8` | 0 | 0 none, 1 withdraw, 2 close |
| `pendingToken` | `address` | zero | written by a withdraw request only |
| `pendingAmount` | `uint256` | 1 | written by a withdraw request only, always above 0 |
| `pendingRecipient` | `address` | zero | written by every request |
| `pendingNonce` | `uint64` | 0 | the value of `delayedNonce` that the request consumed |
| `pendingReadyAt` | `uint64` | 0 | `block.timestamp + DELAY` at the request |
| reentrancy lock | transient | unlocked | held for the length of each state-changing call |

Slots. Under EIP-8037 (section 4.6) a write that turns a zero slot into a non-zero slot costs 97,920 gas of state gas on top of the write itself. So no slot of a Safe is ever zero after its constructor returns. The constructor writes a marker byte `0x01` into the top byte of slots 0 to 3 and the value 1 into slot 4. No later write removes a marker, and no function writes zero into slot 4.

| Slot | Content, from the high bits down | Bits used |
|---|---|---|
| 0 | marker `0x01` [8], `pendingKind` [8], `instantNonce` [64], `delayedNonce` [64], `pendingReadyAt` [64] | 208 |
| 1 | marker `0x01` [8], `successor` [160] | 168 |
| 2 | marker `0x01` [8], `pendingToken` [160] | 168 |
| 3 | marker `0x01` [8], `pendingNonce` [64], `pendingRecipient` [160] | 232 |
| 4 | `pendingAmount` [256] | 256 |

- **Clear** means: set `pendingKind` to 0. Nothing else is written. The other pending fields keep stale values. Every function ignores them while `pendingKind` is 0, and `state()` returns zero for them.
- A close request writes `pendingKind`, `pendingNonce`, `pendingReadyAt` and `pendingRecipient`. It does not write `pendingToken` or `pendingAmount`. While `pendingKind` is 2, every function treats token and amount as the zero address and 0, and `state()` returns them so.
- "The pending request" in this document means these logical values, as `state()` returns them, never the stale stored bytes.
- The reentrancy lock lives in transient storage (EIP-1153, live since the Cancun fork [S]) and is written with TSTORE. It costs no state gas.
- The source declares the fields so that the compiler packs them as in the table, or writes the slots with inline assembly. The prototype checks the layout against the compiler's storage layout output, and a test reads every raw slot after every call (section 10.3).

The factory stores one value: `safeCount`.

No client reads raw storage slots. The getters of section 3.5 are the interface.

### 3.5 Interface

The compiler version is pinned by the prototype. Function selectors follow from the signatures and are frozen in the vector `safe/calldata`.

```solidity
// SPDX-License-Identifier: Apache-2.0

interface ISlhDsaSha2128sVerifier {
    /// FIPS 205 Algorithm 24 (slh_verify), pure SLH-DSA, parameter set SLH-DSA-SHA2-128s.
    /// pk: PK.seed in the high 16 bytes, PK.root in the low 16 bytes.
    /// Returns false for every input that is not a valid signature. Never returns true for a malformed input.
    function verify(bytes32 pk, bytes calldata ctx, bytes calldata m, bytes calldata sig) external view returns (bool);

    /// FIPS 205 Algorithm 20 (slh_verify_internal). For test vectors of the internal interface. A Safe never calls it.
    function verifyInternal(bytes32 pk, bytes calldata m, bytes calldata sig) external view returns (bool);
}

interface INiscoaSafeFactory {
    event SafeCreated(bytes32 indexed safeKey, address indexed owner, address safe);

    error ZeroKey();
    error ZeroOwner();
    error SafeLimitReached();
    error SafeExists();
    error BadParameter();   // constructor only (section 3.2)

    function VERIFIER() external view returns (address);
    function DELAY() external view returns (uint64);
    function EXECUTE_WINDOW() external view returns (uint64);
    function SIG_TTL_MAX() external view returns (uint64);
    function NATIVE_CAP() external view returns (uint256);
    function MAX_SAFES() external view returns (uint256);
    function safeCount() external view returns (uint256);

    /// The address createSafe would give. Pure CREATE2 arithmetic.
    function predict(bytes32 safeKey, address owner) external view returns (address);

    /// Creates the Safe of (safeKey, owner). Not payable. Anyone may call.
    function createSafe(bytes32 safeKey, address owner) external returns (address safe);
}

interface INiscoaSafe {
    event Received(address indexed from, uint256 amount);
    event Withdrawn(uint64 indexed nonce, address indexed token, uint256 amount);
    /// kind is the stored pendingKind: 1 withdraw, 2 close. For a close, token is zero, amount is 0 and recipient is the successor.
    event Requested(uint64 indexed nonce, uint8 kind, address indexed token, uint256 amount,
                    address indexed recipient, uint64 readyAt, uint64 expiresAt);
    /// requestNonce is the pendingNonce of the request that was cancelled.
    event Cancelled(uint64 indexed requestNonce);
    event Executed(uint64 indexed requestNonce, address indexed token, uint256 amount, address indexed recipient);
    event Closed(address indexed successor);
    event Forwarded(address indexed token, uint256 amount);

    error Reentrancy();
    error SafeClosed();
    error NotClosed();
    error NotOwner();
    error DeadlinePassed();
    error DeadlineTooFar();
    error BadNonce(uint64 expected);
    error BadSignatureLength();
    error BadSignature();
    error ZeroAmount();
    error BadRecipient();
    error NotAToken();
    error InsufficientBalance();
    error RequestPending();
    error NoRequest();
    error NotReady(uint64 readyAt);
    error RequestExpired();
    error NativeTransferFailed();
    error TokenTransferFailed();
    error CapExceeded();

    // Parties and parameters. Immutable.
    function SAFE_KEY() external view returns (bytes32);
    function OWNER() external view returns (address);
    function VERIFIER() external view returns (address);
    function DELAY() external view returns (uint64);
    function EXECUTE_WINDOW() external view returns (uint64);
    function SIG_TTL_MAX() external view returns (uint64);
    function NATIVE_CAP() external view returns (uint256);

    /// Everything a client needs in one call. Twelve words, 384 bytes.
    /// With no pending request the seven pending fields are zero. expiresAt = readyAt + EXECUTE_WINDOW.
    function state() external view returns (
        bytes32 safeKey, address owner, uint64 instantNonce, uint64 delayedNonce, address successor,
        uint8 pendingKind, address pendingToken, uint256 pendingAmount, address pendingRecipient,
        uint64 pendingNonce, uint64 readyAt, uint64 expiresAt);

    /// The 256 bytes of section 2.7 that this Safe would build for these fields. Pure encoding, for cross-checks.
    function messageOf(uint256 kind, uint256 nonce_, address token, uint256 amount, address recipient, uint256 deadline)
        external view returns (bytes memory);

    /// True when the Safe is open and sig is a valid Safe-key signature of the Probe message. Read-only. For eth_call.
    function check(bytes calldata sig) external view returns (bool);

    /// Deposit of the native coin by plain transfer.
    receive() external payable;

    /// Instant path. Caller MUST be OWNER. Pays OWNER.
    function withdraw(address token, uint256 amount, uint64 nonce_, uint256 deadline, bytes calldata sig) external;

    /// Instant path. Caller MUST be OWNER. Closes the Safe with successor = OWNER.
    function close(uint64 nonce_, uint256 deadline, bytes calldata sig) external;

    /// Delayed path. Anyone may submit.
    function requestWithdraw(address token, uint256 amount, address recipient, uint64 nonce_, uint256 deadline, bytes calldata sig) external;
    function requestClose(address successor_, uint64 nonce_, uint256 deadline, bytes calldata sig) external;
    function cancel(uint64 nonce_, uint256 deadline, bytes calldata sig) external;

    /// Performs the pending request once it is ready. No signature. Anyone may call.
    function execute() external;

    /// After the Safe is closed: sends amount of one asset to the successor. Anyone may call.
    function forward(address token, uint256 amount) external;
}
```

The Safe has no `fallback` function. A call with an unknown selector, or a plain transfer that carries data, reverts.

The topics and data layouts of the seven events are frozen in the vector `safe/events` (section 11.1). Watchers and the warnings of section 7.4 depend on them.

### 3.6 Function rules

A function runs its checks in the order listed and reverts with the error of the first check that fails. A revert changes no state. "Verify" means: build `M` as section 2.8 says for the kind, call `VERIFIER.verify(SAFE_KEY, CTX, M, sig)` with STATICCALL, and require that the call succeeded and returned exactly one word with the value 1.

Common checks of a signed call, named C1 to C4 below:

- C1. `block.timestamp <= deadline`, else `DeadlinePassed`. `deadline - block.timestamp <= SIG_TTL_MAX`, else `DeadlineTooFar`.
- C2. `nonce_` equals the counter of the call, else `BadNonce` with that counter. The counter is `instantNonce` for `withdraw` and `close`, and `delayedNonce` for `requestWithdraw`, `requestClose` and `cancel`.
- C3. `sig.length == 7856`, else `BadSignatureLength`.
- C4. Verify, else `BadSignature`.

C1 to C3 and every check on arguments and state come before C4, so that a call that cannot succeed fails cheaply.

Gas in C4. A call passes at most all but one 64th of the remaining gas to the callee [S] https://eips.ethereum.org/EIPS/eip-150 . So when a verification runs out of gas, the STATICCALL fails, the Safe keeps the remaining 64th, and C4 reverts with `BadSignature`. A signed call whose gas limit is too low for its verification therefore fails with `BadSignature`, not with empty revert data. Check 10 of section 5.5 tells the two causes apart.

`withdraw(token, amount, nonce_, deadline, sig)`

1. The lock is free, else `Reentrancy`. Take it.
2. `successor` is zero, else `SafeClosed`.
3. `msg.sender == OWNER`, else `NotOwner`.
4. C1, C2, C3.
5. `amount > 0`, else `ZeroAmount`.
6. Native coin: `amount <= address(this).balance`, else `InsufficientBalance`. Token: the token address has code, else `NotAToken`.
7. C4 with kind 1 and `recipient = OWNER`.
8. `instantNonce = instantNonce + 1`.
9. Pay `amount` of the asset to `OWNER` (section 3.8), else `NativeTransferFailed` or `TokenTransferFailed`.
10. Emit `Withdrawn`. Release the lock.

`close(nonce_, deadline, sig)`

1. Lock. 2. Not closed. 3. `msg.sender == OWNER`. 4. C1, C2, C3. 5. C4 with kind 2 and `recipient = OWNER`.
6. `instantNonce = instantNonce + 1`. Clear the pending request. `successor = OWNER`.
7. Emit `Closed(OWNER)`. Release the lock.

`requestWithdraw(token, amount, recipient, nonce_, deadline, sig)`

1. Lock. 2. Not closed. 3. C1, C2, C3.
4. No live request exists (state None or Expired, section 3.7), else `RequestPending`.
5. `amount > 0`, else `ZeroAmount`. `recipient` is neither zero nor this Safe, else `BadRecipient`. For a token: the address has code, else `NotAToken`.
6. C4 with kind 3.
7. Store the request: `pendingKind = 1`, `pendingToken`, `pendingAmount`, `pendingRecipient`, `pendingNonce = delayedNonce`, `pendingReadyAt = block.timestamp + DELAY`. Then `delayedNonce = delayedNonce + 1`.
8. Emit `Requested` with kind 1. Release the lock.

`requestClose(successor_, nonce_, deadline, sig)`: as `requestWithdraw`, with `successor_` checked like a recipient and C4 with kind 4. Step 7 stores `pendingKind = 2`, `pendingRecipient = successor_`, `pendingNonce` and `pendingReadyAt`, and leaves `pendingToken` and `pendingAmount` unwritten (section 3.4). Step 8 emits `Requested` with kind 2, token zero and amount 0.

`cancel(nonce_, deadline, sig)`

1. Lock. 2. Not closed. 3. C1, C2, C3.
4. A live request exists (state Waiting or Ready), else `NoRequest`.
5. C4 with kind 5 and the token, amount and recipient of the pending request (section 3.4).
6. Copy `pendingNonce` to memory. Clear the request. `delayedNonce = delayedNonce + 1`.
7. Emit `Cancelled` with the copied nonce. Release the lock.

`execute()`

1. Lock. 2. Not closed.
3. `pendingKind != 0`, else `NoRequest`.
4. `block.timestamp >= pendingReadyAt`, else `NotReady(pendingReadyAt)`.
5. `block.timestamp <= pendingReadyAt + EXECUTE_WINDOW`, computed in `uint256`, else `RequestExpired`.
6. Copy the pending request to memory and clear it in storage.
7. Kind 2: `successor = recipient`. Emit `Closed(recipient)`.
8. Kind 1: for the native coin `amount <= address(this).balance`, else `InsufficientBalance`. Pay the recipient. Emit `Executed`.
9. Release the lock.

A payment that fails reverts the whole call, so the request stays pending and can be tried again, cancelled, or left to expire.

`forward(token, amount)`

1. Lock. 2. `successor` is not zero, else `NotClosed`.
3. `amount > 0`, else `ZeroAmount`.
4. Native coin: `amount <= address(this).balance`, else `InsufficientBalance`. Token: the token address has code, else `NotAToken`. The token's own transfer enforces its balance.
5. Pay `amount` of the asset to `successor` (section 3.8), else `NativeTransferFailed` or `TokenTransferFailed`. Emit `Forwarded`. Release the lock.

`forward` takes an amount so that no state of the closed Safe can block it. A successor that accepts only part, such as a Safe near its cap, receives the rest in later calls. Anyone may call it, and it pays only `successor`.

`receive()`

1. `address(this).balance <= NATIVE_CAP` (the balance already includes the deposit), else `CapExceeded`.
2. Emit `Received(msg.sender, msg.value)`.

`receive()` reads no storage and takes no lock. It accepts deposits in every state, also after closing. After closing, `forward` moves them to the successor. The app never offers a closed Safe for deposit (section 5.6.2).

`check(sig)`: returns false when the Safe is closed or `sig.length != 7856`. Otherwise returns the verifier's answer for the Probe message. It never reverts for a wrong signature.

Factory, `createSafe(safeKey, owner)`

1. `safeKey != 0`, else `ZeroKey`. 2. `owner != address(0)`, else `ZeroOwner`. 3. `safeCount < MAX_SAFES`, else `SafeLimitReached`.
4. `safeCount = safeCount + 1`. Create the Safe with CREATE2 and the arguments of section 3.3. If creation fails, `SafeExists`.
5. Emit `SafeCreated`.

The factory's constructor requires that `VERIFIER` has code and that `DELAY`, `EXECUTE_WINDOW` and `SIG_TTL_MAX` are within the bounds of section 3.2, else `BadParameter`. The Safe's constructor writes the slot markers of section 3.4 and nothing else.

### 3.7 State machines

The Safe

| State | Meaning | Leaves by |
|---|---|---|
| Open | `successor` is zero | `close` by the owner with a signature, or `execute` of a close request |
| Closed | `successor` is set | never. Final. |

In the Closed state the Safe key has no power. `withdraw`, `close`, `requestWithdraw`, `requestClose`, `cancel` and `execute` revert with `SafeClosed`. `check` returns false. Only `forward` and `receive` work.

The pending request (one slot per Safe)

| State | Condition | `request*` | `cancel` | `execute` |
|---|---|---|---|---|
| None | `pendingKind == 0` | stores a request, state becomes Waiting | `NoRequest` | `NoRequest` |
| Waiting | `now < readyAt` | `RequestPending` | clears, state becomes None | `NotReady` |
| Ready | `readyAt <= now <= readyAt + EXECUTE_WINDOW` | `RequestPending` | clears, state becomes None | performs, state becomes None |
| Expired | `now > readyAt + EXECUTE_WINDOW` | overwrites, state becomes Waiting | `NoRequest` | `RequestExpired` |

- `now` is `block.timestamp`.
- At `now == readyAt` both `cancel` and `execute` are allowed. Whichever is included first wins. Both orders at the edge are tested.
- A request does not reserve its amount. `withdraw` by the owner works while a request is pending and can leave less than the request needs. `execute` then reverts with `InsufficientBalance` until the balance is enough or the request expires.
- `close` by the owner clears a pending request.

### 3.8 Flows

Create. A wallet calls `factory.createSafe(safeKey, owner)`. The caller pays the gas. It is the user's own wallet, never an account of Niscoa.

Deposit, native coin. A plain transfer to the Safe address from any account. No function call, no data. `receive()` checks the cap and logs the deposit.

Deposit, token. A plain ERC-20 `transfer(safe, amount)` from any account. The Safe is not called and keeps no record. Its token balance is whatever the token contract says. The Safe never asks for an approval and never calls `transferFrom`.

Take out to the owner's wallet (both assets).

```
wallet worker                    page                         owner's wallet            Safe
     | signs Withdraw (kind 1)     |                               |                      |
     |---------------------------->| eth_sendTransaction ---------->| withdraw(...) ------->| checks, verify, instantNonce + 1
     |                             |                               |                      | pays OWNER
```

Send to another address (both assets).

```
sign RequestWithdraw (kind 3)  ->  any account submits requestWithdraw  ->  Requested event, readyAt = now + DELAY
        ... DELAY passes, anyone can watch, the Safe key can cancel ...
any account calls execute()    ->  the Safe pays the signed recipient   ->  Executed event
```

Payment rules

- Native coin: a call to the recipient with the value and all remaining gas. Return data is not copied. A failed call is `NativeTransferFailed`.
- Token: a call of `transfer(address,uint256)` (selector `0xa9059cbb`) on the token. It succeeds when the call succeeds and the return data is either empty or at least one word whose first word is 1. Anything else is `TokenTransferFailed`. At most one word of return data is copied.
- One asset per call. There is no batch and no loop over assets.

Move to a new Safe. To change the Safe key, the owner, the delay or the contract version, the user creates a new Safe and empties the old one:

- with both keys: `withdraw` to the owner's wallet, then a plain transfer to the new Safe, then `close`.
- with the Safe key alone: `requestWithdraw` to the new Safe of an amount that fits under the new Safe's cap, wait, `execute`. Repeat while more remains and the new Safe has room. Then `requestClose(new Safe)`, wait, `execute`. Then `forward` what is left, in amounts the new Safe accepts.

The balance moves before the close, so that it stays under the old Safe's rules, and can still be cancelled, until it has arrived. The close then covers only what is left and what arrives later.

After closing, anything that still arrives at the old address can be forwarded to the successor by anyone, in amounts the successor accepts. The old key can no longer do anything, so a later break of the old key gains nothing.

Choice of successor. A closed Safe pays only its successor, and the Safe key cannot change it. A successor that never accepts a payment locks what is left for ever. So before any close, the app and the CLI check the successor (`check_successor`, section 5.2). They refuse a successor that is a closed Safe or a Safe with a live close request. They refuse a successor that has code and is not a Safe of a pinned deployment, unless a simulated plain transfer to it succeeds. A close signed by other software is not checked.

### 3.9 Awkward tokens

The Safe keeps no ledger. It never stores a token balance. A token that misbehaves can affect only the Safe that holds it and only the request that names it.

| Token behaviour | What the Safe does | What the user gets |
|---|---|---|
| No return value on `transfer` | Accepts empty return data when the call succeeded. | Works. |
| Returns `false` instead of reverting | `TokenTransferFailed`. | The request stays pending. |
| Fee on transfer | Sends the signed amount. | The recipient receives less. The UI says so for a listed token. |
| Rebasing balance | Never stores a balance. `forward` sends the amount it is given. | A request or a forward above the current balance fails in the token. A smaller amount can be tried. |
| Blocklist | Nothing. | If the issuer blocks the Safe or the recipient, the transfer fails for as long as the block lasts. |
| Pausable | Nothing. | Transfers fail while paused. |
| Upgradable | Nothing. | The issuer can change the token's rules at any time. |
| Reverts on a zero amount | The Safe refuses a zero amount itself. | |
| Reverts above `uint96` | Passes the amount through. | The transfer fails in the token. |
| `amount == 2^256 - 1` means the whole balance | Passes the amount through. | The token's own rule applies. The app and the CLI never build that amount. |
| Reentrant callbacks (ERC-777 style) | State is final before any transfer. The lock blocks every state-changing entry. | Works or reverts. No double payment. |
| Not a contract | `NotAToken` at request time. | |
| ERC-721, ERC-1155 and anything that is not ERC-20 | No function moves them. | Lost if sent to a Safe. The UI says so. |

Each listed behaviour has a mock token and a test (section 10.3). A stablecoin in a Safe stays under its issuer's keys, which are ordinary elliptic-curve keys.

The app offers the native coin only. An ERC-20 token sent to a Safe by mistake is taken out with the CLI (`--token`, section 5.9), which applies the checks of this section before it signs.

### 3.10 Who submits and who pays gas

- A contract cannot start a transaction. Some ordinary account must send it and pay the gas.
- `withdraw` and `close` are sent by `OWNER`, who pays.
- `requestWithdraw`, `requestClose`, `cancel`, `execute` and `forward` can be sent by any account. That account pays. The Safe checks the signature, never the sender.
- Whoever submits cannot change a signed field. The worst a submitter can do is not send, or send late. The deadline bounds late. The user can always send the same bytes from another account.
- There is no relayer service and no fee field in v1. Niscoa runs nothing.
- If ordinary accounts are ever frozen by an emergency fork, the delayed path still works as long as any kind of account can send a transaction [E].
- The gas-paying account is linked to the Safe on the public chain. Its own balance is the most that a thief of that account can take.

### 3.11 Immutability

The three contracts are immutable. They contain no `delegatecall`, no `callcode`, no `selfdestruct`, no proxy, no initializer, no owner and no privileged role. A Safe is complete when its constructor returns.

- A fault cannot be patched. Users move to a new version themselves (section 3.8). Funds can be lost before they move.
- One algorithm per deployment. A new algorithm is a new verifier, a new factory and new Safes.
- The Safe passes all remaining gas to the verifier and fixes no gas amount in code. A fork that changes gas prices changes the cost of a withdrawal. It does not lock a Safe while the cost stays under the chain's limit per transaction. A verification that runs out of gas gives `BadSignature` (section 3.6, gas in C4).

### 3.12 Invariants

Every invariant has at least one test. I1 to I12 and I21 are also fuzzed as invariants (section 10.3, gate row G14).

| Id | Invariant |
|---|---|
| I1 | An asset leaves a Safe only (a) in `withdraw`, to `OWNER`, called by `OWNER`, with a valid signature of exactly that asset, amount, nonce, chain and Safe, (b) in `execute`, to the recipient of a request that was accepted with a valid signature at least `DELAY` earlier and was neither cancelled nor expired, (c) in `forward`, to `successor`, after closing. |
| I2 | `OWNER` without a valid Safe-key signature can change no state and move no asset. |
| I3 | The Safe key without `OWNER` can move no asset sooner than `DELAY` after a public `Requested` event. |
| I4 | `instantNonce` rises by exactly 1 in each accepted `withdraw` and `close`. `delayedNonce` rises by exactly 1 in each accepted `requestWithdraw`, `requestClose` and `cancel`. Neither changes otherwise. Neither falls. A call that `OWNER` did not send never changes `instantNonce`. |
| I5 | A signature is accepted at most once by one Safe on one chain. |
| I6 | A call that reverts changes no state. |
| I7 | At most one request is pending. |
| I8 | `execute` never runs before `readyAt`, after `readyAt + EXECUTE_WINDOW`, twice for one request, or for a cancelled request. |
| I9 | `successor` changes at most once, from zero to a non-zero address that is `OWNER` or the recipient of an executed close request. |
| I10 | After closing, the Safe key has no power: every signed function reverts and `check` returns false. |
| I11 | `SAFE_KEY`, `OWNER`, `VERIFIER`, `DELAY`, `EXECUTE_WINDOW`, `SIG_TTL_MAX` and `NATIVE_CAP` never change. |
| I12 | `receive()` reverts when the native balance after the deposit exceeds `NATIVE_CAP`. |
| I13 | `M` is built by the Safe from its own chain id, address, nonce and stored values, and the call arguments. No function accepts a message, a digest, a key or a verifier address. |
| I14 | The verifier is called with STATICCALL only. Verification comes before every state change. Every state change comes before every external payment. |
| I15 | The lock makes every state-changing function non-reentrant. |
| I16 | No function loops over assets or over any set that can grow. |
| I17 | No `delegatecall`, `callcode`, `selfdestruct`, upgrade, owner, pause or fee exists in any of the three contracts. |
| I18 | The verifier has no storage, calls nothing but precompile `0x02`, gives the same answer for the same input, and never returns true for a malformed input. |
| I19 | The factory deploys only `NiscoaSafe` code, at the address of section 3.3, at most `MAX_SAFES` times, and has no other function that changes state. |
| I20 | The Safe never calls `approve` or `transferFrom` and never holds an allowance. |
| I21 | Liveness after closing. For every asset and every amount `a` with `0 < a` and `a` at most the closed Safe's balance of that asset, `forward(asset, a)` succeeds whenever the successor accepts a plain payment of `a` and, for a token, the token transfers `a`. No state of the closed Safe, and no amount forced into it, can make such a call revert. So any positive balance can reach the successor in amounts the successor accepts. |
| I22 | After the Safe's constructor returns, no storage slot of the Safe holds zero (section 3.4). |

### 3.13 The verifier

One contract, written fresh from the text of FIPS 205 in Solidity with inline assembly or in Yul. Its internal functions map one to one to the standard's algorithms, so that each can be compared with a reference.

| Internal function | FIPS 205 | Work | Hash calls |
|---|---|---|---|
| `verify` | Algorithm 24 | checks lengths, forms `M' = 0x00 \|\| len(ctx) \|\| ctx \|\| M` | |
| `verifyInternal` | Algorithm 20 | splits the signature, computes the digest, runs FORS then the hypertree | |
| `hMsg` | section 11.2.1 | 30-byte digest | 2 |
| `base2b` | Algorithm 4 | bytes to base-2^b digits | |
| `forsPkFromSig` | Algorithm 17 | 14 trees: one `F` for the leaf, 12 `H` up the tree. Then `T_14` over the roots. | 14 `F`, 168 `H`, 1 `T` |
| `htVerify` | Algorithm 13 | 7 layers. Compares the last root with `PK.root`. | |
| `xmssPkFromSig` | Algorithm 11 | WOTS+ public key, then 9 `H` up the tree | 63 `H` in all |
| `wotsPkFromSig` | Algorithm 8 | 35 chains, then `T_35` | 7 `T` in all |
| `chain` | Algorithm 5 | `F` repeated 15 minus digit times | 1,870 `F` expected, 3,570 at most, in all |

Totals per verification: 2,125 hash calls expected, 3,825 at most [E, exact arithmetic]. Counted on 24 real signatures: mean 2,124, range 1,995 to 2,250 [M].

Signature layout (7,856 bytes)

| Part | Offset | Length | Content |
|---|---|---|---|
| `R` | 0 | 16 | randomizer |
| `SIG_FORS` | 16 | 2,912 | 14 trees of 208 bytes: secret value `[16]`, then 12 authentication nodes `[16]` |
| `SIG_HT` | 2,928 | 4,928 | 7 layers of 704 bytes: 35 WOTS+ chain values `[16]`, then 9 authentication nodes `[16]` |

Digest layout (30 bytes)

| Bytes | Use |
|---|---|
| 0 to 20 | `md`: 14 FORS indices of 12 bits each |
| 21 to 27 | `idx_tree`: big-endian integer, reduced modulo 2^54 |
| 28 to 29 | `idx_leaf`: big-endian integer, reduced modulo 2^9 |

Compressed address `ADRS_c` (22 bytes)

| Offset | Length | Field |
|---|---|---|
| 0 | 1 | layer |
| 1 | 8 | tree |
| 9 | 1 | type: 0 WOTS_HASH, 1 WOTS_PK, 2 TREE, 3 FORS_TREE, 4 FORS_ROOTS |
| 10 | 4 | key pair |
| 14 | 4 | chain index, or tree height |
| 18 | 4 | hash index, or tree index |

Rules

- No storage, no constructor argument, no owner. The only external call is STATICCALL to precompile `0x02`.
- `verify` returns false, and does not revert, when `sig.length != 7856` or `ctx.length > 255`. `m` MAY have any length.
- A precompile call that fails or returns other than 32 bytes MUST revert. It MUST NOT be read as a hash value.
- The last step compares exactly 16 bytes of the computed root with `PK.root`.
- The verifier handles public data only. Constant time is not required.
- One memory buffer holds `PK.seed || 0^48 || ADRS_c || data`. The first 64 bytes are written once.
- The MIT-licensed SPHINCS- SHA2 verifier (https://github.com/nconsigny/SPHINCS-) is the closest public code. It uses the same hash layout for another parameter set (the draft SLH-DSA-SHA2-128-24) and costs about 142,000 gas [P]. It is unaudited research code. It is a comparison for structure and for cost per hash call. It is not copied. No Solidity or Yul verifier for a FIPS 205 Table 2 set was found [U, a negative search result].

### 3.14 How the verifier is tested

Three references: the Rust crate `slh-dsa` 0.2.0, the Rust crate `fips205` 0.5.0, and the official NIST vectors. Any disagreement between any two of them and the contract stops the work.

| Test | Content | Pass |
|---|---|---|
| Official vectors, verification | NIST ACVP `SLH-DSA-sigVer-FIPS205`, every test case of parameter set SLH-DSA-SHA2-128s for the pure external interface (through `verify`) and the internal interface (through `verifyInternal`). Pre-hash cases are out of scope, are counted and are listed as skipped. [S] https://github.com/usnistgov/ACVP-Server/tree/master/gen-val/json-files | The contract, `slh-dsa` and `fips205` each give the expected result for every case, acceptances and rejections alike. |
| Official vectors, signing | NIST ACVP `SLH-DSA-sigGen-FIPS205`, the same parameter set and interfaces. | Both Rust signers reproduce every deterministic case. The contract accepts every expected signature. |
| Differential, valid | At least 100,000 signatures made by the Rust signer with random keys, random contexts and random messages. A fixed share are `SafeMessage`s under `niscoa/safe/v1`. | The contract accepts all. `fips205` accepts all. |
| Differential, invalid | At least 100,000 inputs: a flipped bit in each part of the signature (`R`, a FORS secret value, a FORS node, a WOTS+ chain value of each layer, an XMSS node of each layer), length 7,855 and 7,857, a trailing byte, a wrong ctx, a wrong key, a wrong message, two layers swapped, parts taken from two valid signatures. | The contract's answer equals the answer of both Rust implementations for every input. |
| Sub-functions | A test harness contract exposes `hMsg`, `forsPkFromSig`, `wotsPkFromSig`, `xmssPkFromSig` and `htVerify`. Each is compared with a reference written from the FIPS 205 text. | Equal outputs for random inputs. |
| Worst case | `wotsPkFromSig` with a message whose digits are all zero, which forces 510 `F` calls in a layer. A whole verification built from such layers in the harness. | Correct output. Gas recorded as the theoretical maximum (section 8). |
| Encoding | `messageOf` against the Rust `SafeMessage::encode` for at least 10,000 random field sets and for the frozen vector `safe/message`. | Byte-equal. |
| Gas | Mean, 99th percentile and maximum over the valid set, under Osaka rules and under Amsterdam rules. | Recorded. Thresholds in section 8. |

The same tests run in two places: in `cargo test` through a Rust EVM that loads the compiled bytecode (section 10.2), and in the contract test suite on a local chain.

## 4. Cost and chains

Every gas figure in this section is an **estimate until measured**. No contract has been built. The prototype of section 8 replaces each figure.

### 4.1 Price of one hash call

The SHA-256 precompile costs 60 gas plus 12 per 32-byte word. Calling it costs 100 gas more (warm access). [S]

| Call | Input bytes | Words | Precompile | With the call |
|---|---|---|---|---|
| `F` | 64 + 22 + 16 = 102 | 4 | 108 | 208 |
| `H` | 64 + 22 + 32 = 118 | 4 | 108 | 208 |
| `T_35` | 64 + 22 + 560 = 646 | 21 | 312 | 412 |
| `T_14` | 64 + 22 + 224 = 310 | 10 | 180 | 280 |
| `H_msg`, inner hash | 48 + 272 = 320 | 10 | 180 | 280 |
| `H_msg`, MGF1 block | 68 | 3 | 96 | 196 |

The inner hash input is `R [16] || PK.seed [16] || PK.root [16] || M' [272]`, with the 272-byte `M'` of section 2.7.

### 4.2 One verification

Expected calls: 1,884 `F`, 231 `H`, 7 `T_35`, 1 `T_14`, 2 for `H_msg`. Together 2,125. Theoretical maximum: 3,584 `F`, so 3,825 calls. The maximum needs every WOTS+ message digit to be zero. The digits are hash outputs, so real signatures stay near the mean, but a gas limit must cover the maximum.

Gas that no implementation can avoid:

```
2,115 x 208  +  7 x 412  +  280  +  280  +  196  =  443,560 gas
```

Counted on 24 real signatures: mean 443,300, range 416,520 to 469,560 [M].

Each call also costs memory writes, a loop and truncation. Three models for that overhead:

| Model | Expected | Theoretical maximum |
|---|---|---|
| 443,560 plus 100 gas per call plus 36,118 fixed | 692,000 | 1,216,000 |
| 322 gas per call plus 111,315 fixed, the all-in cost of a published LMS verifier [P] https://arxiv.org/abs/2611.08108 | 796,000 | 1,343,000 |
| 381 gas per call plus 36,118 fixed, from the SPHINCS- SHA2 verifier: (142,000 - 36,118) / 278 calls [P for 142,000 and 36,118, E for the division] | 846,000 | 1,493,000 |

### 4.3 Rule sets and one withdrawal to the owner's wallet

Two rule sets apply. **Osaka** rules run on Ethereum mainnet today. **Amsterdam** rules are those of the Glamsterdam fork (EIP-7773), active on Sepolia since 6 October 2026, with no mainnet date set [S] https://eips.ethereum.org/EIPS/eip-7773 . The Amsterdam figures below take these EIPs, all in Last Call and all scheduled in EIP-7773 [S]:

- EIP-2780: base cost of a transaction 12,000 plus 3,000 for the called account, 15,000 in all.
- EIP-8038: `STORAGE_WRITE` 2,800 to 10,000, `COLD_ACCOUNT_ACCESS` 2,600 to 3,000. A cold write to a slot that is not zero costs 12,100 (2,100 + 10,000) against 5,000 under Osaka.
- EIP-8037: state gas. Cost per state byte (CPSB) 1,530. A new storage slot costs 64 x 1,530 = 97,920 state gas on top of its execution gas. A new account costs 120 x 1,530 = 183,600. Deployed code costs 1,530 per byte, against 200 under Osaka. A CREATE or CREATE2 to an empty address costs (120 + code length) x 1,530. State gas counts in `tx.gas` and is paid at the same price. The cap of EIP-7825 applies to execution gas only. https://eips.ethereum.org/EIPS/eip-8037
- EIP-7976: calldata floor of 64 gas per byte.

That Sepolia runs these EIPs with these values is confirmed by measuring on Sepolia in G6 [U].

The constructor writes every slot of a Safe once (section 3.4). So no call after creation turns a zero slot into a non-zero slot, and no call pays the 97,920 of EIP-8037 for storage. A payment to an address that has never been used pays for a new account.

| Part | Osaka | Amsterdam |
|---|---|---|
| Base cost of a transaction | 21,000 | 15,000 |
| Signature as calldata: 7,856 bytes, about 31 of them zero, at 16 and 4 gas | 125,300 | 125,300 |
| Other arguments | about 2,600 | about 2,600 |
| Verification (section 4.2), expected | 692,000 to 846,000 | 692,000 to 846,000 |
| The Safe's own work without storage writes and payment: checks, cold reads, the call to the verifier, the event | 20,000 to 40,000 | 20,000 to 40,000 |
| One write to slot 0, which is not zero | 5,000 | 12,100 |
| Payment of the native coin to `OWNER`, an account that exists | about 11,600 | about 12,000 |
| **Total, expected** | **about 0.88 to 1.05 million** | **about 0.88 to 1.05 million** |
| Total, theoretical maximum (verification 1,216,000 to 1,493,000) | about 1.40 to 1.70 million | about 1.40 to 1.70 million |

Planning figure: 1.0 million gas.

- The calldata floor does not bind: about 320,000 under Osaka (EIP-7623) and about 525,000 under Amsterdam (EIP-7976). Both are below the real cost.
- For every signed call the Amsterdam rules change the total by at most about 2.5 percent [E], because no signed call creates a slot. They multiply the cost of creating a Safe by about seven (section 4.4).
- A call at its gas limit (section 4.4) is about 3 percent of a 60,000,000-gas block and far below the cap of 16,777,216 gas of execution per transaction [S].

### 4.4 Every call

Signed calls share the parts of section 4.3: base cost, calldata, verification and 20,000 to 40,000 of own work. They differ in their writes to slots that are not zero (section 3.4) and their payment.

| Call | Writes | Payment | Expected, Osaka | Expected, Amsterdam | Maximum, Amsterdam | Gas limit until measured |
|---|---|---|---|---|---|---|
| `withdraw`, native coin | slot 0 | to `OWNER` | 0.88 to 1.05 million | 0.88 to 1.05 million | 1,700,000 | 1,870,000 |
| `close` | slots 0, 1 | none | 0.87 to 1.04 million | 0.88 to 1.05 million | 1,700,100 | 1,880,000 |
| `requestWithdraw` | slots 0, 2, 3, 4 | none | 0.88 to 1.05 million | 0.90 to 1.08 million | 1,724,300 | 1,900,000 |
| `requestClose` | slots 0, 3 | none | 0.87 to 1.04 million | 0.88 to 1.05 million | 1,700,100 | 1,880,000 |
| `cancel` | slot 0 | none | 0.87 to 1.04 million | 0.87 to 1.04 million | 1,688,000 | 1,860,000 |
| `withdraw`, token (CLI only) | slot 0 | token transfer | the native figure, with the token's own work in place of the native payment | | | the native limit plus 250,000 |

- A gas limit is the Amsterdam maximum plus 10 percent, rounded up to a multiple of 10,000. These are the values of `GasLimits` (section 5.2) until G6 measures each call. Unused gas is not charged. A call that runs out of gas still costs its whole fee, so check 10 of section 5.5 simulates at exactly this limit.
- The token margin of 250,000 is about twice the cost of an ERC-20 transfer that creates the recipient's balance slot under Amsterdam rules: a cold account, two writes and one new slot [E]. G6 measures it with a mock token.

Calls without a signature. The wallet estimates their gas limit.

| Call | Osaka | Amsterdam |
|---|---|---|
| `execute` of a native withdrawal or of a close | about 50,000 | about 50,000 |
| `execute` or `forward` to an account that has never been used | 25,000 more | 183,600 more |
| `execute` of a token withdrawal | about 50,000 plus the token's own work | the same |
| `forward` of the native coin | about 40,000 | about 35,000 |
| deposit, a plain transfer with one cap check and one event | about 25,000 | not estimated. How EIP-2780 prices a transfer of value was not read [U]. |
| `check` by `eth_call` | free. It runs one verification inside the RPC endpoint. | free |
| `createSafe`, for a Safe runtime of 5,000 to 8,000 bytes | about 1.2 to 1.8 million | about 8.5 to 13 million |
| deploying the verifier and the factory once, for runtimes of 3,000 to 8,000 bytes and 7,000 to 10,000 bytes | about 2.3 to 4.0 million | about 16 to 28 million |

How `createSafe` is estimated. No Safe has been built, so its runtime size is an assumption [E]. Under Amsterdam rules: (120 + runtime bytes) x 1,530 for the new account and its code, plus about 620,000 for everything else [E]: base cost, the `safeCount` write, the CREATE2 work, and the five slots of section 3.4 at 12,100 plus 97,920 each. For 5,000 bytes that is 7,833,600 plus 620,000. For 8,000 bytes it is 12,423,600 plus 620,000. Under Osaka rules the code costs 200 gas per byte and each new slot 22,100.

How the deployment is estimated. The factory carries the Safe's creation code, so its runtime is larger than the Safe's. Each of the two contracts costs (120 + runtime bytes) x 1,530 under Amsterdam rules, plus its init code as calldata through the deployer of EIP-7997 [E].

The gate turns these estimates into ceilings. G6 holds `createSafe` and the deployment under ceilings that the owner approves, and G7 derives from the `createSafe` ceiling a ceiling on the Safe's runtime size (section 8.2). Whether each Safe is its own contract at this price is owner decision 15 (section 13).

Sending to another address costs two transactions: one request with a verification and one `execute` without.

### 4.5 In money

Readings of 6 December 2026, 04:08 to 04:29 UTC [M]: ETH at 1,395 US dollars. Mainnet base fee: last hour 0.16 gwei, 7-day average 2.84, 30-day average 0.86, 7-day maximum 367.5. Fees moved by a factor of more than 1,000 inside one week.

Every figure below is base fee times gas. Each transaction also pays a priority fee to the block's proposer. The readings hold no priority fee, so the figures leave it out. This understates the quiet-hour row most: a tip of 0.1 gwei adds about 60 percent to it (section 12, item 21).

| Where | Base fee | One withdrawal, 1.0 million gas [E] | `createSafe`, Osaka, 1.2 to 1.8 million [E] | `createSafe`, Amsterdam, 8.5 to 13 million [E] |
|---|---|---|---|---|
| Ethereum, quiet hour | 0.16 gwei | 0.22 dollars | 0.27 to 0.40 dollars | 1.90 to 2.90 dollars |
| Ethereum, 30-day average | 0.86 gwei | 1.20 dollars | 1.44 to 2.16 dollars | 10.20 to 15.60 dollars |
| Ethereum, 7-day average | 2.84 gwei | 3.95 dollars | 4.75 to 7.13 dollars | 33.68 to 51.50 dollars |
| Ethereum, busy | 30 gwei | 42 dollars | 50 to 75 dollars | 356 to 544 dollars |
| Ethereum, the week's peak | 367 gwei | 513 dollars | 614 to 922 dollars | 4,352 to 6,656 dollars |
| Base, OP Mainnet, Arbitrum One | single readings at a quiet hour | about 0.009, 0.002 and 0.03 dollars | not estimated | not estimated |

Deploying the verifier and the factory once, paid by the owner [E]: under Amsterdam rules, 16 to 28 million gas, about 19 to 34 dollars at the 30-day average, 63 to 111 dollars at the 7-day average and 670 to 1,172 dollars at 30 gwei. Under Osaka rules, 2.3 to 4.0 million gas, about 9 to 16 dollars at the 7-day average. On a test network the gas has no value.

The app MUST NOT quote any of these numbers to a user. It shows the fee that the user's wallet computes at that moment.

### 4.6 What can move the cost

| Change | Status | Effect |
|---|---|---|
| Glamsterdam: EIP-2780, EIP-7976, EIP-8038 and EIP-8037 as in section 4.3 | scheduled in EIP-7773, active on Sepolia since 6 October 2026. Mainnet date not set [U]. | at most about 2.5 percent on a signed call. About seven times on `createSafe` and on the deployment. 183,600 more for a payment to a new account [E]. |
| EIP-7997, the deterministic factory at `0x4e59b44847b379578588920cA78FbF26c0B4956C` | scheduled in EIP-7773, Last Call | the keyless deployer of section 3.3 |
| A higher SHA-256 precompile price, as EIP-7667 once proposed (times 5) | Stagnant | the cost of a signed call would roughly double [E] |
| A SHA-256-friendly or post-quantum precompile | none proposed for SLH-DSA [S] | none |
| A lower cap per transaction | none proposed | a Safe locks only if a verification no longer fits |

### 4.7 Chains

| Order | Chain | Chain id | Why |
|---|---|---|---|
| 1 | A local chain (anvil from Foundry) | 31337 | No network, no funds, time and balances under test control. |
| 2 | Sepolia | 11155111 | The recommended test network for applications [S] https://ethereum.org/developers/docs/networks/ . It already runs the Glamsterdam rules, so the measurements cover the next fork. Test coins have no value. |
| 3 | Ethereum mainnet | 1 | Fewest extra trust assumptions. **Only by the owner, only after an audit** (section 9). |

Not first

| Chain | Reason |
|---|---|
| Base, OP Mainnet, Arbitrum One | A withdrawal costs cents, but the rollup's upgrade keys, sequencer, proof system and bridge then sit under the Safe, and those keys are ordinary multi-signatures. An owner decision for later. |
| Arbitrum Stylus | Would run the Rust verifier on chain and could carry a category 5 set. New Stylus activations are reported paused since 2 October 2026 [U]. |
| Holesky, Hoodi | Holesky is deprecated. Hoodi is for validators. [S] |
| Solana, Bitcoin | Section 1.2. |

## 5. Rust interfaces, web interfaces and the web flow

### 5.1 `niscoa-crypto` additions

The crate that owns exact bytes owns the Safe key and the signed message.

```rust
pub struct SafePublicKey(/* 32 bytes: PK.seed [16] || PK.root [16] */);
pub struct SafeSignature(/* 7856 bytes, heap-backed */);
// Both: pub const LEN: usize; from_bytes(&[u8]) -> Result<Self, CryptoError> (length check only);
// as_bytes(&self) -> &[u8]; Clone, PartialEq, Eq; serde as lower-case hex.

pub struct SafeSecret(/* SK.seed [16] || SK.prf [16] || PK.seed [16] */);
impl SafeSecret {
    pub fn from_seed(seed: &[u8; 48]) -> Self;
    pub fn public_key(&self) -> SafePublicKey;                       // FIPS 205 Algorithm 18
}

pub mod derive {
    pub const LABEL_SAFE_EVM: &str = "safe-evm/slhdsa-sha2-128s/seed";
    pub fn safe_secret(seed: &[u8; 64], account_index: u32, safe_index: u32) -> SafeSecret;   // section 2.4
}

pub mod safe {
    use niscoa_types::evm::{EvmAddress, U256};

    pub const CTX: &[u8; 14] = b"niscoa/safe/v1";
    pub const MESSAGE_LEN: usize = 256;

    #[repr(u8)]
    pub enum SafeKind { Probe = 0, Withdraw = 1, Close = 2, RequestWithdraw = 3, RequestClose = 4, Cancel = 5 }

    pub struct SafeMessage {
        pub kind: SafeKind,
        pub chain_id: u64,
        pub safe: EvmAddress,
        pub nonce: u64,
        pub token: EvmAddress,          // zero for the native coin
        pub amount: U256,
        pub recipient: EvmAddress,
        pub deadline_s: u64,
    }
    impl SafeMessage {
        pub fn validate(&self) -> Result<(), SafeMessageError>;      // the field rules of section 2.8 for self.kind
        pub fn encode(&self) -> [u8; MESSAGE_LEN];                   // section 2.7
    }
    pub enum SafeMessageError { ZeroChainId, ZeroSafe, FieldNotZero, ZeroAmount, ZeroRecipient, RecipientIsSafe }

    // ctx niscoa/safe/v1. Validates, encodes, signs hedged with 16 bytes from rng, verifies the result before returning it.
    pub fn sign_safe_message(key: &SafeSecret, msg: &SafeMessage, rng: &mut dyn Entropy) -> Result<SafeSignature, CryptoError>;
    pub fn verify_safe_message(pk: &SafePublicKey, msg: &SafeMessage, sig: &SafeSignature) -> bool;
}
```

`niscoa-types` gains module `evm`:

```rust
pub struct EvmAddress(pub [u8; 20]);
// Display: "0x" and 40 lower-case hex digits. to_checksum(&self) -> String gives the EIP-55 form.
// FromStr accepts all lower case, or mixed case with a correct EIP-55 checksum. Everything else is an error.
pub struct U256(pub [u8; 32]);       // big-endian
// Display and FromStr: decimal digits only, no sign, no separators, at most 78 digits, value below 2^256.
// checked_add, checked_sub, is_zero, Ord. No multiplication, no division, no float conversion.
```

Behaviour

- `sign_safe_message` is the only public function that produces a signature with a Safe key. `CryptoError` gains the variant `SafeMessage(SafeMessageError)`.
- A failing `Entropy` gives `CryptoError::Entropy`. A signature that does not verify is discarded and gives `CryptoError::SelfCheckFailed`.
- `SafeSecret` follows the secret-type rules of ARCHITECTURE 3.2.
- No new runtime dependency. `slh-dsa`, `sha2`, `hkdf` and `sha3` (for Keccak-256) are already in the workspace, and `fips205` is already a dev-dependency of `niscoa-crypto`. The Rust EVM that runs the contracts inside `cargo test` (section 10.2) is a new dev-dependency of the test crate only. It is chosen, and its licence checked, in gate row G13.
- These two EVM types are also needed by other EVM work in the project. `docs/LIVE-TRADING.md` 6.8 declares `Address20` and `U256` in `niscoa-evm-guard` for the same purpose. They MUST be defined once, in `niscoa_types::evm`, and used by both (section 12, item 12).

Vectors owned by `niscoa-crypto`: `safe/derive-info`, `safe/keys`, `safe/message`, `safe/kat`, `safe/reject` (section 11.1). The differential test against `fips205` is extended to SLH-DSA-SHA2-128s.

### 5.2 `niscoa-safe`

A new sans-I/O crate. It depends on `niscoa-types` and `niscoa-crypto`. It builds for wasm32. It reads no clock, no file and no socket. It follows the rules for every core in ARCHITECTURE 3. Chain time enters as `block_time_s`, read from a block by the caller. The signer's own clock enters as a separate argument, `now_s`.

```rust
pub mod deployments {
    pub enum NetworkClass { Local, Test, Value }
    pub struct GasLimits {                             // gas limit of each signed call (section 4.4)
        pub withdraw: u64,                             // 1_870_000 until G6 measures it
        pub close: u64,                                // 1_880_000
        pub request_withdraw: u64,                     // 1_900_000
        pub request_close: u64,                        // 1_880_000
        pub cancel: u64,                               // 1_860_000
        pub token_payment: u64,                        // 250_000, added to `withdraw` for a token
    }
    pub struct Deployment {
        pub id: String,                                // for example "sepolia-1"
        pub chain_id: u64,
        pub class: NetworkClass,
        pub network_name: String,
        pub rpc_urls: Vec<String>,                     // source B, tried in order (section 5.4)
        pub factory: EvmAddress,
        pub factory_code_hash: [u8; 32],               // Keccak-256 of the factory's runtime code on this chain, constructor arguments included
        pub verifier: EvmAddress,
        pub verifier_code_hash: [u8; 32],              // Keccak-256 of the verifier's runtime code
        pub safe_creation_code: Vec<u8>,
        pub delay_s: u64,
        pub execute_window_s: u64,
        pub sig_ttl_max_s: u64,
        pub native_cap: U256,
        pub native_symbol: String,                     // "ETH"
        pub native_decimals: u8,                       // 18
        pub gas: GasLimits,
    }
    pub const VALUE_MIN_DELAY_S: u64 = 86_400;         // owner decision 8 (section 13)
    pub enum DeploymentError { DuplicateId, BadParameter, DelayBelowValueFloor, TooFewSources }
    pub fn validate(d: &Deployment) -> Result<(), DeploymentError>;
    pub fn pinned() -> &'static [Deployment];          // reviewed by a person, changed only by pull request
    pub fn by_id(id: &str) -> Option<&'static Deployment>;
}

pub const CLOCK_TOLERANCE_S: u64 = 900;               // largest distance between block_time_s and now_s when signing
pub const TTL_MIN_S: u64 = 60;
pub const TTL_MAX_S: u64 = 43_200;

pub fn safe_address(d: &Deployment, key: &SafePublicKey, owner: &EvmAddress) -> EvmAddress;      // section 3.3

pub struct EvmCall { pub to: EvmAddress, pub data: Vec<u8> }                                     // for eth_call
pub struct TxRequest { pub chain_id: u64, pub from: Option<EvmAddress>, pub to: EvmAddress, pub data: Vec<u8>,
                       pub value: U256, pub gas: Option<u64> }

pub struct Observation {
    pub chain_id: u64,
    pub block_time_s: u64,                             // timestamp of the block the observation was read at (section 5.4)
    pub safe_code_present: bool,
    pub verifier_code: Vec<u8>,
    pub state_data: Vec<u8>,                           // return data of state(); empty when the Safe has no code
    pub native_balance: U256,
}
pub enum PendingKind { Withdraw, Close }
pub enum PendingStatus { Waiting, Ready, Expired }
pub struct Pending { pub kind: PendingKind, pub token: Option<EvmAddress>, pub amount: U256, pub recipient: EvmAddress,
                     pub request_nonce: u64, pub ready_at_s: u64, pub expires_at_s: u64, pub status: PendingStatus }
pub struct SafeState { pub safe: EvmAddress, pub safe_key: SafePublicKey, pub owner: EvmAddress,
                       pub instant_nonce: u64, pub delayed_nonce: u64, pub successor: Option<EvmAddress>, pub pending: Option<Pending>, pub native_balance: U256,
                       pub block_time_s: u64 }
pub enum Mismatch { UnknownDeployment, WrongChain, VerifierChanged, NoCode, BadState, KeyMismatch, AddressMismatch }

pub struct CheckedSafe { /* private: deployment, state. Made only by check_safe. */ }
impl CheckedSafe { pub fn state(&self) -> &SafeState; }
pub fn check_safe(d: &Deployment, key: &SafePublicKey, safe: &EvmAddress, obs: &Observation) -> Result<CheckedSafe, Mismatch>;   // section 5.5

// The successor of a close, read at the block of the Safe's observation (section 5.6.7).
pub struct SuccessorObservation {
    pub address: EvmAddress,
    pub code_present: bool,
    pub state_data: Vec<u8>,                           // return data of state() at the address; empty without code or when the call failed
    pub native_balance: U256,
    pub plain_transfer_ok: bool,                       // eth_call of a plain transfer of 1 wei to the address succeeded
}
pub enum SuccessorKind { Account, PinnedSafe { room: U256 }, Contract }
pub struct CheckedSuccessor { /* private: address, kind. Made only by check_successor. */ }
impl CheckedSuccessor { pub fn address(&self) -> &EvmAddress; pub fn kind(&self) -> &SuccessorKind; }
pub fn check_successor(s: &CheckedSafe, obs: &SuccessorObservation) -> Result<CheckedSuccessor, SafeError>;

// An ERC-20 token, read at the block of the Safe's observation. Used by the CLI.
pub struct TokenObservation { pub token: EvmAddress, pub code_present: bool, pub balance_data: Vec<u8> }   // balance_data: return data of balanceOf(safe)
pub enum Asset { Native, Token(TokenObservation) }

pub struct Signed { pub tx: TxRequest, pub message: SafeMessage }
pub fn sign_probe(s: &CheckedSafe, key: &SafeSecret, rng: &mut dyn Entropy) -> Result<EvmCall, SafeError>;
pub fn sign_withdraw(s: &CheckedSafe, key: &SafeSecret, from: &EvmAddress, asset: &Asset, amount: &U256, ttl_s: u64,
                     now_s: u64, rng: &mut dyn Entropy) -> Result<Signed, SafeError>;
pub fn sign_close(s: &CheckedSafe, key: &SafeSecret, from: &EvmAddress, successor: &CheckedSuccessor, ttl_s: u64,
                  now_s: u64, rng: &mut dyn Entropy) -> Result<Signed, SafeError>;
pub fn sign_request_withdraw(s: &CheckedSafe, key: &SafeSecret, asset: &Asset, amount: &U256, recipient: &EvmAddress,
                             ttl_s: u64, now_s: u64, rng: &mut dyn Entropy) -> Result<Signed, SafeError>;
pub fn sign_request_close(s: &CheckedSafe, key: &SafeSecret, successor: &CheckedSuccessor, ttl_s: u64,
                          now_s: u64, rng: &mut dyn Entropy) -> Result<Signed, SafeError>;
pub fn sign_cancel(s: &CheckedSafe, key: &SafeSecret, ttl_s: u64, now_s: u64, rng: &mut dyn Entropy) -> Result<Signed, SafeError>;

// The largest native amount `forward` can send now: min(balance, room of the successor).
pub fn forward_amount(s: &CheckedSafe, successor: &CheckedSuccessor) -> Result<U256, SafeError>;

pub mod abi {
    pub fn create_safe(d: &Deployment, key: &SafePublicKey, owner: &EvmAddress) -> TxRequest;
    pub fn deposit(s: &CheckedSafe, amount: &U256) -> Result<TxRequest, SafeError>;
    pub fn execute(d: &Deployment, safe: &EvmAddress) -> TxRequest;
    pub fn forward(s: &CheckedSafe, successor: &CheckedSuccessor, token: Option<&EvmAddress>, amount: &U256)
        -> Result<TxRequest, SafeError>;
    pub fn state(safe: &EvmAddress) -> EvmCall;
    pub fn message_of(m: &SafeMessage) -> EvmCall;
    pub fn decode_bool(ret: &[u8]) -> Result<bool, SafeError>;          // exactly one word, value 0 or 1
    pub fn decode_message(ret: &[u8]) -> Result<[u8; 256], SafeError>; // return data of messageOf
    pub fn decode_revert(data: &[u8]) -> Option<Reason>;                // the errors of section 3.5
}

pub enum Reason { /* one variant per contract error of section 3.5 */ }
pub enum SuccessorProblem { Closed, ClosePending, RefusesPayment, Full, NotTheSuccessor }
pub enum SafeError { Refused(Reason), Successor(SuccessorProblem), ClockSkew, TtlOutOfRange, AmountTooLarge,
                     BadReturnData, Crypto(CryptoError) }
```

Behaviour

- `check_safe` runs checks 1 to 6 of section 5.5. Nothing can be signed and no deposit or forward can be built without a `CheckedSafe`.
- Each `sign_*` function repeats, before it signs, every check that the contract will make and that can be decided from the observation: closed, owner, nonce, amount, balance of the native coin, recipient, live request. It returns `Refused` with the same reason the contract would give. It never signs a call that it knows will revert.
- Time. Each `sign_*` function except `sign_probe` refuses with `ClockSkew` when `block_time_s` of the observation differs from `now_s` by more than `CLOCK_TOLERANCE_S`. `ttl_s` MUST be from `TTL_MIN_S` to the smaller of `TTL_MAX_S` and the deployment's `sig_ttl_max_s`, else `TtlOutOfRange`. `deadline_s = block_time_s + ttl_s`. So a deadline is at most `now_s + 900 + 43,200`, which is 12 hours 15 minutes after signing by the signer's clock. The app's default `ttl_s` is 3,600 for `withdraw` and `close` and 600 for the three delayed kinds (section 5.6).
- `sign_withdraw` and `sign_close` require `from == owner` and return `Refused(NotOwner)` otherwise. They set `tx.from`.
- `sign_close` requires a `CheckedSuccessor` whose address is `OWNER`, else `Successor(NotTheSuccessor)`.
- `sign_cancel` copies the three fields from the pending request in the state.
- Tokens. For `Asset::Token` the functions refuse a token without code with `Refused(NotAToken)`, `balance_data` that is not exactly one word with `BadReturnData`, an amount above that balance with `Refused(InsufficientBalance)`, and the amount 2^256 - 1 with `AmountTooLarge`. The contract does not check a token balance itself. For a token above its balance the contract gives `TokenTransferFailed`, and the tests of section 10.2 expect that pair. For a token `withdraw`, `tx.gas` is `gas.withdraw + gas.token_payment`.
- `check_successor` decides in this order. (1) The address is zero or this Safe: `Refused(BadRecipient)`. (2) No code: `Account`. (3) `state_data` decodes as a Safe state, and `safe_address` of a pinned deployment of the same chain, with the key and owner in that state, equals the address: a Safe of a pinned deployment. If that Safe is closed: `Successor(Closed)`. If it has a live close request: `Successor(ClosePending)`. Otherwise `PinnedSafe` with `room` = its deployment's `native_cap` minus its balance, or 0 when the balance is at or above the cap. (4) Other code: `Contract` when `plain_transfer_ok`, else `Successor(RefusesPayment)`.
- `forward_amount` and `abi::forward` require a closed Safe (`Refused(NotClosed)`) and a `CheckedSuccessor` whose address is the Safe's `successor` (`Successor(NotTheSuccessor)`). For the native coin the amount is at most the balance (`Refused(InsufficientBalance)`), above 0 (`Refused(ZeroAmount)`), and at most `room` for a `PinnedSafe` (`Successor(Full)`). `forward_amount` returns `Successor(Full)` when `room` is 0.
- `abi::deposit` refuses a closed Safe with `Refused(SafeClosed)`, a Safe with a live request with `Refused(RequestPending)`, a zero amount with `Refused(ZeroAmount)`, and `native_balance + amount` above the cap with `Refused(CapExceeded)`. A deposit into a Safe with a live request could pay for a thief's request that the balance does not yet cover.
- `abi::decode_message` requires exactly 320 bytes: a word holding 32, a word holding 256, then the 256 bytes of `M`. Anything else is `BadReturnData`.
- Every `TxRequest` carries the deployment's `chain_id`.
- In `Pending` and in the TypeScript types, `None` or `null` is the native coin. Inside `SafeMessage` the native coin is the zero address, as on chain.
- `validate` refuses a deployment whose `delay_s`, `execute_window_s` or `sig_ttl_max_s` is outside the bounds of section 3.2 (`BadParameter`), a deployment of class `Value` whose `delay_s` is below `VALUE_MIN_DELAY_S` (`DelayBelowValueFloor`), and a deployment of class `Value` with fewer than two hosts in `rpc_urls` (`TooFewSources`). A test runs `validate` on every entry of `pinned()` and checks that no two share an id.
- `pinned()` contains no deployment of class `Value` in the first release. A function that is given an unknown deployment refuses. The code cannot build a call for a chain that has no pinned deployment.
- A build with the cargo feature `safe-dev` MAY register one extra deployment of class `Local` at run time. Release builds of the web app and the CLI MUST NOT enable it.
- ABI encoding is written by hand for the few static types the Safe uses. No ABI library is added in the first release.

Vectors owned by `niscoa-safe`: `safe/address`, `safe/calldata`, `safe/state-decode`, `safe/events`.

Artifacts. `crates/niscoa-safe/artifacts/<version>/` holds the creation code of each contract as built by the pinned compiler, and the runtime code hash of the verifier, which has no constructor arguments. A test fails when a fresh contract build differs from the committed artifact. The factory's runtime code holds its constructor arguments, so its runtime hash differs per deployment. That hash is kept in each deployment record (`factory_code_hash`) and in the deployment file of section 9.1, never per contract.

### 5.3 `niscoa-wasm`: wallet group additions

All Safe exports are in the wallet group and run in the wallet worker. The page reaches them through `WalletClient`.

Functions that need no key. They work before the wallet is unlocked.

| Export | Arguments | Returns | Notes |
|---|---|---|---|
| `safeDeployments` | | `SafeDeployment[]` | the pinned list |
| `safeAddress` | `deploymentId: string, safeKey: SafeKeyHex, owner: EvmAddress` | `EvmAddress` | section 3.3 |
| `safeCreateCall` | `deploymentId: string, safeKey: SafeKeyHex, owner: EvmAddress` | `SafeTx` | |
| `safeStateCall` | `ref: SafeRef` | `EvmCall` | `state()` |
| `safeMessageCall` | `ref: SafeRef, message: SafeMessageView` | `EvmCall` | `messageOf(...)` |
| `safeExecuteCall` | `ref: SafeRef` | `SafeTx` | |
| `safeDecodeBool` | `data: EvmData` | `boolean` | |
| `safeCheckMessage` | `data: EvmData, messageHex: string` | `boolean` | decodes the return data of `messageOf` with `abi::decode_message` and compares it with `messageHex`. Throws `invalid_request` when the data is not exactly 320 bytes of the right form. |
| `safeDecodeRevert` | `data: EvmData` | `SafeErrorType \| null` | the error type of a contract error (section 5.7). `null` when the data is not one of them. |

Methods of an unlocked `Wallet`. The last argument, `nowMs`, is the worker's own clock. The worker script adds it from its own `Date.now()` when it calls the export. A message from the page carries no time for these methods (section 11.3), so the page cannot choose the time a Safe signature is made against.

| Export | Arguments from the page | Added by the worker | Returns | Notes |
|---|---|---|---|---|
| `wallet.safeKey` | `safeIndex: number` | | `SafeKeyHex` | derives the key. About 60 ms in WebAssembly under Node [M]. |
| `wallet.safeCandidates` | `deploymentId: string, owner: EvmAddress, fromIndex: number, count: number` | | `SafeCandidate[]` | for discovery. `count` at most 10. |
| `wallet.safeFind` | `deploymentId: string, safeKey: SafeKeyHex` | | `number \| null` | the index from 0 to 49 whose key equals `safeKey` |
| `wallet.setSafe` | `ref: SafeRef, safeIndex: number, observation: SafeObservation` | | `SafeCheck` | section 5.5. Keeps the checked Safe for the calls below. |
| `wallet.safeDepositCall` | `ref: SafeRef, amount: Wei` | | `SafeTx` | plain transfer. Refuses a closed Safe, a live request and an amount above the cap (`abi::deposit`). |
| `wallet.safeForwardCall` | `ref: SafeRef, token: EvmAddress \| null, amount: Wei \| null, successor: SafeSuccessorObservation` | | `SafeTx` | `amount: null` means `forward_amount` |
| `wallet.signSafeProbe` | `ref: SafeRef` | | `EvmCall` | `check(sig)`. Slow. |
| `wallet.signSafeWithdraw` | `ref: SafeRef, from: EvmAddress, token: EvmAddress \| null, amount: Wei, ttlS: number` | `nowMs: number` | `SafeSigned` | slow |
| `wallet.signSafeClose` | `ref: SafeRef, from: EvmAddress, successor: SafeSuccessorObservation, ttlS: number` | `nowMs: number` | `SafeSigned` | slow. `successor` describes `OWNER`. |
| `wallet.signSafeRequestWithdraw` | `ref: SafeRef, token: EvmAddress \| null, amount: Wei, recipient: EvmAddress, ttlS: number` | `nowMs: number` | `SafeSigned` | slow |
| `wallet.signSafeRequestClose` | `ref: SafeRef, successor: SafeSuccessorObservation, ttlS: number` | `nowMs: number` | `SafeSigned` | slow |
| `wallet.signSafeCancel` | `ref: SafeRef, ttlS: number` | `nowMs: number` | `SafeSigned` | slow |

Rules

- `setSafe` does not throw when a check fails. It returns `matches: false` and the first failing check's value in `SafeCheck.reason` (section 5.5), and the worker forgets any earlier checked Safe for that `ref`.
- `safeDepositCall`, `safeForwardCall` and every `signSafe*` export throw `safe_mismatch` until `setSafe` returned `matches: true` for that `ref`. The page MUST call `setSafe` with a fresh observation before each of them. The worker uses the counters, owner, pending request, balance and block time of that observation.
- The worker script MUST pass `Date.now()` of the worker as `nowMs` to every `signSafe*` export, and MUST NOT take that value from a message. It calls `Date.now()` at each call and keeps no reference to the function, so that the end-to-end harness can move the worker's clock (section 10.4). No build of the app contains a way to set the worker's clock. The facade converts the value to whole seconds, rounded down, and passes it to `niscoa-safe` as `now_s`. A block time more than `CLOCK_TOLERANCE_S` (900 s) from it is refused with `clock_skew`.
- `safeKey` and `safeCandidates` return public keys only. No export takes or returns a Safe secret, and no export signs caller-chosen bytes. `wallet.lock` zeroizes every checked Safe.
- The functions that need no key still run in the worker, because the page calls no wallet export (ARCHITECTURE 3.9). They need no unlocked `Wallet`.
- "Slow" means one SLH-DSA signature and one verification. Measured: 0.47 s to sign in WebAssembly under Node 26 on one arm64 machine, 0.09 to 0.11 s native [M]. Browsers and phones are not measured [U]. The worker handles one request at a time, so the page stays responsive.
- `token: null` means the native coin. In the first release the wasm exports accept `null` only and refuse a token with `invalid_request`. The CLI handles tokens (section 5.9).

TypeScript types (to be added to `docs/API.md` and copied to `web/src/lib/api/types.ts`)

```ts
type EvmAddress = string;   // "0x" and 40 hex digits: lower case when written, or mixed case with a correct EIP-55 checksum when read
type EvmData    = string;   // "0x" and an even number of lower-case hex digits; "0x" is empty
type Wei        = string;   // decimal digits only: an integer in the asset's smallest unit, 0 to 2^256 - 1
type SafeKeyHex = string;   // 64 lower-case hex digits, no prefix

interface SafeGasLimits {
  withdraw: number;
  close: number;
  requestWithdraw: number;
  requestClose: number;
  cancel: number;
  tokenPayment: number;
}
interface SafeDeployment {
  id: string;
  chainId: number;
  networkClass: "local" | "test" | "value";
  networkName: string;
  rpcUrls: string[];         // source B, tried in order
  factory: EvmAddress;
  verifier: EvmAddress;
  delayS: number;
  executeWindowS: number;
  sigTtlMaxS: number;
  nativeCap: Wei;
  nativeSymbol: string;
  nativeDecimals: number;
  gasLimits: SafeGasLimits;
}
interface SafeRef { deploymentId: string; safe: EvmAddress }
interface SafeCandidate { safeIndex: number; safeKey: SafeKeyHex; safe: EvmAddress }

interface SafeObservation {
  chainId: number;
  blockTimeS: number;
  safeCodePresent: boolean;
  verifierCode: EvmData;
  stateData: EvmData;        // return data of state(); "0x" when the Safe has no code
  nativeBalance: Wei;
}
interface SafeSuccessorObservation {
  address: EvmAddress;
  codePresent: boolean;
  stateData: EvmData;        // return data of state() at the address; "0x" without code or when the call failed
  nativeBalance: Wei;
  plainTransferOk: boolean;  // eth_call of a plain transfer of 1 wei to the address succeeded
}
type SafeMismatch = "unknown_deployment" | "wrong_chain" | "verifier_changed" | "no_code" | "bad_state" | "key_mismatch" | "address_mismatch";
interface SafePending {
  kind: "withdraw" | "close";
  token: EvmAddress | null;
  amount: Wei;
  recipient: EvmAddress;
  requestNonce: number;
  readyAtS: number;
  expiresAtS: number;
  status: "waiting" | "ready" | "expired";
}
interface SafeState {
  safe: EvmAddress;
  safeKey: SafeKeyHex;
  owner: EvmAddress;
  instantNonce: number;
  delayedNonce: number;
  successor: EvmAddress | null;
  pending: SafePending | null;
  nativeBalance: Wei;
  blockTimeS: number;
}
interface SafeCheck { matches: boolean; reason: SafeMismatch | null; state: SafeState | null }

type SafeKind = "probe" | "withdraw" | "close" | "request_withdraw" | "request_close" | "cancel";
interface SafeMessageView {
  kind: SafeKind;
  chainId: number;
  safe: EvmAddress;
  nonce: number;
  token: EvmAddress | null;
  amount: Wei;
  recipient: EvmAddress | null;
  deadlineS: number;
}
interface EvmCall { to: EvmAddress; data: EvmData }
interface SafeTx { chainId: number; from: EvmAddress | null; to: EvmAddress; data: EvmData; value: Wei; gas: number | null }
interface SafeSigned { tx: SafeTx; message: SafeMessageView; messageHex: string }   // messageHex: the 256 bytes of M

interface SafeSentEntry {   // copied from SafeSigned.message, plus the hash
  kind: "close" | "request_withdraw" | "request_close" | "cancel";
  nonce: number;             // the nonce in the signed message: instantNonce for close, delayedNonce for the others
  token: EvmAddress | null;  // null for the native coin and for a close
  amount: Wei;               // "0" for a close
  recipient: EvmAddress;     // the recipient, or the successor of a close. For a cancel: those of the cancelled request.
  deadlineS: number;
  txHash: EvmData | null;    // null when the signature never reached the wallet's send, or the user declined it
}
interface SafeRecord {
  v: 1;
  deploymentId: string;
  chainId: number;
  safe: EvmAddress;
  owner: EvmAddress;
  safeIndex: number;
  account: string;           // the tnis address of the Niscoa account whose phrase derives the key
  createdAtMs: number;
  tested: boolean;           // one withdrawal from this Safe has been final on chain
  sent: SafeSentEntry[];     // the signatures of these kinds that this browser made, newest last, at most 100
}
```

Chain ids, counters and times cross as JSON numbers. A value above 2^53 - 1 is an encoding error, as in ARCHITECTURE 3.

### 5.4 Web modules, routes, storage and chain access

Modules

| Path | Content |
|---|---|
| `src/lib/safe/provider.ts` | What the Safe needs from a connected Ethereum wallet: an EIP-1193 `request` function, the selected account, the chain id, and the `accountsChanged` and `chainChanged` events. It takes them from the app's wallet connection, `WalletHub` in `src/lib/connect/hub.ts` and `src/lib/connect/evm.ts` (`docs/LIVE-TRADING.md` 3.2 and 5.4). Wallets are found with EIP-6963, with `window.ethereum` as a fallback. |
| `src/lib/safe/rpc.ts` | JSON-RPC reads from two sources at one block, comparison of the answers, the choice of the host of `rpcUrls` that answers and agrees, the one-source rule, the finality rule (all section 5.4). |
| `src/lib/safe/observe.ts` | Builds a `SafeObservation` for a `SafeRef`, and a `SafeSuccessorObservation` for an address. |
| `src/lib/safe/send.ts` | The only Safe module that asks a wallet to send (rules below). |
| `src/lib/safe/flows.ts` | The flows of section 5.6 as explicit state machines, the reading of check 10 and the rule on stopped signatures (section 5.5). |
| `src/lib/safe/records.ts` | `SafeRecord` storage, export and import, the list `sent`, and the matching of live requests and closes against it (section 5.6.3). |
| `src/app/safe/` | The Safe pages and their route list. |

Routes

| Path | Page | Content |
|---|---|---|
| `/app/safe` | Safe | status lines, the user's Safes on the selected network, balance, pending request, actions |
| `/app/safe/new` | new Safe | create and check |
| `/app/safe/find` | find a Safe | discovery after a restore |

Storage

| Data | Store | Key | Notes |
|---|---|---|---|
| `SafeRecord[]` | `localStorage` | `niscoa.safes.v1` | Not secret. Rebuilt from the chain when lost, except the list `sent`. The user MAY export it as a file and import it on another device. |

Never stored: a Safe secret, a signature, the phrase. The list `sent` contains the kind, nonce, token, amount, recipient and deadline of a signed message and a transaction hash, never signature bytes.

Chain access

- **Read sources.** Source A is the connected wallet's own provider. Source B is one host of `rpcUrls` of the deployment, called with `fetch`. No source needs a key or an account.
- Reads used: `eth_chainId`, `eth_accounts`, `eth_blockNumber`, `eth_getBlockByNumber`, `eth_getCode`, `eth_getBalance`, `eth_call`, `eth_getTransactionReceipt`.
- **One block per observation.** The page reads `eth_blockNumber` from both sources and takes the lower number. Every read of one observation, and of a successor observation, names that block, and `blockTimeS` is the timestamp of that block. This is the guarded read of `docs/LIVE-TRADING.md` 6.3.
- **A host answers** an observation when it returns the deployment's chain id for `eth_chainId` and a well-formed result for every other read of that observation. A host that fails any read, also after `eth_chainId`, has not answered. Failing means an error, a timeout, an HTTP status other than 200 (for example 429 for a rate limit) or a malformed result.
- **Comparison.** Every value that enters a `SafeObservation` or a `SafeSuccessorObservation`, and the pending request shown to the user, is read from source A and from the host at that block. If the answers differ, the page reads both once more at a new block. If they still differ, the host has disagreed.
- **Next host.** For each observation the page tries the hosts in the order of `rpcUrls`. After a host that did not answer or disagreed, it tries the next one with a new observation. Two sources agree when source A and one host give the same observation.
- **No host agrees.** When every host has failed or disagreed:
  - Take out to the owner's wallet (`withdraw`), `close`, `cancel`, `execute` and `forward` MAY continue on source A alone, on a deployment of every class. A lying source can only make them fail: the first two pay only `OWNER`, a cancel signature must match the stored request exactly, and the last two pay only what the chain has already fixed.
  - Find a Safe again (section 5.6.8) MAY continue on source A alone, on a deployment of every class, with checks 1 to 6 and without the Probe. A lying source can only hide a Safe, show a false state or make a check fail: checks 5 and 6 bind the index, the owner and the address that the record keeps to the user's key and the pinned code. The Probe still runs before any deposit (section 5.6.2).
  - Every other flow (create, deposit, the Probe and both kinds of request) stops with `sources_disagree` when a host disagreed. When no host answered, it MAY continue on source A alone on a deployment of class `local` or `test`, and stops with `no_second_source` on a deployment of class `value`.
  - Whenever a flow runs on one source, the page shows the line "Checked with one network source." of section 7.3.
  - When source A fails too, the page shows the line "Network down" of section 7.3. After a flow that the CLI also performs (take out, close, cancel, forward, the Probe and both kinds of request), it adds the line "Network down, CLI", which names the CLI with the user's own `--rpc`. The CLI has no command for create, deposit, execute or find (section 5.9).
- On `accountsChanged` or `chainChanged` the running flow is aborted and the observation is discarded.
- The app asks the wallet to switch chain with `wallet_switchEthereumChain` when the selected chain is not the deployment's chain. It never adds a chain to a wallet.
- Source B for Sepolia: `https://ethereum-sepolia-rpc.publicnode.com`. It answered without a key and with open CORS on the day it was probed [M]. Its terms were not read [U]. A second Sepolia host is not yet chosen (section 12, item 9). Public endpoints promise nothing and the list will age, so the URLs are data in the deployment record. A deployment of class `value` lists at least two hosts run by different operators (`validate`, section 5.2).
- Source B for the local chain: `http://127.0.0.1:8545`, in development builds only.
- The Content-Security-Policy `connect-src` MUST name every host in `rpcUrls` of every deployment the build contains, and no other Safe host (section 11.2).
- Privacy: the operator of each RPC endpoint sees the user's network address and the Safe addresses they ask about. The UI does not hide this.

Sending. `send.ts` is the only Safe module that calls `eth_sendTransaction`. For the Safe the app never calls `eth_sign`, `personal_sign` or a typed-data method, and never asks for a token approval. The CI source rule of `docs/LIVE-TRADING.md` 6.8 rule 6 allows that method in one file today. It must also allow `send.ts` (section 12, item 13). `send.ts` follows these steps in order, as `docs/LIVE-TRADING.md` 6.8 rule 5 does for swaps:

1. It accepts only a `SafeTx` object that a wasm export returned in this page load, alone or inside a `SafeSigned`, and sends it without change. It keeps the objects it was given in a `WeakSet` and refuses any other object. For a `SafeTx` that came inside a `SafeSigned`, it keeps that `SafeSigned`'s message with it.
2. Immediately before it sends, it calls `eth_chainId` and `eth_accounts` on source A. It stops with `wrong_chain` unless the chain id equals `SafeTx.chainId`. It stops with `wrong_account` when `SafeTx.from` is set and differs from the first account, compared in lower case. Nothing is sent after a stop.
3. It calls `eth_sendTransaction` with `from` (`SafeTx.from`, or the first account when it is `null`), `to`, `data`, `value` and `gas` as hex quantities, and `chainId` as a hex quantity. A wallet that has switched chain in the meantime then refuses rather than sends on another chain. Whether each wallet does is recorded in G9 [U].
4. For a signed call of kind close, request withdraw, request close or cancel, it writes an entry to `SafeRecord.sent`: the kind, nonce, token, amount, recipient and deadline of the signed message, and the transaction hash the wallet returned. When a stopped entry with the same six fields already exists, because the page sends a stopped signature again (section 5.5), it sets the new hash on that entry. The entry contains what the worker signed, not what the screen showed, and any script on the page thread can also write `niscoa.safes.v1` (section 5.6.3).

Finality. A transaction is **final** when its block number is at or below the block that the source returns for the tag `finalized`. Until then the app shows it as waiting. The app shows "pending since" for a request, and marks a deposit or a withdrawal as done, only when the transaction is final. Whether common wallet providers answer the `finalized` tag is not confirmed [U] (gate row G11). A source that does not answer it never shows final.

### 5.5 Checks before anything is shown or signed

`wallet.setSafe` runs checks 1 to 6 in the worker, in this order. The first failure is the `reason`.

| # | Check | Reason on failure |
|---|---|---|
| 1 | The deployment id is pinned. `observation.chainId` equals its chain id. | `unknown_deployment`, `wrong_chain` |
| 2 | Keccak-256 of `verifierCode` equals the pinned verifier code hash. | `verifier_changed` |
| 3 | `safeCodePresent` is true. | `no_code` |
| 4 | `stateData` is exactly 384 bytes and every field is in range. | `bad_state` |
| 5 | The key in the state equals the public key derived at `safeIndex`. | `key_mismatch` |
| 6 | The Safe address equals `safe_address(deployment, key, owner in the state)`. | `address_mismatch` |

The page runs checks 7 to 10.

| # | Check | When | On failure |
|---|---|---|---|
| 7 | Both read sources gave the same observation. | every observation, except where section 5.4 allows one source | stop |
| 8 | **Probe.** The worker signs the Probe message. `eth_call` of `check(sig)` returns true. | for an open Safe, once per Safe and session, except in Find on one source (section 5.4), and always before the Safe address is shown for a deposit. Never for a closed Safe, where `check` returns false. | stop. The Safe MUST NOT be offered for deposit. |
| 9 | **Encoding.** `eth_call` of `messageOf` with the fields of the signed message. `safeCheckMessage` of its return data and `messageHex` returns true. | before every signed call | stop with `encoding_mismatch` |
| 10 | **Simulation.** `eth_call` with exactly the `from`, `to`, `data`, `value` and `gas` of the `SafeTx`, at block tag `latest`, succeeds. Running out of gas is a failure. | before every signed call | read the failure as the notes below say, show its sentence, do not send |

- Checks 1 to 8 bind the Safe to the user's key. They do not bind it to the user's wallet. A Safe made with the user's key and another address as `OWNER` passes all of them. The flows therefore show the owner and ask the user to confirm it (sections 5.6.2 and 5.6.8). The CLI checks it only when the user gives it the owner address copied from their own wallet app, never from the page (sections 5.6.2, step 4, and 5.9).
- Check 6 means the address is trusted because it was computed, not because a server said it. Given the pinned factory address and creation code, code at that address can only be the Safe of that key and owner.
- Check 8 sends a valid Probe signature to an RPC endpoint. No function acts on a Probe, so it gives the endpoint nothing.
- Check 10, and the wallet's own simulation, send the real signature to third parties before the user confirms in the wallet. For `withdraw` and `close` only `OWNER` can use it. A request or a cancel can be submitted by anyone who saw it until its deadline, also after the user declines in the wallet. So when a flow of one of these three kinds stops after the worker returned the signature, while the page still runs, the declined wallet included, the page adds an entry with no hash to `SafeRecord.sent`. Such a signature is **stopped** while `delayedNonce` is still its nonce and no block's time has passed its deadline. Until then anyone who saw it can send it. While it is stopped, the page shows the line "Signature still valid, request" or "Signature still valid, cancel" of section 7.3, by its kind, and keeps reading the Safe (section 5.6.3).
- A signature whose transaction the wallet accepted can stay unused too. A wallet may let the user cancel or replace that transaction, or may drop it, and it can fail on chain. Check 10 sent the signature to third parties all the same. So it stays valid until its deadline, unless the counter of its kind moves past its nonce first: `instantNonce` for a close, `delayedNonce` for the other kinds (section 2.8). An entry of kind `request_withdraw`, `request_close` or `cancel` with a hash whose own transaction failed (`eth_getTransactionReceipt`) is therefore stopped as well, on the same terms as an entry with no hash. For such an entry of kind `request_withdraw` or `request_close` the page shows the line "Signature still valid, request failed" of section 7.3. That line asks for a cancel only if the user does not want the request. A wallet that sends the transaction again gives it a new hash, so the request that appears can be the user's own (section 5.6.3). For one of kind `cancel` it shows "Signature still valid, cancel". While an entry's own transaction has no receipt, its deadline has not passed and the counter of its kind is still its nonce, the page shows the line "Waiting for the chain" of section 7.3 and keeps reading the Safe (section 5.6.3).
- An entry of kind `request_withdraw` or `request_close` at nonce N **holds** N until a block's time passes its deadline, unless it has a hash whose own transaction has a successful receipt. While an entry holds nonce N, the page MUST NOT sign a request withdraw or a request close at nonce N. It shows the line "Signature still valid, wait" of section 7.3 and waits. At the default `ttlS` of 600 seconds the deadline is at most 25 minutes after signing by the signer's clock (section 5.2). So the page never makes two request signatures that are valid at one nonce at the same time, as long as its record has an entry for the first and keeps it. A signature whose flow ended before its entry was written has none, for example when the tab closed or the browser failed at the wallet prompt (section 6.3, item 9). A cancel is exempt: every cancel at one nonce cancels the same request (section 2.8).
- While this page load still keeps the stopped `SafeSigned` in memory, the page MAY offer to send it again with the button "Signature still valid, send again" of section 7.3. It runs check 10 again first. `send.ts` then sets the hash on the stopped entry.
- Check 10 reads the failure as follows.
  - `BadSignature`, or a failure with no revert data, at the call's gas limit: the page runs check 10 once more with a gas of 16,777,216, the cap per transaction of EIP-7825. If that run succeeds, the reason is `out_of_gas`. If it fails, its own result decides: `BadSignature` gives `bad_signature`, another contract error gives that error, and no revert data gives `simulation_failed`. Section 3.6 (gas in C4) explains why a verification that runs out of gas shows as `BadSignature`.
  - Any other contract error gives that error's sentence.
  - An error of the call itself that holds no revert data, such as a gas limit below the intrinsic cost, counts as no revert data.
- Whether `eth_call` with about 0.8 million gas of work passes through common wallet providers is not confirmed [U] (gate row G10).

### 5.6 The flows

Every flow starts from a fresh observation and ends by reading the chain again. Every screen of every flow shows the status lines of section 7.1. A flow that is aborted leaves nothing behind except, at most, a signature that expires at its deadline. For a request or a cancel, such a signature is recorded and watched when the flow stops while the page still runs (section 5.5, the notes on stopped signatures).

Default `ttlS`: 3,600 for `withdraw` and `close`, 600 for a request withdraw, a request close and a cancel. A short deadline limits how long a signature that the user abandoned can still be sent.

#### 5.6.1 Create a Safe

Needs: an unlocked Niscoa wallet and a connected Ethereum wallet on a pinned deployment's chain.

1. `owner` is the selected account of the connected wallet.
2. The worker derives the Safe key at the lowest index unused for this deployment and owner (section 2.5) and computes the Safe address.
3. The page reads the code at that address. If a Safe already exists there, go to step 6.
4. The page shows: network name, owner address, Safe address, the wait for other addresses (`DELAY`), the limit (`NATIVE_CAP`), and the sentences of section 7. The user confirms.
5. The connected wallet sends `createSafe`. The wallet shows the fee, which is the largest fee of any Safe call (section 4.4). The page waits for the receipt.
6. Checks 1 to 8 of section 5.5. If any fails the Safe is shown as failed and cannot be used for deposits.
7. The page stores a `SafeRecord` with `tested: false` and an empty `sent`, and offers to save the Safe details as a file.

#### 5.6.2 Deposit

1. Checks 1 to 8 pass for this Safe in this session, and the Safe is open (its successor is `null`) with no live request. A closed Safe is never offered for deposit (section 5.6.7). While a request is live the page shows the line "Deposit, request waiting" of section 7.3 instead of the address.
2. Owner. The page shows the owner address. It offers the deposit only when the owner equals the connected account, or after the user has confirmed the owner with the line "Owner, check" of section 7.3 in this session.
3. The page shows the Safe address with the network name, the limit, and the deposit lines of section 7.3.
4. Check with the CLI. The page shows the line "Deposit, check with the CLI" of section 7.3 with the command `niscoa safe address --deployment <id> --index <safe index> --owner <your wallet address>`, with the deployment id and the index filled in, and the address and network it must print. The page MUST NOT fill in the owner. It shows the placeholder `<your wallet address>` as written here, and the user types the address copied from their own wallet app. The CLI derives the key from the phrase on its own, computes the address, and prints the network, the owner it was given and the address (section 5.9). A match proves that the key is the user's. It proves that the owner is the user's only when the user typed the owner from their own wallet app. A hostile page can show this command with its own address as the owner, and that command prints a match (section 10.6). The deployment id and the index need no such care: every index gives a key of the user's phrase, and the CLI prints the network of the deployment it used.
5. The user enters an amount. `safeDepositCall` refuses a closed Safe, a live request and an amount that would pass the cap.
6. The connected wallet sends a plain transfer through `send.ts`. Any account may deposit. It need not be the owner.
7. The page shows the deposit as waiting, then as done when it is final.

While `tested` is false the page shows the line that asks for a small amount first. The app cannot stop a user from sending more from outside the app.

#### 5.6.3 Balance and watching

- The native balance is `eth_getBalance` of the Safe from both sources. Rust formats it from `Wei` with the asset's decimals. No JavaScript number holds it.
- Whenever a Safe page is open, the page reads `state()` at load and then every 60 seconds, and shows any live request in a banner that cannot be dismissed: asset, amount, recipient, ready time. While `SafeRecord.sent` contains a stopped entry (section 5.5), the page keeps reading every 60 seconds and shows the line of section 7.3 that section 5.5 gives for that entry. It also keeps reading while it shows the line "Waiting for the chain" for an entry (section 5.5). It reads the receipt of an entry's own transaction from the same sources as the Safe, and counts it as successful only when every source it reads shows it so.
- A live request is matched against `SafeRecord.sent` by its whole content. An entry matches when its kind is the request's kind (`request_withdraw` for kind 1, `request_close` for kind 2) and its nonce, token, amount and recipient equal the request's request nonce, token, amount and recipient. Addresses are compared in lower case and amounts as the decimal strings of the wasm exports. Then:
  - If a matching entry has a hash and its own transaction has a successful receipt, this browser sent this request, and no warning is shown.
  - Else, if a matching entry has a hash, this browser sent a request with this content, but its own transaction has no successful receipt. The transaction failed, was replaced or was dropped, or not every source shows its receipt as successful. A wallet that speeds up a transaction or sends it again gives it a new hash that the page never learns, so the user's own request can appear this way. The page shows the warning "A request this browser signed has appeared" of section 7.4.
  - Else, if a matching entry exists, it has no hash. This browser signed a request with this content, and the flow stopped before the wallet returned a hash (section 5.5). The page shows the warning "A request this browser stopped has appeared" of section 7.4.
  - Else the page shows the warning "A request this browser did not send" of section 7.4.
- So a request that someone else sent at the nonce of a request this browser sent, for example one sent first so that the browser's own transaction fails with `BadNonce`, differs in its content and shows the warning. A request with exactly the content of an entry shows no warning only when that entry's own transaction made it. The page cannot tell whether the user still wants such a request, so it warns. A record imported from a file brings its list with it.
- The warnings are no defence against a hostile page. The list `sent` contains what the worker signed, not what the screen showed, and any script on the page thread can write `niscoa.safes.v1` (section 5.4). So a hostile page can send its own request through `send.ts`, or write entries that match requests it sends later, each with the hash of a successful transaction. The receipt check does not tie that transaction to the Safe or to the request, so the hash of any successful transaction will do. An honest page loaded afterwards then shows no warning. Against a hostile page, the request appears only in the banner of an honest page, which shows asset, amount, recipient and ready time and cannot be dismissed, in `niscoa safe status` and in an outside address alert (section 10.6).
- A closed Safe is shown with the warning "A close this browser did not send" of section 7.4 unless its successor is the recipient of an entry of kind `close` or `request_close` whose own transaction has a successful receipt. A close that the user sped up or sent again in the wallet has a new hash that the page never learns, so it shows this question too.
- Niscoa runs no watcher. The UI says that the wait only helps a user who looks. A user MAY point any public address-alert service at the Safe address. The contract's events exist for that.

#### 5.6.4 Take out to the owner's wallet

Needs: the connected account is `OWNER`.

1. Fresh observation. `setSafe`.
2. The user enters an amount. The page shows asset, amount and "to your wallet" with the owner address.
3. `signSafeWithdraw`. The page shows that signing is in progress (section 7.3). There is no timeout.
4. Checks 9 and 10.
5. `send.ts` sends the transaction with the gas limit of the deployment record. The user confirms in the wallet. The wallet shows the fee.
6. The page waits for the receipt. Success: shown as waiting, then done when final, and `tested` becomes true. Revert: the reason's sentence.
7. If the transaction is not included before the deadline, the signature is dead. The page says so and offers to sign again.

If the connected account is not the owner, the page offers the delayed path instead and says why. This flow runs on source A alone when no host of `rpcUrls` answers and agrees with it (section 5.4).

#### 5.6.5 Send to another address

1. Fresh observation. `setSafe`. No live request may exist. No entry, with or without a hash, may still hold the Safe's `delayedNonce`. Otherwise the page shows the line "Signature still valid, wait" and waits (section 5.5).
2. The user enters asset, amount and recipient. The page shows them with the ready time (`now + DELAY`) and the line that this waits and can be cancelled.
3. `signSafeRequestWithdraw`. Checks 9 and 10.
4. `send.ts` sends the transaction from any connected account and adds the entry with its hash to `SafeRecord.sent`.
5. When the request is final the banner of 5.6.3 shows it with "pending since" and the ready time.
6. From `readyAt` the banner offers "Send now". `send.ts` sends `execute()` from any connected account. No signature is needed.
7. If nobody executes before `expiresAt`, the request is void. The page says so.
8. If the request transaction fails or is never included, and `delayedNonce` is still its nonce, the signature stays valid until its deadline, because anyone who saw it can still send it. Its entry holds the nonce and is watched (sections 5.5 and 5.6.3). Once a block's time passes the deadline and `delayedNonce` has not moved, the signature is dead. The page says so and offers to sign again.

If the flow stops after step 3 while the page still runs, the wallet's decline included, the page records the signature as stopped and watches it (section 5.5).

#### 5.6.6 Cancel

1. Fresh observation. `setSafe`. A live request must exist.
2. The page shows the request that will be cancelled.
3. `signSafeCancel`. Checks 9 and 10. `send.ts` sends from any connected account and records the entry. A stop after the signature, while the page still runs, is recorded and watched as in 5.6.5.

This flow runs on source A alone when no host of `rpcUrls` answers and agrees with it (section 5.4).

#### 5.6.7 Close, move and forward

Checking the successor. Before any close the page reads the successor at the block of the Safe's observation, from both sources: its code, and when it has code, `state()` and `eth_getBalance`. It then simulates a plain transfer of 1 wei to it with `eth_call`, `data` empty, `from` the Safe address when the Safe holds at least 1 wei and the connected account otherwise. The result is a `SafeSuccessorObservation`. The worker runs `check_successor` on it inside `signSafeClose` and `signSafeRequestClose` and refuses with `successor_closed`, `successor_close_pending` or `successor_refuses` (section 5.7).

- Close to the owner's wallet, with the owner's wallet connected: `signSafeClose`, with the successor observation of `OWNER`. The Safe closes at once and its successor is the owner's wallet.
- Move to a new Safe, without the owner's wallet. The user first creates or selects the new Safe. Then:
  1. `signSafeRequestWithdraw` to the new Safe, for the smaller of the balance and the new Safe's room under its cap. Wait. Send now. Repeat while more remains and the new Safe has room.
  2. `signSafeRequestClose` with the new Safe as successor. Wait. Send now.
  3. Forward what is left, as below.
  The page shows the line "Move, note" of section 7.3 before step 1. The rule of section 5.5 on entries that hold a nonce applies to each request of steps 1 and 2.
- Close to another address, without the owner's wallet: `signSafeRequestClose`, the wait, then `execute()`. The same rule applies.
- Before any close the page shows that closing cannot be undone and names the address that will receive everything, now and later.
- After closing. The Safe page shows the Safe as closed, with its successor and the line "Closed Safe" of section 7.3. It never shows the Safe's address for deposit. It offers only `forward`: for the native coin, `safeForwardCall` with `amount: null`, which sends the smaller of the balance and what the successor accepts (`forward_amount`). When the successor accepts nothing now, the page says so with the sentence of `successor_full`. Anyone can call `forward`. `close`, `execute` and `forward` run on source A alone when no host of `rpcUrls` answers and agrees with it (section 5.4).

#### 5.6.8 Find a Safe again (device lost)

What the 24 words restore: the Niscoa account and **every Safe key**, at every index.
What they do not hold: the Safe's address, the owner wallet's key, the Safe records.

1. The user restores the Niscoa wallet from the 24 words on the new device (`/app/wallet/restore`).
2. On `/app/safe/find` the user connects the Ethereum wallet that owns the Safe.
3. For each pinned deployment of the selected chain the page asks `wallet.safeCandidates` for indices from 0 upward for the connected owner, reads the code at each candidate address, and stops after 5 unused indices in a row or at index 49. Rule 4 of section 2.5 fills the indices of one deployment and owner from 0 without gaps, so this finds every Safe the app made. A Safe made with a chosen index past a gap, for example with the CLI, is found by its address (step 5).
4. For each Safe found: checks 1 to 8 for an open Safe, 1 to 7 for a closed one, then a new `SafeRecord` with an empty `sent`. When no host of `rpcUrls` answers and agrees with source A, checks 1 to 6 run on source A alone, with the one-source line and without the Probe (section 5.4). The Probe then runs before any deposit (section 5.6.2). A closed Safe is shown as closed with its successor (section 5.6.7).
5. If the owner wallet is gone too, the user enters the Safe address. It is public and can be found in the old wallet's history on any block explorer, or in a saved Safe details file. The page reads `state()`, `wallet.safeFind` searches for the index of the key in it, and the checks run. Without the owner wallet only the delayed path works.
6. The page shows the owner of each Safe found. A deposit is offered only as in section 5.6.2, step 2.
7. If nothing is found the page says so. It does not guess.

If the 24 words are lost, nothing restores the Safe key and the assets stay locked. If the device was stolen with an unlocked wallet, the user moves everything out with the instant path from another device at once, then closes the Safe.

### 5.7 Reasons and their sentences

Errors cross the wasm boundary as an `ErrorBody` (API 1.8). The CLI prints the same names. Every sentence follows the rules of section 7.

Contract errors. `abi::decode_revert` and the pre-checks of the `sign_*` functions give these. A Safe export throws them as `errorType`, and `safeDecodeRevert` returns them.

| Contract error | `errorType` | Sentence shown |
|---|---|---|
| `SafeClosed` | `safe_closed` | This Safe is closed. |
| `NotClosed` | `not_closed` | This Safe is still open. |
| `NotOwner` | `not_owner` | Connect the wallet that owns this Safe. |
| `DeadlinePassed`, `DeadlineTooFar` | `deadline_passed`, `deadline_too_far` | This signature ran out. Sign again. |
| `BadNonce` | `bad_nonce` | The Safe changed. Check it and try again. |
| `BadSignatureLength`, `BadSignature` | `bad_signature` | The Safe did not accept the signature. Nothing was sent. In check 10, shown for `BadSignature` only after the run with more gas also fails (section 5.5). |
| `ZeroAmount` | `zero_amount` | Enter an amount. |
| `BadRecipient` | `bad_recipient` | This address cannot be used. |
| `NotAToken` | `not_a_token` | This is not a token. |
| `InsufficientBalance` | `insufficient_balance` | The Safe holds less than that. |
| `RequestPending` | `request_pending` | A request is already waiting. Cancel it first. On the deposit screen: the line "Deposit, request waiting" of section 7.3. |
| `NoRequest` | `no_request` | Nothing is waiting. |
| `NotReady` | `not_ready` | Not ready yet. |
| `RequestExpired` | `request_expired` | This request ran out. Start again. |
| `NativeTransferFailed`, `TokenTransferFailed` | `transfer_failed` | The payment failed. Nothing left the Safe. |
| `CapExceeded` | `cap_exceeded` | This would pass the limit of [x] ETH. |
| `Reentrancy` | `reentrancy` | This call was refused. Nothing left the Safe. |
| `SafeLimitReached` | `safe_limit_reached` | No more Safes can be created here. |
| `SafeExists` | `safe_exists` | A Safe already exists at this address. |
| `ZeroKey`, `ZeroOwner`, `BadParameter` | `invalid_request` | Something went wrong. Nothing was signed. |

Check results. `setSafe` returns these in `SafeCheck.reason`. They are not thrown.

| `SafeCheck.reason` | Sentence shown |
|---|---|
| `key_mismatch` | These 24 words do not control this Safe. |
| `wrong_chain` | Switch your wallet to [network]. |
| `no_code` | No Safe exists at this address on [network]. |
| `unknown_deployment`, `verifier_changed`, `bad_state`, `address_mismatch` | This Safe failed its check. Do not send coins to it. |

Other error types of the Safe exports

| `errorType` | Thrown when | Sentence shown |
|---|---|---|
| `safe_mismatch` | `safeDepositCall`, `safeForwardCall` or a `signSafe*` export is called before `setSafe` returned `matches: true` for that `ref` | This Safe failed its check. Do not send coins to it. |
| `clock_skew` | the observation's block time is more than 900 seconds from the signer's clock | Check the clock on your device. |
| `successor_closed` | the successor of a close is a Safe that is closed | That Safe is closed. Choose another address. |
| `successor_close_pending` | the successor of a close is a Safe with a live close request | That Safe is being closed. Choose another address. |
| `successor_refuses` | the successor has code, is not a Safe of a pinned deployment, and a simulated plain transfer to it failed | That address cannot receive ETH. Choose another address. |
| `successor_full` | a forward would pass the cap of the successor Safe, or the successor accepts nothing now | The new Safe is at its limit. Take some out of it first. |
| `invalid_request` | an argument has the wrong shape, `ttlS` is outside its range (section 5.2), return data has the wrong form, a message breaks the field rules of section 2.8, a token is passed to a wasm export, or a successor observation is not the Safe's successor | Something went wrong. Nothing was signed. |
| `entropy_failed` | the browser's random number generator failed | Signing failed. Nothing was signed. Try again. |
| `internal` | a signature did not verify before release | Signing failed. Nothing was signed. |

Page values. They never cross the worker boundary. They are TypeScript only (section 11.3).

| Value | When | Sentence shown |
|---|---|---|
| `sources_disagree` | a flow that needs two sources found no host of `rpcUrls` that agrees with source A, and at least one host disagreed (section 5.4) | Two network sources disagree. Try again later. For the Probe and both kinds of request, also: Or use the Niscoa CLI with your own network sources. |
| `no_second_source` | a flow that needs two sources, on a deployment of class `value`, found no host of `rpcUrls` that answers (section 5.4) | We cannot reach a second network source. Try again later. For the Probe and both kinds of request, also: Or use the Niscoa CLI with your own network sources. |
| `encoding_mismatch` | check 9 failed | Signing stopped. The Safe and this app disagree. |
| `simulation_failed` | check 10 failed with no contract error and not for lack of gas | This would fail on the network. Nothing was sent. |
| `out_of_gas` | check 10 failed at the call's gas limit, with `BadSignature` or with no revert data, and succeeded with a gas of 16,777,216 | This needs more gas than this app allows. Nothing was sent. |
| `wrong_chain` | `send.ts` read another chain id just before sending | Your wallet is on another network. Nothing was sent. |
| `wrong_account` | `send.ts` read another account just before sending | Your wallet changed account. Nothing was sent. |
| `wallet_rejected` | the wallet answered with EIP-1193 code 4001 | Cancelled in your wallet. |
| `wallet_unsupported` | the wallet answered with EIP-1193 code 4200 | Your wallet cannot do this. |
| `wallet_error` | any other wallet error | Your wallet gave an error. |

The three wallet values are those of `WalletHub` (`docs/LIVE-TRADING.md` 5.4). `wrong_chain` has the meaning of the gate's value in `docs/LIVE-TRADING.md` 6.8 rule 5. After any of the page values that follow a signature of a request or a cancel, the page also shows the line "Signature still valid" of section 7.3 (section 5.5). The CLI clause of `sources_disagree` and `no_second_source` follows only the flows that the CLI performs, because the CLI has no command for create or deposit (section 5.9). It says sources, because on a deployment of class `value` the CLI needs two `--rpc` that agree for the Probe and both kinds of request.

How Rust errors become error types. The facade applies this table and nothing else.

| Rust error | `errorType` |
|---|---|
| `SafeError::Refused(reason)` | the `errorType` of that contract error, from the first table |
| `SafeError::Successor(Closed)`, `(ClosePending)`, `(RefusesPayment)`, `(Full)` | `successor_closed`, `successor_close_pending`, `successor_refuses`, `successor_full` |
| `SafeError::Successor(NotTheSuccessor)` | `invalid_request` |
| `SafeError::ClockSkew` | `clock_skew` |
| `SafeError::TtlOutOfRange`, `SafeError::AmountTooLarge`, `SafeError::BadReturnData` | `invalid_request` |
| `CryptoError::SafeMessage(_)`, `CryptoError::InvalidLength` | `invalid_request` |
| `CryptoError::Entropy` | `entropy_failed` |
| `CryptoError::SelfCheckFailed` | `internal` |
| a call for a `ref` without a passing check | `safe_mismatch` |
| `Mismatch` from `check_safe` | not thrown. Its variant name in snake_case is `SafeCheck.reason`. |

`bad_nonce`, `zero_amount` and `insufficient_balance` are also protocol reasons (API 1.8). They mean the same kind of failure. The export that threw tells which system refused.

### 5.8 Safety rails

| Rail | Where | Limits what |
|---|---|---|
| The instant path pays only the owner's wallet | contract | a hostile page, a tricked approval, a swapped recipient |
| Every other payment waits `DELAY` in public and can be cancelled | contract | a stolen phrase, a verifier forgery, a wrong recipient |
| The owner address alone can do nothing | contract | a stolen or forged wallet key |
| A separate counter for the instant path | contract | a phrase thief making the owner's signature stale |
| One request at a time, with an expiry | contract | forgotten requests that pay out months later |
| Caps on the native deposit and on the number of Safes | contract | the size of any loss in a pilot |
| Bounds on `DELAY`, `EXECUTE_WINDOW` and `SIG_TTL_MAX` in the constructor, and a floor on `DELAY` for a value deployment | contract and Rust | a deployment whose delay is zero or whose window overflows |
| The Safe builds the message itself, with chain, address, nonce, kind and deadline | contract | replay and substitution |
| A deadline at most `SIG_TTL_MAX` after the block that includes the call | contract | withheld signatures, relative to inclusion only |
| A deadline at most 12 hours 15 minutes after signing, by the signer's own clock, which the page cannot set | Rust, worker and CLI | withheld signatures, and signatures made against a forged block time or a future nonce |
| A short default deadline for delayed kinds, and a request or cancel signature that is recorded and watched until its own transaction succeeds or it dies, with no other request signed at its nonce until then | page | a request the user abandoned, in the page or in the wallet, that someone else sends |
| A live request or a close is matched to what this browser signed by its whole content, not by its nonce | page | a phrase thief whose request takes the place of the owner's and hides behind the owner's record |
| `forward` takes an amount, and the successor is checked before any close | contract and Rust | funds locked in a closed Safe by a successor that cannot take them |
| No deposit into a closed Safe or a Safe with a live request | Rust and page | new money that goes at once to a successor or pays a thief's request |
| The owner is shown and confirmed before a deposit. The CLI checks key and owner with the owner address the user copies from their own wallet app, which the page never fills in. | page and CLI | a Safe whose owner a hostile page chose |
| Cheap checks before the costly verification | contract | wasted gas on calls that cannot succeed |
| No slot is ever written from zero after creation | contract | requests that cost far more than their gas limit allows |
| No administrator, no upgrade, no pause | contract | theft or freezing through a privileged key |
| The address is computed from the user's own key and pinned code | Rust | a look-alike Safe with someone else's key |
| Checks 1 to 10 of section 5.5 | Rust and page | wrong chain, wrong key, wrong encoding, a call that would revert or run out of gas |
| The Probe before the first deposit | flow | a Safe whose key or verifier does not work |
| A small deposit and a withdrawal before more | flow | a first loss that is large |
| Typed signing, hedged, verified before release | Rust | signing the wrong bytes, a faulted signature |
| No deployment on a value network in the code | Rust | accidental use of real funds by the team or by a user |
| Two read sources at one block, spare hosts tried after a failure or a disagreement, and the exits and Find allowed on one source | page | one lying RPC endpoint hiding a request, and one failing or lying endpoint blocking the way out |
| One module sends, it sends only what a wasm export built, and it reads the wallet's chain and account just before sending | page | a page fault that sends an altered call, and coins sent on the wrong chain |
| The pause file stops new Safes and deposits in the app, never a way out (section 9.4) | page | new money flowing into a version with a known fault |
| No token approval, ever | contract and page | the approval phishing surface |
| The status lines on every Safe screen | UI | a user who does not know the code is new and unaudited |

### 5.9 CLI

The CLI is the reference signer. It uses the same Rust crates. It holds no Ethereum key and sends no transaction. It prints the call, and the user submits it in one of the supported ways below.

| Command | Does |
|---|---|
| `niscoa safe key [--index <n>]` | prints the Safe public key of that index |
| `niscoa safe address --deployment <id> --owner <address> [--index <n>]` | prints the network name and chain id of the deployment, the index, the owner it was given in EIP-55 form, and the Safe address. With the owner address copied from the user's own wallet app this is the independent check of section 5.6.2, step 4. With an owner taken from a page it proves the key only. |
| `niscoa safe status --deployment <id> --safe <address> --rpc <url> [--rpc <url>]` | reads the Safe, runs checks 1 to 6, prints key match, owner, both counters, successor, balance and any pending request |
| `niscoa safe probe --deployment <id> --safe <address> --rpc <url> [--rpc <url>]` | signs the Probe and runs `check` by `eth_call` |
| `niscoa safe sign withdraw --deployment <id> --safe <address> --rpc <url> [--rpc <url>] --amount <units> [--token <address>] [--ttl <seconds>]` | prints the signed call |
| `niscoa safe sign request-withdraw ... --to <address> --amount <units> [--token <address>]` | the same for a request |
| `niscoa safe sign close`, `sign request-close --successor <address>`, `sign cancel` | the same for the other kinds. Both closes run `check_successor` first. |
| `niscoa safe forward --deployment <id> --safe <address> --rpc <url> [--rpc <url>] [--token <address>] [--amount <units>]` | prints a `forward` call. Without `--amount`, the native amount is `forward_amount` and a token amount is its balance. |
| `niscoa safe check-deployment --file <path> --rpc <url> [--rpc <url>] --tx <hash> --tx <hash>` | the check of a deployment of section 9.1. Signs nothing. |

- `--rpc` has no default and MAY be given twice. With two sources the CLI runs the guarded read of section 5.4. A source that fails a read, also after `eth_chainId`, is dropped and the CLI goes on with the other as with one source. When the two still differ after one more read, `sign withdraw`, `sign close`, `sign cancel` and `forward` go on with the first `--rpc` alone, and every other command stops with `sources_disagree`. Whenever the CLI goes on with one source it prints "Checked with one network source." On a deployment of class `value` it refuses `probe`, `sign request-withdraw` and `sign request-close` without two sources that agree, as the page does.
- The CLI reads the chain itself before it signs, runs checks 1 to 6, 9 and 10, and refuses on any failure. Check 10 reads a failure as section 5.5 says, the run with a gas of 16,777,216 included. It passes the system clock as `now_s`, so a block time more than 900 seconds from that clock is refused with `clock_skew`.
- Test clock. A CLI built with its cargo feature `safe-dev`, which also turns on the feature `safe-dev` of `niscoa-safe`, adds to the system clock the signed number of seconds in the environment variable `NISCOA_TEST_CLOCK_OFFSET_S`, when it is set, so that snapshot tests can follow anvil's time (section 10.1). Without the feature the code that reads it is not compiled. Release builds MUST NOT enable `safe-dev`, and a CI check fails when the release binary contains the variable's name.
- `--token` takes an ERC-20 address. The CLI reads the token's code and `balanceOf(safe)` at the observation's block and passes them as `Asset::Token`, which applies the checks of section 3.9 (section 5.2). It never builds the amount 2^256 - 1.
- Default `--ttl`: 3,600 for `withdraw` and `close`, 1,800 for a request and a cancel, which the user submits by hand. The CLI prints the deadline as a date and time.
- Output: `chainId`, `from`, `to`, `value`, `gas` and `data` of the call, and a ready command line for Foundry's `cast send` with these values and `--rpc-url`, which the user completes with their own key option. With `--json` the output uses the types of section 5.3.
- Supported ways to submit: `cast send` from Foundry, with the user's own key held by `cast`, and the wallets that G9 shows to accept custom data and a gas limit of this size, listed in the release notes. No other way is supported. The exact `cast send` form is confirmed in G9 [U].
- The CLI takes no secret as an argument or an environment variable (ARCHITECTURE 3.10).

## 6. Threat model

### 6.1 Attackers and failures

| Attacker capability or failure | Can | Cannot | Mitigation and residual risk |
|---|---|---|---|
| A quantum computer that breaks elliptic curves (CRQC) | Forge the owner's wallet key and every other ordinary Ethereum key. Empty the owner's wallet and the account that pays gas. Take coins after they leave a Safe for an ordinary account. Attack Ethereum itself (section 6.2). | Take anything out of a Safe, start or cancel a request, or close a Safe. Each needs an SLH-DSA signature. | The owner address alone has no power (I2). Residual: the instant path pays the owner's wallet, which such an attacker can empty, so in that world the owner uses the delayed path to an address that is safe. If Ethereum fails, the Safe fails with it. |
| A break of SHA-256 or of SLH-DSA, or a quantum computer able to run about 2^64 hash evaluations in sequence against category 1 [E] | Forge Safe-key signatures for every Safe. All Safe keys are public in the contract code. Start delayed requests and cancel the owner's requests. | Use the instant path without the owner's wallet. | The delay and the instant exit to the owner's wallet. Residual: category 1 is the lowest category. An attacker who breaks both the Safe key and the wallet key takes everything at once. One algorithm per Safe: moving to another algorithm means moving to a new Safe. |
| A thief of the owner's wallet key, without the 24 words | Spend what is in that wallet. Pay gas. | Move or change anything in the Safe. | None needed. |
| A thief of the 24 words or of an unlocked wallet, without the owner's wallet | Start a delayed request to any address, or a delayed close. Cancel the owner's delayed requests. Move `delayedNonce`. | Use the instant path. Make an instant-path signature stale. Be paid before `DELAY` has passed. | The owner takes everything out to their wallet within `DELAY`, then closes the Safe. The page matches each live request with what this browser signed by its whole content, so a thief's request sent first at the owner's nonce shows the warning of section 7.4 (section 5.6.3). Residual: an owner who does not look for `DELAY` loses everything in the Safe. An owner who has also lost the wallet key can only cancel, and the thief can cancel the owner's requests in turn: the assets stay locked for as long as both keep paying gas. The Niscoa account of the same phrase is lost too (PROTOCOL 11). |
| A thief of both the 24 words and the owner's wallet | Everything, at once. | | None. |
| A thief of the keystore file | Guess the password offline at Argon2id cost (PROTOCOL 11). With the password: the row "thief of the 24 words". | | Password strength. |
| Whoever serves the web app, or a dependency in its bundle | Ship code that sends the phrase away at the next unlock. Create a Safe with the attacker's key, or with the user's key and the attacker's address as `OWNER`, and show its address. Show one recipient and sign another on the delayed path. Sign with any deadline and any future nonce. Ask the user's wallet to approve transactions. Make the list `sent` match its own requests, through `send.ts` or by writing `niscoa.safes.v1`, so that no warning of section 7.4 shows. | Make the instant path pay anyone but the Safe's `OWNER`. Move anything out of an existing Safe of the user sooner than `DELAY` without also controlling the owner's wallet. Read keys from a wallet it did not serve. | Open source. The strict Content-Security-Policy. The wallet worker. The delay. The CLI, built from the repository: `niscoa safe address` with the phrase and the owner address that the user copies from their own wallet app shows the right Safe address, which catches both a wrong key and a wrong owner (section 5.6.2, step 4). The page never fills in the owner of that command, because a hostile page would fill in its own and the command would print a match. This check needs the phrase in the CLI. `niscoa safe status` with the user's own `--rpc` shows the owner and any pending request. Another device running the same website does not help, because it gets the same code. Residual: a web-delivered wallet is only as honest as its host. A hostile build that takes the phrase leaves the owner `DELAY` to notice and to leave with an honest signer. A Safe whose key or owner the attacker chose is lost. A Safe with the user's key and another owner passes checks 1 to 8, so only the owner line of an honest page, or the CLI run with the owner address from the user's own wallet app, shows it. A user who runs the command with an owner copied from the page is not protected. The warnings of section 7.4 are no defence against such a host, because it can make the record match (section 5.6.3). Its delayed requests still show in the banner of an honest page, which cannot be dismissed, in `niscoa safe status` and in an outside address alert. |
| A user who enters a wrong recipient | | | The instant path has no recipient field. The delayed path shows the recipient for `DELAY` and can be cancelled. A request the user stopped is recorded and watched until its deadline, and the page signs no other request at its nonce until then. Residual: a wrong recipient that nobody notices in time. A wrong successor of a close receives everything, for ever. |
| A successor that cannot be paid: a Safe at its cap, a contract that refuses ETH, a token that blocks the transfer | Hold assets in a closed Safe until it accepts them. | Send them anywhere else. | `forward` takes an amount, so a successor that accepts part gets it in parts (I21). The app and the CLI run `check_successor` before any close and refuse a closed Safe, a Safe being closed, and a contract that fails a simulated transfer. A move to a new Safe moves the balance before the close. Residual: a successor that never accepts a payment locks what is left in the closed Safe for ever. A close signed by other software is not checked. Two closed Safes that name each other pass coins back and forth and reach no key. |
| Anyone who copies a signature | Submit a request or a cancel that the owner signed, before the owner does. It does exactly what was signed. | Reuse a signature after it was accepted. Use it on another chain, another Safe or as another kind. Use it after its deadline. Change any field. | Chain id, Safe address, kind, counter and deadline are inside the signed message, which the Safe builds itself. Residual: a chain split that keeps the chain id. |
| A submitter who withholds a signed call | Delay it until its deadline. | Keep it valid after its deadline. | The contract bounds a deadline only against the block that includes the call. The signer's own clock bounds it at signing time: an honest signer sets it at most 12 hours 15 minutes after signing, and refuses a block time more than 900 seconds from its clock (section 5.2). The page cannot set the worker's clock. The user can submit the same bytes from any account. Residual: a signature lives until its deadline. |
| Anyone who wants to waste or block | Send calls with bad signatures and pay about a million gas for each. Create Safes until `MAX_SAFES` is reached. Fill a Safe's cap with their own coins. Force ETH into a Safe past its cap, or into a closed Safe past what its successor accepts. Send dust or junk tokens to a Safe. Call `execute` or `forward` early. | Change any Safe's state with a bad signature. Take or lock anything. Make a pending request unexecutable, other than by the signed recipient refusing payment. | Failed checks change no state. No loop over assets. `execute` and `forward` do only what was signed or fixed at closing. `forward` takes an amount, so forced ETH cannot block it. Residual: a used-up `MAX_SAFES` blocks new Safes from that factory. Coins that others send in are the owner's to take out. |
| A verifier fault that accepts a forgery | The same as a break of SLH-DSA: delayed requests against every Safe at once, with no key stolen. | Use the instant path. | Official vectors, differential tests against two implementations, the audit, the caps, the delay. Owners leave by the instant path, where their real signatures still verify. Residual: the contract cannot be patched or paused. Owners who do not hear within `DELAY` lose what the Safe holds, up to the cap. |
| A verifier fault that rejects valid signatures | Nothing by will. If every signature is rejected, every Safe is locked for ever. If some are rejected, signing again gives a new signature. | | The Probe before the first deposit. The small deposit and withdrawal. At least 100,000 valid signatures in the differential test. Worst-case tests. Residual: a rejection that only rare inputs reach. |
| A fault in the Safe or factory code outside the verifier | Depends on the fault. In the worst case every Safe is emptied or locked. | | Small code, the invariants of section 3.12 under fuzzing, the audit, the caps. Residual: no patch is possible. This is the largest real risk today. |
| A fault in the Rust signer or the wallet | Derive a key that differs between versions, which locks a Safe until the old code is used again. Sign a message that is not what the user meant. | Sign bytes that the Safe does not rebuild itself. | Frozen vectors for derivation and encoding. Self-verification. Checks 5, 9 and 10 of section 5.5. Residual: a wrong intent that is encoded correctly. |
| A lost wallet key | | | The delayed path needs the Safe key only. |
| Lost 24 words | | | None. The assets are locked for ever. Nobody can reset a Safe. This is the price of no custody and is on the first screen. |
| A lying or failing RPC endpoint | Hide a pending request. Show a false balance. Make checks fail. Learn which Safe a network address asks about. Submit a delayed-path signature it saw in check 10, also one the user then declined or cancelled in the wallet, until its deadline. Give a false block time or nonce to the CLI. | Change the Safe address, which is computed locally. Forge a transaction. Gain anything from a Probe signature. Move the signer's clock. | Two read sources that must agree, with spare hosts tried after a host that fails a read or disagrees. The exits, and Find without the Probe, run on the wallet's source alone when no host answers and agrees with it, so a lying or failing host cannot block them (section 5.4). The CLI with two `--rpc`. The default deadline of 600 seconds for delayed kinds, and the line and the watch for a stopped signature (section 5.5). A block time more than 900 seconds from the signer's clock is refused. Residual: a lying or failing wallet provider can make the exits fail, and every host lying or down stops create, deposit, the Probe and requests on a value deployment. The CLI with the user's own `--rpc` is then the way out. A declined request that someone sends and that nobody cancels pays out after `DELAY`. |
| A wallet on another chain than the app expects | Send a deposit or a call on the wrong chain, if the app did not check. | | `SafeTx` carries the chain id. `send.ts` reads the wallet's chain and account just before sending and passes `chainId` to the wallet (section 5.4). Residual: coins sent from outside the app to the Safe address on a chain with no pinned deployment cannot be signed for. They can be reached only if the same verifier and factory are placed at the same addresses on that chain and a deployment is pinned (section 3.3). Otherwise they are lost. |
| A chain reorganization | Remove or reorder a transaction that the page has seen. | | The finality rule of section 5.4. |

### 6.2 Outside the Safe's control

The Safe's signature does not help with anything in this table.

| Layer | Rests on today | What can go wrong |
|---|---|---|
| Ethereum consensus | BLS12-381 validator signatures and KZG commitments. Neither is post-quantum. [S] https://pq.ethereum.org/ | Forged validator signatures, a halt, a rollback, an emergency fork. The Safe's record lives or dies with the chain. |
| The rules of the chain | Decided by Ethereum's developers and validators | A fork can change gas prices, limits or account rules. A higher price makes withdrawals dearer. A chain split that keeps the chain id makes signatures valid on both sides. |
| The account that pays gas | ECDSA | Its own balance can be stolen. Nothing in the Safe is exposed by that. |
| The recipient of a withdrawal | usually an ordinary ECDSA account | Coins that have left a Safe are only as safe as the account they went to. |
| Tokens with administrators | For example USDC: an administrator can replace the token's code, a blacklister can freeze an address, a pauser can stop all transfers. All are ordinary keys. [S] https://github.com/circlefin/stablecoin-evm/blob/master/doc/tokendesign.md | The issuer, or a thief of its keys, can freeze the Safe's address or change balances. |
| Wrapped and bridged assets | A custodian or a bridge contract holds the real asset | A loss at the custodian or the bridge makes the token worthless. |
| A rollup, if one is ever used | The upgrade keys of a security council, a sequencer, a proof system, a bridge on mainnet | The rules can be changed or the bridge drained. |
| Public RPC endpoints | Free services that promise nothing, listed in `rpcUrls` of each deployment. Their terms were not all read (section 12, item 9). | An outage, a rate limit, a change of CORS, a new key requirement or a false answer. A host that fails or disagrees is replaced by the next one. When every host fails or disagrees with the wallet's own provider, taking out to the owner's wallet, close, cancel, execute, forward and finding a Safe again still run on that provider, and on a value deployment create, deposit, the Probe and both kinds of request stop. When the wallet's provider fails too, the CLI with the user's own `--rpc` works. |
| The user's device and browser | The operating system, the browser, extensions | Malware reads the phrase or changes what is signed. Malware can also change the device clock. |
| SHA-256 | | It is the assumption. If it breaks, the Safe breaks. |

### 6.3 What remains at risk, in plain words

1. The code is new and unaudited. A fault in the verifier or the Safe can lose everything in every Safe, and nobody can stop or fix it.
2. Whoever has the 24 words and the owner's wallet has everything.
3. Whoever has only the 24 words wins unless the owner looks within `DELAY`.
4. Lost words mean locked assets, for ever.
5. A changed website can steal the phrase or point a user at a Safe whose key or owner is someone else's.
6. Ethereum itself is not post-quantum. A Safe is not safer than its chain.
7. Category 1 is the lowest NIST category.
8. A closed Safe pays only its successor. If the successor never accepts a payment, what is left stays in the closed Safe.
9. A request or a cancel that the user signed and then declined, or cancelled in the wallet, can still be sent by others until its deadline. A request that the user signed just before the tab closed or the browser failed is not recorded. The page does not know of it and lets the user sign a new request while the old one can still be sent.
10. Coins sent to a Safe address on another chain, from outside the app, may be lost.

## 7. The sentences users see

Rules for every sentence in this section: it stands alone, it uses very simple words, and it contains no em dash and no semicolon. A value in square brackets is filled in from the deployment record or the chain. No other wording may be used for these points without a change to this section.

### 7.1 Status lines

Shown at the top of every Safe screen. They cannot be dismissed.

| Stage | Lines |
|---|---|
| Local chain and Sepolia | Test network. These coins have no value. |
| | New code. Not audited. |
| | Do not send real coins to this address. |
| A pilot, by the owner, after the audit | Audited by [firm] on [date]. Read the report: [link]. |
| | An audit lowers risk. It does not remove it. |
| | Limit: [x] ETH per Safe. |

### 7.2 What a Safe is, what it protects and what it does not

Shown before a first Safe is created and on the create screen.

What it is

1. A Safe holds your coins on Ethereum.
2. Taking coins out needs your Safe key.
3. Your Safe key is made from your 24 words on your device.
4. Niscoa has no key. Niscoa cannot move, freeze or recover your coins.
5. Nobody can change the Safe's code.

What it protects

6. A thief with your wallet key cannot take coins out of your Safe.
7. This still holds if a quantum computer breaks wallet keys.

Two ways out

8. To your own wallet: at once. Needs your wallet and your Safe key.
9. To any other address: after [7 days]. Needs your Safe key. You can cancel during the wait.

What it does not protect

10. If someone gets your 24 words, they can start a withdrawal. You have [7 days] to move your coins to your wallet.
11. If they also control your wallet, they can take everything at once.
12. If you lose your 24 words, your coins stay locked. Nobody can unlock them.
13. The wait only helps if you look. Niscoa does not watch your Safe.
14. The code may have faults. A fault could lose your coins.
15. A Safe does not protect Ethereum. If Ethereum fails, a Safe cannot help.
16. This website could be faked or changed. Before a large deposit, check your Safe address with the Niscoa CLI. Use your wallet address from your wallet app, not from this website.
17. Coins you take out are only as safe as the wallet they go to.
18. Creating a Safe and every withdrawal cost a network fee. Creating costs the most. Fees can be high when Ethereum is busy.
19. Everything in a Safe is public: its address, its balance and every withdrawal.
20. Later, for a token: The issuer of this token can still freeze or change it.

### 7.3 Sentences in the flows

| Place | Text |
|---|---|
| Create, button | Create Safe |
| Create, labels | Network. Owner wallet. Safe address. Wait for other addresses. Limit. |
| After creation, while checking | Checking your Safe. |
| Check passed | Safe checked. |
| Check failed | This Safe failed its check. Do not send coins to it. |
| Save details | Save your Safe details. They are not secret. |
| Owner, check | This Safe pays out at once only to [address]. Is this your wallet? |
| Deposit, first time | Send a small amount first. Take it out. Then send more. |
| Deposit, always | Send only [ETH] on [Sepolia]. Anything else sent here can be lost. |
| Deposit, limit | Limit: [x] ETH per Safe. |
| Deposit, limit note | The limit stops normal deposits. Coins forced in and tokens can pass it. |
| Deposit, tokens | Tokens sent here can only be taken out with the Niscoa CLI. |
| Deposit, check with the CLI | Before a large deposit, run this with the Niscoa CLI: [command]. Put in your wallet address. Copy it from your wallet app, not from this page. It must show [address] on [network]. |
| Deposit, outside the app | A withdrawal from an exchange to a Safe may fail. Send from your own wallet. |
| Deposit, request waiting | A request is waiting. Deposits stop until it ends. |
| Waiting for the chain | Waiting for the network. |
| Take out, title | Take out to your wallet |
| Take out, while signing | Signing. This can take a few seconds. |
| Take out, then | Confirm in your wallet. Your wallet shows the fee. |
| Other address, title | Send to another address |
| Other address, note | This waits [7 days]. You can cancel during the wait. |
| Pending banner | Withdrawal waiting. [amount] to [address]. Ready on [date]. |
| Pending close banner | Close waiting. Everything goes to [address]. Ready on [date]. |
| Pending, when ready | Ready. Send now. |
| Pending, expired | This request ran out. Nothing was sent. |
| Signature still valid, request | This request can still be sent until [time]. If it appears, cancel it. |
| Signature still valid, request failed | Your request failed. It can still be sent until [time]. If it appears and you do not want it, cancel it. |
| Signature still valid, cancel | This cancel can still be sent until [time]. |
| Signature still valid, wait | You can sign a new request after [time]. |
| Signature still valid, send again | Send again |
| Not the owner's wallet | This wallet does not own the Safe. You can still send with the [7 days] wait. |
| Close, note | Closing cannot be undone. Everything in this Safe goes to [address], now and later. |
| Move, title | Move to a new Safe |
| Move, note | First your coins move to the new Safe. Then this Safe closes. Each step waits [7 days]. |
| Closed Safe | This Safe is closed. Anything sent here goes to [address]. |
| Forward, button | Send [amount] to [address] |
| Find, title | Find my Safe |
| Find, step | Connect the wallet that owns the Safe. |
| Find, no wallet | No wallet? Enter the Safe address. |
| Find, nothing | No Safe found. |
| One read source | Checked with one network source. |
| Network down | We cannot reach the network. |
| Network down, CLI | You can use the Niscoa CLI instead. |

### 7.4 Warnings

| When | Text |
|---|---|
| A request this browser did not send (section 5.6.3) | Did you start this? If not, take your coins out to your wallet now. Without that wallet, cancel it. |
| A request this browser stopped has appeared | You stopped this request, but someone sent it. Cancel it now. |
| A request this browser signed has appeared | You signed this request. Niscoa cannot confirm it was sent from here. Your wallet may have sped it up. If you do not want it now, cancel it. |
| A close this browser did not send | Did you close this Safe? If not, someone else can sign for it. |
| The phrase screen of an account that has a Safe | These 24 words also open your Safe. |
| Before the 24 words are confirmed, when a Safe is planned | Write the 24 words on paper. Without them your Safe stays locked. |
| A deployment of class `value`, later | Use only what you can lose. |

### 7.5 About NIST

Shown wherever the algorithm is named. Not shown before gate rows G1 to G3 pass. With line 2 of section 7.6, this is the only wording about NIST that users see (section 2.3).

1. Withdrawals need an SLH-DSA signature. NIST published SLH-DSA as the standard FIPS 205.
2. Parameter set SLH-DSA-SHA2-128s. Security category 1, the lowest of five.
3. NIST has not reviewed, tested or approved Niscoa or the Safe.

### 7.6 The short version

For a card or a list entry, three lines. Line 2 is not shown before gate rows G1 to G3 pass. Until then the card shows lines 1 and 3 only.

> Only your key opens it. Niscoa has no key.
> Uses a NIST signature standard. Not reviewed by NIST.
> New code. Not audited. Test network only.

## 8. The prototype gate

Nothing beyond the prototype is built until every row of section 8.2 passes. The results replace the estimates in sections 4 and 5 of this document.

### 8.1 What the prototype is

| Part | Content |
|---|---|
| Rust | `niscoa-crypto`: the Safe key types, the derivation, `SafeMessage`, `sign_safe_message`, `verify_safe_message`, and the vectors `safe/derive-info`, `safe/keys`, `safe/message`, `safe/kat`, `safe/reject`. |
| Verifier | `SlhDsaSha2128sVerifier` and its test harness contract. |
| Safe | The Safe and the factory, complete enough to measure every call of section 4.4. |
| Harness | A Rust EVM inside `cargo test` that loads the compiled contracts. The contract test suite on a local chain. A page that times key generation, signing and verification inside a dedicated worker. |

The prototype uses no real funds, no real phrase and no API key. Rows G9 to G12 MAY use a Sepolia deployment of the prototype contracts. Not built before the gate: the web flow, the wasm exports, the CLI commands.

### 8.2 Pass or fail

| Id | What is shown or measured | Pass | If it fails |
|---|---|---|---|
| G1 | Official vectors, verification (section 3.14) | The contract, `slh-dsa` and `fips205` give the expected result on every case in scope. The skipped cases are listed and are all pre-hash. | Stop. No claim about FIPS 205 may be made. |
| G2 | Official vectors, signing (section 3.14) | Both Rust signers reproduce every deterministic case. The contract accepts every expected signature. | Stop. |
| G3 | Differential tests against the second implementation (section 3.14) | At least 100,000 valid and at least 100,000 invalid inputs. Zero disagreements between the contract, `slh-dsa` and `fips205`. | Stop. One disagreement is a failure. |
| G4 | Encoding | `messageOf` equals the Rust encoding on at least 10,000 random field sets and on `safe/message`. The signature of `safe/kat` verifies on chain. | Stop. |
| G5 | Gas of one verification, under Osaka rules and under Amsterdam rules: mean, 99th percentile, largest seen, and the theoretical maximum from the harness | Mean at most 850,000. Theoretical maximum at most 1,500,000. | Stop. Section 4 is rewritten with the measured numbers and the owner approves the cost again before anything else is built. |
| G6 | Gas of each whole call, under Osaka rules and under Amsterdam rules: `withdraw` of the native coin and of a mock token, `close`, `requestWithdraw` of the native coin and of a mock token, `requestClose`, `cancel`, `execute` of each kind to an account that exists and to a new account, `forward` to an account and to a Safe, `createSafe`, a deposit. Gas to deploy the verifier and the factory through the deployer of EIP-7997. On Sepolia, the same calls, which also show whether Sepolia runs EIP-8037 with the values of section 4.3. | For each signed call under each rule set: mean at most 1,100,000, and theoretical maximum at most its limit in `GasLimits` (section 4.4) divided by 1.1. `createSafe` under Amsterdam rules at most the ceiling the owner approves (owner decision 16, proposed 8,000,000). The deployment of both contracts under Amsterdam rules at most the ceiling the owner approves (proposed 40,000,000). The measured maximum of each signed call plus 10 percent, rounded up to a multiple of 10,000, replaces its value in `GasLimits`. | As G5. If only `createSafe` or the deployment fails, the owner decides between a smaller Safe and owner decision 15 before anything else is built. |
| G7 | Size of each contract's runtime code | The verifier and the factory each at most 24,576 bytes, today's limit [S]. The design does not rely on EIP-7954. `NiscoaSafe` at most `S_max = floor((C - O) / 1,530) - 120` bytes, where `C` is the `createSafe` ceiling of G6 and `O` is the measured Amsterdam gas of `createSafe` without the `(120 + size) x 1,530` of the new account and its code. With the proposed ceiling and `O` near 620,000 [E], `S_max` is about 4,700 bytes. | Restructure. Measure again. |
| G8 | Time to derive a key, sign and verify inside a dedicated worker. Laptop: Chrome, Firefox and Safari on one arm64 laptop. Phones, proposed: a Google Pixel 6a with Chrome and an iPhone SE (3rd generation) with Safari. The owner MAY name other models before the run. Each browser is the stable release of the day of the run. The record names each device, operating system version and browser version. | Signing takes at most 10 seconds on every device tested. The page thread stays responsive while the worker signs: in Chrome, no long task above 50 ms in a `PerformanceObserver` of type `longtask`. In a browser without that type, no gap above 100 ms between two `requestAnimationFrame` callbacks. Each figure is the worst of 10 signatures. The measured numbers replace the Node figures in section 5.3. | The numbers go to the owner. The signing step of the flow and its sentence are redesigned before the web flow is built. |
| G9 | Real wallets with test keys send a `withdraw` at its gas limit (about 8,000 bytes of data, 1,870,000 gas) and a `requestWithdraw` at its gas limit (1,900,000 gas). At least MetaMask and one open-source wallet. For each wallet: whether it refuses a transaction whose `chainId` differs from its current chain. The output of `niscoa safe sign withdraw` and `sign request-withdraw` sent with Foundry's `cast send` and a test key, and with each wallet that offers a field for custom data. A person runs this row. | Each wallet shows a confirmation, sends, and the transaction is included. The fee display, every warning and the `chainId` behaviour are recorded. `cast send` sends the CLI output unchanged and it is included. The exact `cast send` command line is recorded and becomes the one the CLI prints. | A wallet that fails is listed as not supported for the Safe. If no wallet passes, stop. If `cast send` fails, the CLI's output is redesigned before stage 1. |
| G10 | `eth_call` of `check` and of a simulated `withdraw` at its gas limit, through each wallet of G9 and through the source B endpoint. An `eth_call` of a plain transfer of 1 wei with `from` set to a contract that holds a balance (the check of the successor, section 5.6.7). | All calls succeed on source B and on at least one wallet's provider. | If only source B works, checks 8 to 10 and the successor check use source B. If neither works without a key, stop: the owner decides, because the design must not need a paid provider. |
| G11 | The block tag `finalized` on both read sources | Both answer it. | The finality rule of section 5.4 is redesigned. |
| G12 | The deployer of EIP-7997 at `0x4e59b44847b379578588920cA78FbF26c0B4956C` on Sepolia and on Ethereum mainnet, checked by reading its code with `eth_getCode` only | The same code exists at that address on both. The deploy script uses that address. The verifier and factory addresses on the local chain, deployed through the same code, equal the predicted ones. | The cross-chain property of section 3.3 is removed from this document. Each Safe is then valid on one network only, which the UI states in any case. |
| G13 | Reproducible build with pinned tools: the Foundry version, the compiler version and settings, the Rust EVM library and its licence | Two clean builds give byte-identical creation code. The committed artifact matches. | Stop. An audit needs a reproducible build. |
| G14 | Invariants I1 to I12 and I21 under Foundry's invariant fuzzing on the prototype Safe, with mock tokens and a helper that forces ETH | No violation in 10,000 runs of depth 200 for each invariant, with a random seed that is recorded. Every pull request also runs 256 runs of depth 100 with a seed derived from the commit. A seed that ever fails is kept as a fixed test. | Stop. |

A row passes only with its evidence committed: the test, its output and the tool versions. A passed gate allows the work of stage 0 and stage 1 (section 9). It allows nothing on a network that carries value.

## 9. The staged path

Four stages. Each has a condition to leave it. A stage never starts before the condition of the stage before it is met. Stages 0 and 1 use no real funds. Stages 2 and 3 are decided, paid for and carried out by the owner alone. Every move onto a network that carries value is the owner's decision and nobody else's.

### 9.1 Stages and the condition to leave each

| Stage | What runs | Money | Who | Condition to leave |
|---|---|---|---|---|
| 0. Local chain | The prototype of section 8, then the full contracts, the Rust crates, the wasm exports, the web flow and the CLI, all against anvil. A mock token for each behaviour of section 3.9. | None | The team, its agents included | Every row of section 8.2 passes. Every test of sections 10.1 to 10.4 and 10.6 passes in CI. Every invariant of section 3.12 has a test. Every row of section 6.1 has a test or is named in section 10.8. Every open item of section 12 whose "Before" column says "gate", "the web flow" or "stage 1" is closed. |
| 1. Sepolia | A deployment pinned in `deployments::pinned()` with class `test`. The full web flow with a connected wallet that pays test gas. The status lines of section 7.1 on every screen. | Test coins only | The team. Sends on Sepolia are made by a person, or by a run the owner starts with the owner's test wallet (section 10.5). | The signed message, the derivation, the contracts and the vectors are frozen and tagged. An internal review of the frozen commit is written down. Several weeks of use on Sepolia with no critical finding, for a length the owner sets. Each flow of section 5.6 has been done by a person on Sepolia. Two clean builds give the committed bytecode (G13). Every open item of section 12 whose "Before" column says "stage 2" is closed. |
| 2. Independent audit | One frozen commit: the verifier, the Safe and the factory, the Safe code of `niscoa-crypto`, `niscoa-safe`, the Safe exports of `niscoa-wasm`, the Safe commands of the CLI, and the flow code that builds and sends calls | None | Auditors chosen and paid by the owner (section 9.3) | The report is public. Every finding is fixed, or accepted in writing by the owner. The auditors have reviewed the fixes. The Sepolia deployment passes `niscoa safe check-deployment` against the audited build (rules below). |
| 3. Capped pilot | One network that carries value, chosen by the owner. The native coin only in the app. Every visitor of a build that pins the deployment sees it. | Small. Capped in the contract. | The owner alone | Not a stage with an exit. It runs under the conditions of section 9.4 until the owner ends it. |

Anything wider than stage 3, such as higher caps, tokens or more networks, is a new owner decision. It needs months without an incident and a second review by a different team or a public contest first.

Rules

- No agent of the team, no CI job and no script in the repository deploys to, sends on, or holds a key for a network that carries value.
- The code holds no deployment of class `value` until stage 3 begins. Adding one is a pull request reviewed by a person and approved by the owner, after the condition of stage 2 is met.
- The deployment script in `contracts/script/` refuses any chain whose id is not in `contracts/deploy-chains.json`. The committed file lists 31337 and 11155111 only. It sends through the deployer of EIP-7997 (section 3.3).
- Every deployment has a deployment file `contracts/deployments/<deployment id>.json`, reviewed by a person. It holds: the chain id, the deployer address, the salt (32 zero bytes), and for the verifier and then the factory the exact calldata for the deployer (the salt, then the creation code from the committed artifact, then for the factory its ABI-encoded constructor arguments: `VERIFIER`, `DELAY`, `EXECUTE_WINDOW`, `SIG_TTL_MAX`, `NATIVE_CAP`, `MAX_SAFES`), the expected address, and the expected Keccak-256 of the runtime code. The expected runtime hash is found by running the same calldata through the same deployer code on a local chain. A test in `niscoa-safe` rebuilds every deployment file from the artifacts and the parameters of its deployment record and fails on any difference. The deployment record's `factory_code_hash` and `verifier_code_hash` equal the file's.
- Stage 3 procedure. The deployment file for the value network is merged first, by the pull request that adds the deployment of class `value`, after the condition of stage 2 is met. The owner then sends the two transactions by hand from the owner's own wallet, each to the deployer, with the file's calldata and no value. No script, no agent and no CI job sends them. A slip in a constructor argument cannot be fixed afterwards, so the owner compares the calldata in the wallet's confirmation with the file before sending.
- The check of a deployment. `niscoa safe check-deployment` reads, from two sources, the input of each deployment transaction and the code at each expected address. It passes only when each input equals the file's calldata byte for byte and Keccak-256 of each runtime code equals the file's expected hash. The app shows no deployment of class `value` before this check has passed and its output is committed.

### 9.2 Reasons to stop or go back

| Event | Action |
|---|---|
| A critical finding in the verifier, the Safe or the factory | Stop. In stage 3, the emergency plan of section 9.4. A fixed version is a new verifier or a new factory and starts again at stage 0 for the changed code. |
| One disagreement in the differential tests | Stop until it is explained. If the contract is wrong, as the row above. |
| A frozen vector changes | Stop. A changed derivation or encoding is a new version with a new label or a new ctx. |
| New guidance from NIST on SLH-DSA, or a published attack on SHA-256 or on SLH-DSA | Stop and review section 2 before going on. |
| A compromise of the web build, the repository or a dependency | Stop. Pause file in stage 3. Rebuild from a reviewed commit. |
| A security advisory for `slh-dsa`, `fips205` or another crate on the signing path | Stop until it is assessed. |
| A fork that changes gas prices so that G5 or G6 no longer passes, for example a SHA-256 repricing like EIP-7667 | Measure again. The owner decides whether to go on. |
| Legal advice against | Stop before stage 3, or end stage 3 with the emergency plan. |

### 9.3 The audit

The audit is the one cost that cannot be avoided before real funds. Stages 0 and 1 cost nothing but test gas.

Scope. Three different skills are needed:

| Part | Skill | Content |
|---|---|---|
| The verifier | Cryptography and EVM assembly | `SlhDsaSha2128sVerifier` against FIPS 205, every length and bounds check, memory handling, the worst case of section 4.2 |
| The Safe and the factory | Solidity | the rules of sections 3.2 to 3.12, the invariants, the token behaviours, reentrancy |
| The signer | Rust and cryptography | derivation, `SafeMessage`, `sign_safe_message`, `check_safe`, the pre-checks of the `sign_*` functions, ABI encoding, the wasm boundary, the CLI commands. The bug that signs the wrong thing lives here. |

- The auditors MUST have reviewed post-quantum signature code before.
- They receive this document, the frozen commit, the invariants with their fuzzing harness, the vectors, the differential test harness, the gas reports and the threat model.
- Deliverables: findings by severity, a review of the fixes, and a public report that names the commit and the code hash of each contract.

Cost [E]. The only public figures found are audit vendors' own marketing pages, which are claims and not quotes [U]: 5,000 to 250,000 US dollars per engagement across the market, most DeFi audits 25,000 to 100,000, and a re-audit pass 5,000 to 20,000 (https://sherlock.xyz/post/smart-contract-audit-pricing-a-market-reference-for-2026), and a network of selected researchers at 32,000 to 48,000 per week (https://www.spark.money/tools/crypto-smart-contract-audit-cost-comparison). No price from a top cryptography firm was found [U]. A review of the three parts by cryptography specialists is plausibly several person-weeks: high five figures to low six figures in US dollars, plus the fix review and a bug bounty [E]. This is a reading of marketing ranges, not a quote. The owner asks at least three firms for a quote.

### 9.4 The capped pilot

Whether stage 3 happens, on which network and when, is the owner's decision alone. Every condition below MUST hold before the owner deploys.

1. Stage 2 is complete. The deployment follows the stage 3 procedure of section 9.1, and `niscoa safe check-deployment` has passed before the app shows it.
2. `NATIVE_CAP` and `MAX_SAFES` are set by the owner (section 13, item 7). The app shows the line "Deposit, limit note" of section 7.3: a contract cannot cap forced ETH or tokens sent directly.
3. The native coin only in the app. The wasm exports refuse a token. A token sent by mistake is taken out with the CLI (section 5.9), and the app says so with the line "Deposit, tokens" of section 7.3.
4. `DELAY` and `EXECUTE_WINDOW` are the values the owner set (section 13, item 8).
5. A public bug bounty, funded by the owner, with its terms published before deployment.
6. A written emergency plan for "a fault is found". The contracts have no pause key, so the plan can only: publish the pause file so that the app offers no new Safe and no deposit, tell users on the status lines, in the repository and on every channel the owner has, give the exact steps to leave by the instant path, and stop offering the version. It never asks for a phrase. It never asks anyone to send coins anywhere but to their own wallet. The plan states how long harvested signatures live. A signature made by an honest build of the app or the CLI is dead at most 12 hours 15 minutes after it was made (section 5.2), and a delayed one made by the app at its default deadline is dead at most 25 minutes after it was made. A build served by a compromised host can sign with any deadline and any future nonce, and such a signature becomes valid when the chain's time comes within `SIG_TTL_MAX` of its deadline. So after a compromise of the web build, the plan treats every phrase used with it as known: owners take everything out by the instant path and close the Safe.
7. The status lines of section 7.1 for a pilot, with the audit firm, the date and the report link.
8. A lawyer has answered the questions of section 13, item 11.
9. Every visitor of a build that pins the value deployment sees the pilot. The waitlist of `docs/LIVE-TRADING.md` 8 is not used for the Safe: it keeps only an email address, has no lookup, and its privacy page promises one use. The factory is public and anyone can call it directly. The pilot MUST NOT be described as closed. Invitations would first need a change to `docs/LIVE-TRADING.md` 8 and its privacy page, and a mechanism specified in this document (section 13, item 7).
10. The pause file `/live.json` (`docs/LIVE-TRADING.md` 3.4) gains the key `safe` (section 12, item 14). When it is `false`, or the file is missing, cannot be parsed or has another `v`, the app offers no create and no deposit on a deployment of class `value`. Withdraw, request, cancel, execute, close, move, forward and find work whatever the file says. The file can only pause.
11. Every open item of section 12 whose "Before" column says "stage 3" is closed.

## 10. Test plan without real funds

Rules for every test

- No test uses real funds, a real phrase, a real private key or an API key. Every phrase and key in a test is made fresh by the test, or is a fixed test value in the repository that is marked as one.
- anvil's default accounts come from a public mnemonic [S] https://getfoundry.sh/anvil/overview . Tests make a fresh random key for each run and fund it with `anvil_setBalance`.
- CI uses the local chain only. No CI job reaches Sepolia or any public endpoint.
- Test ETH on Sepolia: faucets commonly need an account, a login or a mainnet balance [U]. The team's agents MUST NOT sign up for a faucet or any other service. The owner MAY fund one test wallet whose seed lives only in the owner's local development settings, never in the repository.

### 10.1 Rust

| Crate | Kind | Content |
|---|---|---|
| `niscoa-crypto` | Vectors | `safe/derive-info`, `safe/keys`, `safe/message`, `safe/kat`, `safe/reject` (section 11.1). |
| `niscoa-crypto` | Official vectors | ACVP `SLH-DSA-sigVer-FIPS205` and `SLH-DSA-sigGen-FIPS205` for SLH-DSA-SHA2-128s through `slh-dsa` and `fips205` (G1, G2). |
| `niscoa-crypto` | Differential | Against `fips205`: the same public key from the same seeds, signatures that verify in both directions, malformed keys and signatures rejected by both. Extended from SLH-DSA-SHA2-256s to SLH-DSA-SHA2-128s. |
| `niscoa-crypto` | Unit | A failing `Entropy` gives an error and no signature. A Safe signature fails under every other kind, every ctx of PROTOCOL 3.2 and `niscoa/recover/v1`, and the reverse. `SafeMessage::validate` rejects each broken field rule of section 2.8. `Debug` of `SafeSecret` prints only the type name. |
| `niscoa-crypto` | Property | `encode` equals a reference ABI encoder written in the test for random field sets. Two different messages never encode to the same bytes. |
| `niscoa-types` | Property | `U256` text round trip, its limits and its checked arithmetic. `EvmAddress` accepts lower case and correct EIP-55, and rejects every other spelling. |
| `niscoa-safe` | Vectors | `safe/address`, `safe/calldata`, `safe/state-decode`, `safe/events` (section 11.1). |
| `niscoa-safe` | Property | For random observations, `check_safe` accepts exactly when checks 1 to 6 hold. Each `sign_*` refusal names the error that the contract gives for the same call (checked in section 10.2). Deadline arithmetic never overflows. Every deadline is at most `now_s + 900 + ttl_s`. |
| `niscoa-safe` | Unit | A block time 901 seconds from `now_s`, in either direction, gives `ClockSkew`, and 900 is accepted. `ttl_s` above `sig_ttl_max_s` gives `TtlOutOfRange`. `check_successor` gives each result of section 5.2 for an account, an open pinned Safe, a closed Safe, a Safe with a live close request, a contract that accepts a plain transfer and one that does not. `abi::deposit` refuses a closed Safe, a live request and an amount above the cap. `forward_amount` is the smaller of balance and room, and `Successor(Full)` at room 0. `abi::decode_message` accepts the 320 bytes of the vector and refuses 319 and 321 bytes, an offset other than 32 and a length other than 256. `validate` refuses each bound of section 3.2 one past its edge, a value deployment below `VALUE_MIN_DELAY_S` and a value deployment with one host. Every `TxRequest` carries the deployment's chain id. |
| `niscoa-safe` | Artifacts | A fresh contract build equals the committed artifact. |
| `niscoa-wasm` | Native and `wasm-bindgen-test` | JSON shapes of every Safe type against golden files. The error mapping of section 5.7. `safeDepositCall`, `safeForwardCall` and `signSafe*` before a passing `setSafe` throw `safe_mismatch`. A token passed to an export gives `invalid_request`. `nowMs` reaches `niscoa-safe` as whole seconds. Every call after `lock` fails. A number above 2^53 - 1 is refused. |
| `niscoa-wasm` | Build | The release package with the Safe exports stays within the size budget of ARCHITECTURE 3.9 (section 12, item 11). `safe-dev` is off. |
| `niscoa-cli` | Snapshot | The `safe` commands against a local chain, built with the feature `safe-dev`. Refusal without `--rpc`. Refusal on each failed check. Two `--rpc` that agree. Two that disagree: `sign request-withdraw` stops with `sources_disagree`, and `sign withdraw` goes on with the first and prints "Checked with one network source.". A second `--rpc` that answers `eth_chainId` and fails a later read: the CLI goes on with the first. One `--rpc`: the one-source line. `safe address` prints the network, the index, the owner it was given and the address, and a different owner gives a different address. With the local deployment record of section 10.4 whose `GasLimits.withdraw` is too low for the verification, `sign withdraw` gives `out_of_gas`. `--token` with a mock token: a withdrawal, a request, a token without code, an amount above the balance. `forward` with and without `--amount`. `status` prints the owner. `check-deployment` passes on a local deployment and fails on a changed constructor argument and on changed code. |
| `niscoa-cli` | Clock | A block time 901 seconds from the system clock gives `clock_skew`. Snapshot tests that sign after anvil time steps of more than 900 seconds in all set `NISCOA_TEST_CLOCK_OFFSET_S` to the difference between anvil's latest block time and the system clock (section 5.9). One test signs after such a step without it and expects `clock_skew`. |
| `niscoa-cli` | Build | The release binary is built without `safe-dev`. A CI check fails when it contains the string `NISCOA_TEST_CLOCK_OFFSET_S`. |

### 10.2 The contracts inside `cargo test`

- A test crate loads the committed creation code of the three contracts into a Rust EVM. No network and no node process is involved. The library is chosen in G13.
- It runs every verifier test of section 3.14 with both Rust implementations side by side.
- It checks `messageOf` against `SafeMessage::encode`, the factory's `predict` and the created address against `safe_address`, and the return data of `state()` against `check_safe`.
- For each refusal of a `sign_*` function it makes the same call on the contract and expects the same error. For each call the Rust code accepts, it expects success.
- Every pull request runs a fixed sample of the differential tests. A scheduled job runs the full sets of at least 100,000 valid and 100,000 invalid inputs.
- Gas is measured under Osaka and Amsterdam rules where the library supports them. Otherwise the Amsterdam figures of G5 and G6 come from Sepolia, which runs Glamsterdam.

### 10.3 The contract suite on the local chain

Foundry: `forge` for tests and fuzzing, `anvil` for the local chain. Its version is pinned in G13. The studies read Foundry's documentation and source only and did not run it [U].

| Area | Tests |
|---|---|
| Function rules | Each check of section 3.6, in order, with its error. A call that reverts leaves storage, balances and events unchanged. |
| State machines | Every state of section 3.7 against every call. At `now == readyAt`, cancel first and execute first. At `readyAt + EXECUTE_WINDOW` and one second later. A request after an expired one. |
| Signatures | An accepted signature sent again gives `BadNonce`. The same key under another owner, and so another Safe, gives `BadSignature`. Another chain id (anvil `--chain-id`) gives `BadSignature`. `deadline` equal to the block time is accepted, one second earlier is refused. `deadline - now == SIG_TTL_MAX` is accepted, one more is refused. |
| Invariants | I1 to I12 and I21 under invariant fuzzing, as G14 sets. The handler calls every function with valid and invalid signatures, from the owner and from other accounts, with random time steps, deposits and forced ETH, and closes Safes to accounts, to other Safes and to contracts. I13 to I20 and I22 by targeted tests. I17 also by a disassembly of each runtime code that skips PUSH data and finds no `CALLCODE` (`0xf2`), `DELEGATECALL` (`0xf4`) or `SELFDESTRUCT` (`0xff`). |
| Storage | After the constructor and after every call, every raw slot of the Safe is read and none is zero (I22). Clearing a request writes only `pendingKind`. `state()` returns zero pending fields with no request, and zero token and amount for a close request, whatever stale values the slots hold. |
| Events | The topics and data of every event equal the vector `safe/events`. `Requested.kind` is 1 for a withdraw request and 2 for a close request. `Cancelled` carries the nonce of the cancelled request, never 0 unless that request's nonce was 0. |
| Tokens | One mock token per row of section 3.9: no return value, returns false, fee on transfer, rebasing, blocklist, pausable, upgraded during a pending request, reverts on zero, reverts above `uint96`, the maximum value meaning the whole balance, a reentrant callback into every function, an address without code, and an ERC-721 sent to the Safe. |
| Reentrancy | A recipient contract that re-enters every state-changing function during a native payment. No order of calls pays twice. |
| Forced ETH | ETH that arrives without `receive()`, from a helper contract that self-destructs (EIP-6780 still sends its balance without running the target's code [S] https://eips.ethereum.org/EIPS/eip-6780), can pass `NATIVE_CAP`. `receive()` then refuses further deposits. `withdraw` and `execute` still work within the balance. After closing, `forward` works in any amount the successor accepts. A `forward` of more than the successor accepts reverts and changes nothing. |
| Forward and liveness | `forward` of 0 gives `ZeroAmount`, above the balance `InsufficientBalance`, of a token without code `NotAToken`, on an open Safe `NotClosed`. (a) The successor is a Safe at its cap, and 1 wei is forced into the closed Safe: `forward` of the whole balance reverts with `NativeTransferFailed` and changes nothing. `forward` of the successor's room succeeds once room exists. After the successor's owner takes some out, the rest follows. (b) The successor is a contract that reverts on a plain transfer: every native `forward` reverts and the balance stays, as section 6.1 states. (c) Two Safes closed to each other: `forward` moves the balance back and forth and it reaches no key, as section 6.1 states. The Rust check refuses the second close (section 10.1). (d) A token whose transfer of exactly its balance fails: a smaller amount succeeds. |
| `check` | `check` returns true for a valid Probe signature on an open Safe and false for the same signature after an instant close and after an executed close request. |
| Recipients | A recipient that reverts, one that uses all gas, one that returns a large amount of data. The request stays pending and can be cancelled. The Safe copies no return data. |
| Factory | `MAX_SAFES` reached. The same inputs twice give `SafeExists`. `predict`, the created address and the Rust `safe_address` agree. Constructor: `DELAY`, `EXECUTE_WINDOW` and `SIG_TTL_MAX` each at both edges of their bounds succeed, and one past each edge gives `BadParameter`. A `VERIFIER` without code gives `BadParameter`. |
| Gas | A report per call with mean, 99th percentile and maximum, under Osaka and Amsterdam rules where the tools allow, for G5 and G6. A signed call sent with exactly its limit in `GasLimits` and a signature that forces the theoretical maximum succeeds. The same call with a gas limit 100,000 below the gas it used reverts with `BadSignature`, because the verification runs out of gas (section 3.6, gas in C4). |

### 10.4 The web app

- vitest for the pure modules: the block choice and the comparison of two sources, the flows as state machines over a fake provider, the record import and export.
- End to end with Puppeteer (`puppeteer-core` 26.0.0 is already a dev-dependency). A mock wallet announces itself with EIP-6963. It is injected with `page.evaluateOnNewDocument` and forwards each request to anvil. Its keys live in the Node test process. Each run makes a fresh key and funds it on anvil.
- Switches of the mock: a refusal (4001), an unsupported method (4200), an account change in the middle of a flow, a chain change in the middle of a flow, the wrong chain, two announcements with the same uuid, a failing `eth_call` with no revert data, a transaction it holds until the test releases it, a hash it returns for a transaction it never sends, and a provider whose answers differ from source B. A chain switch between the observation and the sending of a deposit, with no `chainChanged` event: `send.ts` reads the other chain id and stops with `wrong_chain`, and nothing is sent. An account switch at the same point: `wrong_account` for a signed call, nothing sent.
- Source B is a second anvil endpoint or a proxy in the test, with two hosts in `rpcUrls`. Cases on a deployment of class `local`, each for a request and for a withdrawal to the owner's wallet:
  - Both hosts agree with source A: the flow runs on two sources.
  - The first host is down and the second answers: the flow runs on the second host.
  - The first host answers `eth_chainId` and then returns HTTP 429: the flow runs on the second host.
  - The first host lies and the second agrees: the flow runs on the second host.
  - Every host lies: the request stops with `sources_disagree`. The withdrawal runs on source A and shows "Checked with one network source.".
  - Every host is down: both flows run on source A and show the one-source line.
  - Source A and every host down: the page shows the lines "Network down" and "Network down, CLI". For create and for a deposit it shows "Network down" without "Network down, CLI".
- vitest cases with a deployment record of class `value`. Every host down: withdraw, close, cancel, execute and forward run on source A with the one-source line, and create, deposit, the Probe and both requests stop with `no_second_source`. Every host lies: the same exits run on source A with the one-source line, and create, deposit, the Probe and both requests stop with `sources_disagree`. In both, starting with no `SafeRecord`: Find runs checks 1 to 6 on source A with the one-source line and no Probe, and creates the record. Withdraw then runs, and deposit and both requests stop. The sentence of each stop holds the CLI clause for the Probe and both requests, and not for create or deposit (section 5.7). A host that answers `eth_chainId` and fails a later read is not used.
- Flows: create with the Probe. Deposit up to the cap and above it. Take out. Request, step time forward with `evm_increaseTime`, then execute. Cancel. Close, then forward. Move to a new Safe without the owner's wallet. Find after restoring the phrase in a fresh worker. Find by address without the owner's wallet.
- Clock. The worker refuses a block time more than 900 seconds from its own clock, and `DELAY` is at least 3,600 seconds (section 3.2). So a test that signs after time steps of more than 900 seconds in all moves the worker's clock with anvil's. After each `evm_increaseTime` the harness reads the time of anvil's latest block and replaces `Date.now` inside the wallet worker with one that adds the difference between that time and the host clock. It does this through `WebWorker.evaluate` of `puppeteer-core` 26.0.0, a DevTools Protocol call that no page script can make, and again for each new worker (event `workercreated`). Both are in the type declarations of the installed package. The app holds no code for this (section 5.3). Each such test first checks that a signature's deadline follows anvil's time. Every test whose time steps add up to more than 900 seconds before it signs uses it, among them the move to a new Safe without the owner's wallet, a second request after an executed or expired one, and a close request after an executed withdrawal request. Tests of section 10.6 never use it. One test signs after a time step without it and expects `clock_skew`.
- Closed Safes. After an instant close, and after an executed close request: `safeDepositCall` refuses with `safe_closed`, the Safe page shows the line "Closed Safe" and never the address for deposit, and only forward is offered. A close made by the test outside the page shows the warning "A close this browser did not send". A close sent by the page shows no warning, also after a reload.
- Requests and the record. A request made by the test outside the page shows the warning "A request this browser did not send". A request sent by the page shows none, also after a reload and after export and import of the record. A request signed by the page and then refused in the mock wallet shows the line "Signature still valid" until its deadline. When the test then sends that same signature from another account, the line "Signature still valid" goes and the warning "A request this browser stopped has appeared" shows. A deposit while a request is live is refused.
- Front-run at the same nonce. The page signs a request and the mock wallet holds its transaction. The test signs a request at the same nonce to another recipient with the test's own copy of the phrase, through the Rust signer, sends it, then releases the page's transaction. Expected: the page's transaction reverts with `BadNonce`, the page shows the sentence of `bad_nonce`, and the warning "A request this browser did not send" shows, also after a reload. The same with a close request to another successor, executed after the wait: the warning "A request this browser did not send" while it waits, and "A close this browser did not send" after it.
- Stopped and signed again. A request withdraw refused in the mock wallet: the page refuses to sign another request at that nonce and shows the line "Signature still valid, wait" until the deadline. After a time step past the deadline it signs at that nonce. In a second run, "Send again" sends the same signature before the deadline, and the entry gets its hash. A cancel signed again at the nonce of a stopped cancel is allowed. A vitest case on the matching of section 5.6.3, which the page itself never produces: entries at nonce N for recipient R1 with no hash, for R2 with a hash whose transaction succeeded, and for R4 with a hash whose transaction has no receipt. A live request at N to R1 gives "A request this browser stopped has appeared". One to R3 gives "A request this browser did not send". One to R2 gives no warning. One to R4 gives "A request this browser signed has appeared". A vitest case on the lines of section 5.5 while no request is live: a stopped request entry with no hash gives "Signature still valid, request", one with a hash whose transaction failed gives "Signature still valid, request failed", and a stopped cancel entry gives "Signature still valid, cancel".
- Sent and never included. The mock wallet returns a hash for a request withdraw and never sends the transaction. The page shows the line "Waiting for the chain", refuses to sign another request at that nonce and shows the line "Signature still valid, wait" until the deadline. Before the deadline the test sends the same signature from another account: the line "Waiting for the chain" goes and the warning "A request this browser signed has appeared" shows. In a second run nobody sends it: after a time step past the deadline the page says the signature is dead and signs at that nonce.
- Owner. A Safe found by address whose owner differs from the connected account is offered for deposit only after the user confirms the owner line. The deposit screen shows the CLI command with the placeholder `<your wallet address>` and never an address in its place. The test runs the command with the test's own owner address: the CLI prints that owner and the address shown. For a Safe whose `OWNER` is another address, the same command prints another address.
- Out of gas. A local deployment record (feature `safe-dev`) whose `GasLimits.withdraw` is the gas a successful `withdraw` used on anvil minus 100,000, more than the Safe spends after the verification. Check 10 then runs out of gas inside the verifier, the Safe reverts with `BadSignature`, the run with 16,777,216 succeeds, and the page shows the sentence of `out_of_gas`. Nothing is sent. vitest cases on the reading of check 10: `BadSignature` at the limit and success with more gas give `out_of_gas`. `BadSignature` in both give `bad_signature`. No revert data in both give `simulation_failed`. Another contract error at the limit gives that error without a second run.
- Successor. A close request to a closed Safe, to a Safe with a live close request and to a contract that refuses ETH is refused before signing, with the sentences of section 5.7.
- Text: every sentence of section 7 appears exactly as written. Each Safe route shows the status lines.
- Build: a CI check reads the built files and fails when they contain the mock wallet, the local deployment or `127.0.0.1:8545`. The production wasm package is built without `safe-dev`.
- Policy: `connect-src` contains every host in `rpcUrls` of the deployments in the build and no other Safe host.

### 10.5 Sepolia, by a person

These are gate rows G8 to G12 and the exit of stage 1. A person runs them with test keys and a phrase made for Sepolia alone.

1. With MetaMask and at least one open-source wallet: create, Probe, a small deposit, take out, request, cancel, request again, execute after `DELAY`, close, forward. The Sepolia deployment uses a short `DELAY` (section 3.2).
2. Find the Safe in a second browser profile after restoring the phrase.
3. Record for each wallet: the confirmation screen, the fee display, every warning, whether the transaction was included, whether `eth_call` and `finalized` worked (G9 to G11).
4. Record signing times in each browser and phone tested (G8).
5. Compare `niscoa safe status` from the CLI, with two `--rpc`, with what the page shows, owner included. Run the command of the deposit screen, `niscoa safe address`, with the phrase and the owner address copied from the wallet app, and compare its address and network with the deposit screen.
6. Send the output of `niscoa safe sign withdraw` and `sign request-withdraw` with `cast send` and a test key (G9).
7. Run `niscoa safe check-deployment` on the Sepolia deployment.

Test ETH comes from the owner's test wallet (section 13, item 14). The agents do not hold its seed.

### 10.6 The hostile page

A test build adds a hook that lets the test act as a script on the page thread. The worker script is the honest one. Each case passes when its expected result holds, when no asset can leave a Safe before `DELAY` for any address other than that Safe's `OWNER`, and when an honest page, loaded fresh, shows what is on chain. The checks do not catch every hostile page: the rows below say which cases only an out-of-band comparison catches. The warnings of section 7.4 rest on `SafeRecord.sent`, which the hostile page can change by sending through `send.ts` or by writing `niscoa.safes.v1` (section 5.6.3). So a row expects a warning only when the hostile page left the record alone. It expects the banner of section 5.6.3 for every live request.

| The hostile page | Expected |
|---|---|
| asks for a delayed request to a recipient other than the one on screen | The worker signs it, because it cannot see the screen. The request is public for `DELAY`. The honest page shows the banner with the real recipient and ready time, and cancel works. When the hostile page left the record alone, it also shows the warning of section 7.4. |
| swaps the recipient of a delayed request and sends it through `send.ts`, or writes `niscoa.safes.v1` with an entry that matches the request and carries the hash of any successful transaction | No warning of section 7.4. The honest page, loaded fresh, shows the banner with the attacker's recipient and the ready time, and cancel works. Only the banner read by the user, `niscoa safe status` or an outside address alert on the Safe catches it (section 5.6.3). The test asserts the banner and that no warning shows. |
| asks for an instant withdrawal while showing another recipient | Only `OWNER` can be paid. The Safe builds the message with `recipient = OWNER`. |
| calls `setSafe` with a forged observation that holds another key | `key_mismatch`. Nothing is signed. |
| calls `setSafe` with the right key and another owner | `address_mismatch`. Nothing is signed. |
| calls `setSafe` with a stale nonce | The worker signs. The contract refuses with `BadNonce`. Nothing moves. |
| calls `setSafe` with a block time 180 days ahead, then asks for a delayed request to its own address | `clock_skew`. Nothing is signed. The worker took the time from its own `Date.now()`, not from the page. |
| calls `setSafe` with the right block time and a future `delayedNonce` (N + 1 to N + 5), then asks for delayed requests to its own address | The worker signs. Each signature has a deadline at most 12 hours 15 minutes after signing by the device clock. If `delayedNonce` reaches one of those nonces before its deadline, the request it makes is public for `DELAY`, the honest page shows it in the banner with the real recipient and ready time, and cancel works. When the hostile page left the record alone, the honest page also shows the warning "A request this browser did not send". After its deadline each signature gives `DeadlinePassed`. |
| passes a forged successor observation that hides a closed Safe | The worker signs, because the observation says the successor is open. The honest page, loaded fresh, shows the live close request in the banner with its successor and ready time, and cancel works. When the hostile page left the record alone, it also shows the warning of section 7.4. |
| sends an unknown method or asks to sign chosen bytes | `invalid_request`. No export signs chosen bytes. |
| creates a Safe with its own key and shows that address | The check of the user's own Safe gives `key_mismatch`, and the deposit screen cannot be reached without check 8. |
| creates a Safe with the user's own key and its own address as `OWNER`, and shows that address | Checks 1 to 8 all pass, so the worker signs a `withdraw` to that `OWNER` for a caller that passes `from = OWNER`. Only an out-of-band comparison of the owner catches it: the owner line of section 5.6.2 on an honest page, or `niscoa safe address` run with the owner address from the user's own wallet app, and `niscoa safe status`. Both show another address. The test asserts that the CLI shows the difference. |
| creates such a Safe and shows the CLI command of section 5.6.2, step 4, with its own address filled in as the owner | The command as shown prints the network, the page's owner and the address shown: a false match. Only the command run with the owner address from the user's own wallet app prints another address, and it prints that owner, which differs from the page's. The test asserts both. An honest page shows the placeholder `<your wallet address>` and never fills in the owner (section 5.6.2, step 4). |

### 10.7 What is real and what is simulated in the tests

| Thing | In the tests |
|---|---|
| The chain | anvil in CI. Sepolia by a person. |
| Coins | anvil balances and Sepolia test ETH. Neither has value. |
| Tokens | Mock tokens deployed by the tests. No real token. |
| Wallets | The mock EIP-6963 wallet in CI. Real wallet extensions with test keys on Sepolia, by a person. |
| Keys and phrases | Fresh for each run, or fixed test values in the vectors. Never a real phrase. |
| Signatures, verification, hashing, encoding | Real. The same code as a release. |
| Time | anvil time steps. A test that signs after steps of more than 900 seconds moves the signer's clock with anvil's: the worker's `Date.now` through the DevTools Protocol, the CLI's clock through `safe-dev` (sections 10.1 and 10.4). Real time on Sepolia, with a short `DELAY`. |
| Gas | Measured on anvil, in the Rust EVM and on Sepolia. Mainnet fees are not measured. The readings of section 4.5 are one moment. |
| RPC endpoints | anvil in CI. The endpoints of the Sepolia deployment, by a person. |
| The audit | Not simulated. None has happened. |

### 10.8 What the tests cannot prove

- That the verifier rejects every forgery. Tests sample inputs. Official vectors, two implementations and the audit lower the risk. They do not remove it.
- That SHA-256 and SLH-DSA hold.
- That a named wallet behaves like the mock, beyond the wallets a person tried.
- That browsers and phones not measured sign in time.
- That the RPC endpoints stay honest and online.
- That users look within `DELAY`, confirm the owner with care, or run the CLI check before a large deposit with the owner address from their own wallet app.
- That a successor chosen outside the app keeps accepting payments.
- That the device clock is right. A wrong clock only stops signing.
- That the web host serves the reviewed code.
- That Ethereum's rules stay as measured. A fork can change gas prices.
- Anything on a network that carries value. No test touches one.

## 11. Additions to PROTOCOL.md, ARCHITECTURE.md and API.md

These are the additions the three documents need once this design is accepted. Nothing here changes them now. Text meant for insertion follows the target document's conventions, so long numbers in it have a space between groups of three digits.

### 11.1 PROTOCOL.md

| Section | Addition |
|---|---|
| 1, non-goals | After "Protecting assets that still sit on another chain. Those stay exactly as safe as that chain (section 9).", add: "The Safe (`docs/SAFE.md`) is an Ethereum contract outside this protocol. It protects one thing on that chain: the right to take assets out of a Safe." |
| 1, what v1 does not protect against | Add: "A Safe on Ethereum. Its risks are in `docs/SAFE.md` section 6." |
| 3.2 | After the sentence on `niscoa/recover/v1`, add: "Another context exists outside the composite scheme: `niscoa/safe/v1` (14 bytes) is the SLH-DSA-SHA2-128s context string of the Safe key (`docs/SAFE.md` 2.7)." In the rules, the second rule ends "with an account, session, recovery or Safe key". Add the rule: "The Safe key MUST NOT sign with any ctx other than `niscoa/safe/v1`. No other key MAY sign with `niscoa/safe/v1`." |
| 6.1, label table | New row: label `safe-evm/slhdsa-sha2-128s/seed`, L `48`, counter `safe_index`, output "`SK.seed [16]`, then `SK.prf [16]`, then `PK.seed [16]` for `slh_keygen_internal` (FIPS 205 Algorithm 18) with SLH-DSA-SHA2-128s". Below the table: "For this label the generation field of `info` holds `safe_index`, a counter kept by the wallet. It is not a generation and is not in ledger state. `docs/SAFE.md` 2.4 gives the worked layout and 2.5 the rules for the counter." |
| 6.1, rules, last bullet | Follows owner decision 6 (section 13). If the owner keeps the rule, add: "This includes a Safe key that controls a Safe on a network that carries value (`docs/SAFE.md` 2.4)." If the owner changes it, the new rule replaces the sentence. |
| 6.2 | Add after the five steps: "Before a wallet signs with a Safe key it MUST run the checks of `docs/SAFE.md` 5.5. A Safe key has no generation in ledger state." |
| 6.5 | In the bullet on the worker, "every account, recovery and session key" becomes "every account, recovery, session and Safe key". After "The browser wallet is for devnet keys.", add: "Until owner decision 6 of `docs/SAFE.md` is recorded here, a browser wallet MAY hold Safe keys for Safes on a local chain or a public test network only." |
| 11, table | New row. Attacker: "A thief of the phrase, for a user who has a Safe". Can: "Start delayed requests from every Safe of the phrase and cancel the owner's requests (`docs/SAFE.md` 6.1)." Cannot: "Take anything out of a Safe at once without the owner's Ethereum wallet." Mitigation: "The Safe's delay and its instant exit to the owner's wallet. Residual: an owner who does not look within the delay." In the row "Whoever serves the web app", the residual adds: "A Safe whose key or owner such a host chose is lost (`docs/SAFE.md` 6.1)." |
| 11, implementation requirements | Add: "SLH-DSA-SHA2-128s signing with a Safe key uses `addrnd` of 16 bytes, which is `n` for that parameter set." Add: "A Safe signature is made against the signer's own clock, never a time from the page: the wallet worker passes its own `Date.now()`, the CLI its system clock (`docs/SAFE.md` 5.2 and 5.3)." |
| 12, product features outside the protocol | New rows. "A Safe key from a second phrase": "Whoever holds the Niscoa phrase holds every Safe key." "A Safe of security category 5": "The Safe uses SLH-DSA-SHA2-128s, security category 1." "Tokens in the Safe pages": "The app offers the native coin only. The contract can also hold ERC-20 tokens, which the CLI can take out." |
| 13 | New table "Safe", below. |

Vectors for PROTOCOL 13

| Name | Content |
|---|---|
| `safe/derive-info` | the `info` bytes for several pairs of `account_index` and `safe_index`, including the two in `docs/SAFE.md` 2.4 |
| `safe/keys` | fixed entropy: the 48-byte output and `safe_pk` at `safe_index` 0, 1 and 2, for `account_index` 0 and 1, checked against `fips205` |
| `safe/message` | one `SafeMessage` of each kind: its fields, the 256 bytes of `M` and the 272 bytes of `M'` |
| `safe/kat` | a fixed seed, a fixed `addrnd` and a fixed Withdraw message: the signature, which verifies under `slh-dsa`, `fips205` and the verifier contract |
| `safe/reject` | each rejected: signature lengths 7 855 and 7 857, a trailing byte, a flipped bit in `R`, in `SIG_FORS` and in each hypertree layer, each ctx of section 3.2, `niscoa/recover/v1` and the empty ctx, a wrong key, a wrong kind, a wrong chain id, a wrong Safe address |
| `safe/address` | a fixed factory, creation code, key, owner and parameters: the `args` bytes, `init_hash` and the Safe address |
| `safe/calldata` | each function of `docs/SAFE.md` 3.5, `forward(address,uint256)` included: its selector, and its calldata for fixed arguments. The return data of `messageOf` for the message of `safe/message`: 320 bytes. Rejected for `decode_message`: 319 and 321 bytes, an offset other than 32, a length other than 256. |
| `safe/state-decode` | return data of `state()` for an open Safe without a request, with a waiting withdrawal, with a close request, and a closed Safe, each with the decoded state. Rejected: 383 and 385 bytes, and a field out of range. |
| `safe/events` | each of the seven events of `docs/SAFE.md` 3.5: its topic 0, its indexed topics and its data for fixed values. `Requested` once with kind 1 and once with kind 2. `Cancelled` with a request nonce that is not 0. |

### 11.2 ARCHITECTURE.md

| Section | Addition |
|---|---|
| 1 | One paragraph: "The Safe (`docs/SAFE.md`) is a set of Ethereum contracts. The page reaches them through the user's own Ethereum wallet and public RPC endpoints that need no key. The Safe key is derived and used in the wallet worker or the CLI. No Niscoa server takes part." |
| 2, layout | Under `crates/`: "`niscoa-safe/` Safe deployments, address, ABI encoding, checks before signing (sans-I/O)". At the top level: "`contracts/` Solidity: the Safe, its factory, the SLH-DSA verifier, their tests, the deployment script and the deployment files (Foundry)". Under `docs/`: "`SAFE.md` the Safe: design, contracts, flows". |
| 2, crate table | New row: `niscoa-safe`, depends on `types`, `crypto`, builds for wasm32 yes, library. The row of `niscoa-wasm` adds `safe`. The row of `niscoa-cli` adds `safe`. |
| 2, workspace rules | "`niscoa-safe` MUST NOT use floating-point types." "Licence: Apache-2.0 also for `contracts/`, with an SPDX line in every source file." |
| 3, rules for every core | Add: "`niscoa-safe` takes Ethereum time in seconds, `block_time_s`, read from a block by the caller, and the signer's clock in seconds, `now_s`, as a separate argument. It never reads a clock." |
| 3, JSON table | New rows: `EvmAddress` as `"0x"` and 40 lower-case hex digits. `U256` as a decimal string of digits, at most 78. Ethereum byte strings (calldata, return data, code) as `"0x"` and lower-case hex. Times in Unix seconds as a JSON number whose key ends in `S`. |
| 3, test vectors | `niscoa-crypto` owns `safe/derive-info`, `safe/keys`, `safe/message`, `safe/kat` and `safe/reject`. `niscoa-safe` owns `safe/address`, `safe/calldata`, `safe/state-decode` and `safe/events`. |
| 3.1 | Module `evm` with `EvmAddress` and `U256` as declared in `docs/SAFE.md` 5.1. Used by `niscoa-safe`, and by `niscoa-evm-guard` once section 12, item 12 of `docs/SAFE.md` is settled. |
| 3.2 | The types `SafePublicKey`, `SafeSignature` and `SafeSecret`. `derive::LABEL_SAFE_EVM` and `derive::safe_secret`. The module `safe`. The variant `CryptoError::SafeMessage(SafeMessageError)`. All as declared in `docs/SAFE.md` 5.1. The rule "ML-DSA and SLH-DSA signing use the randomized entry points with 32 fresh bytes from `rng`" becomes "... with fresh bytes from `rng`: 32 for ML-DSA and SLH-DSA-SHA2-256s, 16 for SLH-DSA-SHA2-128s". The differential row adds SLH-DSA-SHA2-128s. The unit row adds: "A Safe signature fails under every other ctx and every other kind." |
| 3, new section after 3.2 | "niscoa-safe": the purpose, the interface and the behaviour of `docs/SAFE.md` 5.2, its vectors, the directory `artifacts/<version>/` with its test, the feature `safe-dev` (never on in a release build), and the required tests of `docs/SAFE.md` 10.1 and 10.2. |
| 3.9 | The wallet group also holds Safe keys while it signs and also uses `niscoa-safe`. The wallet group exports of `docs/SAFE.md` 5.3. The package adds the error types `SafeErrorType` of `docs/SAFE.md` 5.7. The size budget applies with the Safe exports included. Required tests add those of `docs/SAFE.md` 10.1. A rule: "The wallet worker script passes its own `Date.now()` as `nowMs` to every `signSafe*` export and never takes that value from a message of the page. It calls `Date.now()` at each call and keeps no reference to the function. No build contains a way to set the worker's clock. End-to-end tests move it through the DevTools Protocol (`docs/SAFE.md` 10.4)." |
| 3.10 | The `safe` commands of `docs/SAFE.md` 5.9. Behaviour: "Before a Safe signature the CLI reads the chain through one or two `--rpc` sources, at one block when there are two, runs checks 1 to 6, 9 and 10 of `docs/SAFE.md` 5.5, and refuses on any failure. When two sources disagree, `sign withdraw`, `sign close`, `sign cancel` and `forward` go on with the first and say so, and every other command stops. It passes the system clock as `now_s`. It holds no Ethereum key and sends no transaction. `safe address` prints the network, the index, the owner it was given and the address. `check-deployment` signs nothing." Features: "`safe-dev` turns on `niscoa-safe/safe-dev` and lets tests offset the clock with `NISCOA_TEST_CLOCK_OFFSET_S`. A release build never enables it." Required tests: snapshot tests of the `safe` commands against a local chain, and a CI check that the release binary does not contain the string `NISCOA_TEST_CLOCK_OFFSET_S`. |
| 5.1 | Under `src/app/`: "`safe/` Safe pages and their route list". Under `src/lib/`: "`safe/` chain reads, observations, sending, flows, records". |
| 5.2 | Rows for `src/lib/safe/provider.ts`, `rpc.ts`, `observe.ts`, `send.ts`, `flows.ts` and `records.ts`, as in `docs/SAFE.md` 5.4. |
| 5.4 | Routes `/app/safe`, `/app/safe/new` and `/app/safe/find`. A rule: "Every Safe screen shows the status lines of `docs/SAFE.md` 7.1." |
| 5.5 | "Safe keys stay inside the worker like every other key. The page reads the chain and hands the worker an observation." |
| 5.9 | New row: `SafeRecord[]`, `localStorage`, key `niscoa.safes.v1`, "not secret. Rebuilt from the chain when lost, except the list of signatures this browser made (kind, nonce, token, amount, recipient, deadline and transaction hash only)." The list of things never stored adds "a Safe key" and "a Safe signature". |
| 5.10 | `connect-src` adds every host in `rpc_urls` of each Safe deployment the build contains: today `https://ethereum-sepolia-rpc.publicnode.com` in a build that contains the Sepolia deployment. The bullet "`connect-src` names the only two destinations" names these hosts too. If `scripts/build-csp.mjs` of `docs/LIVE-TRADING.md` 9.2 is adopted, the Safe deployments are one more registry it reads (section 12, item 15). |
| 6 | Requirements add Foundry at the version pinned by G13. New commands: `cargo check --target wasm32-unknown-unknown -p niscoa-safe --features niscoa-crypto/wasm-js`, and from `contracts/`: `forge build`, `forge test`, and `anvil --chain-id 31337` for a local chain. |
| 7 | New rows. "Safe contracts": "Real code on a local chain and on Sepolia. Unaudited. No deployment on a network that carries value." "Safe coins": "Test ETH without value." "Safe gas and cost figures": "Estimates until the prototype measures them." |

### 11.3 API.md

| Section | Addition |
|---|---|
| 1.2, table | New rows. `EvmAddress`: `"0x"` and 40 hex digits. `EvmData`: `"0x"` and an even number of hex digits, `"0x"` being empty. `U256` amounts of the Safe (`Wei`): decimal string of digits (below). Times of the Safe: JSON number in Unix seconds. |
| 1.2, decimal strings of digits | Add: "`Wei` uses the same form for an integer from 0 to 2^256 - 1, at most 78 digits." |
| 1.2, JSON numbers | Add: "The Safe types of section 5.2 count time in Unix seconds, because Ethereum does. Their keys end in `S`." |
| 1.2, hex strings | Add: "`EvmAddress` and `EvmData` are the exception. They carry the `0x` prefix of Ethereum JSON-RPC. A writer writes lower case. A reader of `EvmAddress` also accepts mixed case with a correct EIP-55 checksum. A reader of `EvmData` accepts lower case only." |
| 1.8 | `type ErrorType = Reason \| NodeErrorType \| WalletErrorType \| PaperRefusal \| SafeErrorType;` |
| 5.1 | The group table: the wallet group also holds "Safe keys while signing". "No export takes or returns a key" becomes "No export takes or returns a secret key. `newSession`, `safeKey` and `safeCandidates` return public keys." |
| 5.2 | The TypeScript types of `docs/SAFE.md` 5.3, without `SafeRecord` and `SafeSentEntry`. |
| 5.3 | The Safe exports of `docs/SAFE.md` 5.3 in the `Wallet` class and as functions. Preconditions: "Safe check" for `safeDepositCall`, `safeForwardCall` and every `signSafe*` export, meaning `setSafe` returned `matches: true` for that `ref`. Rules add: "A `signSafe*` export refuses a `ttlS` below 60 or above the smaller of 43 200 and the deployment's `sigTtlMaxS` with `invalid_request`.", "A `signSafe*` export takes `nowMs` last. The worker passes its own `Date.now()`. A block time more than 900 s from it gives `clock_skew`.", "A Safe export given a token address refuses it with `invalid_request` in the first release." and "`setSafe` reports a failed check in its result and does not throw." |
| 5.4 | The `WalletMethods` entries below. Rule 1 gains an exception: "For `signSafeWithdraw`, `signSafeClose`, `signSafeRequestWithdraw`, `signSafeRequestClose` and `signSafeCancel` the message carries every argument except the last, `nowMs`, which the worker adds from its own `Date.now()`." Rule 2: a Safe signature is a slow request. Rule 4: `safeDeployments`, `safeAddress`, `safeCreateCall`, `safeStateCall`, `safeMessageCall`, `safeExecuteCall`, `safeDecodeBool`, `safeCheckMessage` and `safeDecodeRevert` need no `Wallet`. The secret-material table stays complete as it is. Below it add: "`safeKey` and `safeCandidates` return public keys. No message holds a Safe secret." |
| 5.7 | A table `SafeErrorType` with the values below and their meanings from `docs/SAFE.md` 5.7. The mapping table adds the rows of `docs/SAFE.md` 5.7. |
| 6, new section 6.9 Safe types | The table below. |
| 6.7 | `SafeErrorType` row: `SafeErrorType`, crate `niscoa-wasm`, defined here. `ErrorType` becomes the union of five. |
| 6.8 | `SafeRecord`, `SafeSentEntry` and `SafeFlowError`, in `web/src/lib/safe/`. |

`WalletMethods` entries for API 5.4

```ts
  safeDeployments: { params: []; result: SafeDeployment[] };
  safeAddress: { params: [deploymentId: string, safeKey: SafeKeyHex, owner: EvmAddress]; result: EvmAddress };
  safeCreateCall: { params: [deploymentId: string, safeKey: SafeKeyHex, owner: EvmAddress]; result: SafeTx };
  safeStateCall: { params: [ref: SafeRef]; result: EvmCall };
  safeMessageCall: { params: [ref: SafeRef, message: SafeMessageView]; result: EvmCall };
  safeExecuteCall: { params: [ref: SafeRef]; result: SafeTx };
  safeDecodeBool: { params: [data: EvmData]; result: boolean };
  safeCheckMessage: { params: [data: EvmData, messageHex: string]; result: boolean };
  safeDecodeRevert: { params: [data: EvmData]; result: SafeErrorType | null };
  safeKey: { params: [safeIndex: number]; result: SafeKeyHex };
  safeCandidates: {
    params: [deploymentId: string, owner: EvmAddress, fromIndex: number, count: number];
    result: SafeCandidate[];
  };
  safeFind: { params: [deploymentId: string, safeKey: SafeKeyHex]; result: number | null };
  setSafe: { params: [ref: SafeRef, safeIndex: number, observation: SafeObservation]; result: SafeCheck };
  safeDepositCall: { params: [ref: SafeRef, amount: Wei]; result: SafeTx };
  safeForwardCall: {
    params: [ref: SafeRef, token: EvmAddress | null, amount: Wei | null, successor: SafeSuccessorObservation];
    result: SafeTx;
  };
  signSafeProbe: { params: [ref: SafeRef]; result: EvmCall };
  // The five entries below carry no nowMs. The worker adds its own Date.now() (rule 1 exception).
  signSafeWithdraw: {
    params: [ref: SafeRef, from: EvmAddress, token: EvmAddress | null, amount: Wei, ttlS: number];
    result: SafeSigned;
  };
  signSafeClose: {
    params: [ref: SafeRef, from: EvmAddress, successor: SafeSuccessorObservation, ttlS: number];
    result: SafeSigned;
  };
  signSafeRequestWithdraw: {
    params: [ref: SafeRef, token: EvmAddress | null, amount: Wei, recipient: EvmAddress, ttlS: number];
    result: SafeSigned;
  };
  signSafeRequestClose: { params: [ref: SafeRef, successor: SafeSuccessorObservation, ttlS: number]; result: SafeSigned };
  signSafeCancel: { params: [ref: SafeRef, ttlS: number]; result: SafeSigned };
```

Error types for API 1.8 and 5.7, and the page values for API 6.8

```ts
type SafeErrorType =
  | "safe_mismatch" | "safe_closed" | "not_closed" | "not_owner" | "deadline_passed" | "deadline_too_far"
  | "bad_nonce" | "bad_signature" | "zero_amount" | "bad_recipient" | "not_a_token" | "insufficient_balance"
  | "request_pending" | "no_request" | "not_ready" | "request_expired" | "transfer_failed" | "cap_exceeded"
  | "reentrancy" | "safe_limit_reached" | "safe_exists" | "clock_skew"
  | "successor_closed" | "successor_close_pending" | "successor_refuses" | "successor_full";

type SafeFlowError =
  | "sources_disagree" | "no_second_source" | "encoding_mismatch" | "simulation_failed" | "out_of_gas"
  | "wrong_chain" | "wrong_account"
  | "wallet_rejected" | "wallet_unsupported" | "wallet_error";
```

Type table for API 6.9

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `EvmAddress` | `niscoa_types::evm::EvmAddress` | `niscoa-types` | ARCHITECTURE |
| `Wei` | `niscoa_types::evm::U256` | `niscoa-types` | ARCHITECTURE |
| `EvmData` | `Vec<u8>`, written in the `0x` form | | here |
| `SafeKeyHex` | `niscoa_crypto::SafePublicKey` | `niscoa-crypto` | ARCHITECTURE |
| `SafeKind` | `niscoa_crypto::safe::SafeKind` | `niscoa-crypto` | ARCHITECTURE |
| `SafeObservation` | `niscoa_safe::Observation` | `niscoa-safe` | ARCHITECTURE |
| `SafeSuccessorObservation` | `niscoa_safe::SuccessorObservation` | `niscoa-safe` | ARCHITECTURE |
| `SafeState` | `niscoa_safe::SafeState` | `niscoa-safe` | ARCHITECTURE |
| `SafePending` | `niscoa_safe::Pending` | `niscoa-safe` | ARCHITECTURE |
| `SafeMismatch` | `niscoa_safe::Mismatch` | `niscoa-safe` | ARCHITECTURE |
| `EvmCall` | `niscoa_safe::EvmCall` | `niscoa-safe` | ARCHITECTURE |
| `SafeTx` | `niscoa_safe::TxRequest`, with `chain_id` as `chainId` | `niscoa-safe` | ARCHITECTURE |
| `SafeDeployment` | a view of `niscoa_safe::deployments::Deployment` without the code and code hash fields, with `class` as `networkClass`, `rpc_urls` as `rpcUrls` and `gas` as `gasLimits` | `niscoa-wasm` | here |
| `SafeGasLimits` | a view of `niscoa_safe::deployments::GasLimits` | `niscoa-wasm` | here |
| `SafeMessageView` | a view of `niscoa_crypto::safe::SafeMessage` in which the zero address of `token` and `recipient` is `null` | `niscoa-wasm` | here |
| `SafeSigned` | `niscoa_safe::Signed` with `messageHex` added | `niscoa-wasm` | here |
| `SafeRef`, `SafeCandidate`, `SafeCheck` | same names | `niscoa-wasm` | here |
| `SafeErrorType` | `SafeErrorType` | `niscoa-wasm` | here |

## 12. Open items

Each item is closed by the row or step named. The column "Before" names what cannot start until the item is closed. "Gate" means anything beyond the prototype (section 8). A stage cannot start while an item marked with it is open (section 9).

| # | Item | Mark | Closed by | Before |
|---|---|---|---|---|
| 1 | Gas of one verification, of each call, of `createSafe` and of deploying the verifier and the factory, under Osaka and Amsterdam rules. Sections 4.2 to 4.5 are arithmetic, and the Safe's runtime size is assumed. | [E] | G5, G6, G7 | gate |
| 2 | Time to derive, sign and verify in Chrome, Firefox and Safari, on a laptop and a phone. Only Node on one machine was measured. | [U] | G8 | gate |
| 3 | Whether real wallets send a transaction of about 8,000 bytes with a gas limit of up to 1,900,000, and how they show it. Whether each refuses a transaction whose `chainId` differs from its current chain. Which wallets other than MetaMask and Phantom announce themselves with EIP-6963. The exact `cast send` command that sends the CLI's output, and which wallets accept custom data of this size. | [U] | G9 | gate |
| 4 | Whether `eth_call` with about 0.8 million gas of work passes through wallet providers and source B. Whether they answer an `eth_call` with a value and `from` set to a contract, as the successor check needs. | [U] | G10 | gate |
| 5 | Whether wallet providers and source B answer the block tag `finalized`. | [U] | G11 | gate |
| 6 | Whether the deployer of EIP-7997 at `0x4e59b44847b379578588920cA78FbF26c0B4956C` has the same code on Sepolia and on Ethereum mainnet today. | [U] | G12 | gate |
| 7 | Which Rust EVM library runs the contracts in `cargo test`, its licence, and whether it runs Amsterdam rules. The studies named none. | [U] | G13 | gate |
| 8 | The Foundry version, and whether anvil runs Glamsterdam rules. The studies did not run Foundry. | [U] | G13. Amsterdam figures from Sepolia otherwise (section 10.2). | gate |
| 9 | The terms of use of `https://ethereum-sepolia-rpc.publicnode.com` were not read. A second Sepolia host for `rpcUrls`. For a value network: at least two hosts run by different operators, their terms read, and their CORS and keyless access probed. | [U] | Reading the terms and probing before a URL is pinned | gate for Sepolia. Stage 3 for a value network. |
| 10 | No Solidity or Yul verifier for a FIPS 205 Table 2 set was found. This is a negative search result. | [U] | Searching again before the verifier is written. A verifier found is compared, never trusted (section 13, item 9). | gate |
| 11 | Size of the wasm package with the Safe exports. The SLH-DSA-SHA2-128s code joins the SLH-DSA-SHA2-256s code already in the package. | [U] | The first build of the Safe exports, against the budget of ARCHITECTURE 3.9 | stage 1 |
| 12 | One definition of `EvmAddress` and `U256` for the Safe and for `niscoa-evm-guard` (`docs/LIVE-TRADING.md` 6.8, where they are `Address20` and `U256` and the crate depends on no workspace crate). | | Agreement with the owners of the live-trading design | gate |
| 13 | The CI source rule of `docs/LIVE-TRADING.md` 6.8 rule 6 allows `eth_sendTransaction` in `src/lib/swap/gate.ts` only. It must also allow `src/lib/safe/send.ts`, or Safe calls must pass through the gate. | | Agreement with the owners of the live-trading design | the web flow |
| 14 | The key `safe` in the pause file `/live.json` (`docs/LIVE-TRADING.md` 3.4), with the rule of section 9.4. | | Agreement with the owners of the live-trading design | stage 3 |
| 15 | Whether the Safe's source B hosts are written into ARCHITECTURE 5.10 by hand or produced by `scripts/build-csp.mjs` (`docs/LIVE-TRADING.md` 9.2). | | Agreement with the owners of both documents | the web flow |
| 16 | The Glamsterdam date on mainnet and its final list of EIPs. EIP-2780, EIP-7976, EIP-8037, EIP-8038 and EIP-7997 are in Last Call. EIP-7667 is Stagnant. Whether Sepolia runs EIP-8037 with the values of section 4.3. How EIP-2780 prices a transfer of value. | [U] | Reading the EIPs again. G6 on Sepolia. G5 and G6 again if prices changed. | stage 3 |
| 17 | Facts about rollups: the Arbitrum Stylus pause, whether OP Stack Upgrade 19 is live on OP Mainnet and Base, and whether any rollup has a post-quantum precompile (a negative search). | [U] | A new study, only if the owner considers a rollup (section 13, item 2) | stage 3 |
| 18 | How CNSA 2.0 treats SLH-DSA. Taken from an earlier study and not checked again. | [U] | Reading the NSA text | section 13, item 1 |
| 19 | Test ETH on Sepolia. Faucets commonly need an account, a login or a mainnet balance. | [U] | The owner's test wallet (section 13, item 14) | gate |
| 20 | The price of the audit. Only vendors' marketing ranges were found. | [U] [E] | Three quotes | stage 2 |
| 21 | Real fees on the chosen network over several weeks, the priority fee included. Section 4.5 is one reading of the base fee alone, in a week when fees moved by a factor of more than 1,000. | [M] one reading | Readings of base fee and priority fee over several weeks | stage 3 |
| 22 | Estimates that no test can settle: the quantum cost of attacking category 1, about 2^64 hash evaluations in sequence (section 2.2), and that the delayed path still works if an emergency fork freezes ordinary accounts (section 3.10). | [E] | Not measurable. Weighed in section 13, item 1. | section 13, item 1 |
| 23 | Figures for the options not used in section 2.2: the gas of the SHA-512 and SHAKE sets, the signing time of SLH-DSA-SHA2-128-24, and an ML-DSA-87 verifier that was not found. | [E] [U] | Measured or searched again only if the owner reopens section 13, item 1 or 3 | section 13, items 1 and 3 |
| 24 | The dates of Ethereum's and Solana's own post-quantum plans. | [U] | Reading their primary sources | section 13, item 13 |
| 25 | The runtime size of `NiscoaSafe`, which sets the gas of `createSafe` under EIP-8037. Section 4.4 assumes 5,000 to 8,000 bytes. | [E] | G6, G7 | owner decision 15 |
| 26 | A Safe key that pays its own gas. EIP-8141 (Draft) limits validation in the public mempool to 100,000 gas, below one verification. It needs an SLH-DSA verifier in the protocol or a private relay. | [U] | A new study, only if the owner wants the item of section 1.5 "Later" | the "Later" item of section 1.5 |
| 27 | The test phones of G8: whether the owner can provide the proposed models. | | The owner confirms or names the devices before the run | gate |

## 13. Decisions for the owner

The design in this document follows the recommendation where one is given. Each decision is the owner's alone.

| # | Decision | Options | This design | Needed before |
|---|---|---|---|---|
| 1 | Category 1 now, or wait for category 5 | Accept SLH-DSA-SHA2-128s, stated openly. Or hold the Safe until SLH-DSA-SHA2-256s is measured to fit, on Ethereum or on a rollup. | Category 1, stated on every page that names the algorithm (section 7.5) | work beyond the prototype |
| 2 | The network for a pilot | Ethereum mainnet, with the fewest extra trust assumptions. A rollup, which costs cents and adds its upgrade keys, sequencer and bridge. Both. | Ethereum mainnet first (section 4.7) | stage 3 |
| 3 | Two keys or one | The owner's wallet plus the Safe key at once, and the Safe key alone after a delay. Or the Safe key alone, simpler and without protection against a verifier fault or a stolen phrase. A third option, from the studies: ML-DSA to withdraw and SLH-DSA to cancel, with recipients registered in advance. | Two paths (section 3.1) | the prototype |
| 4 | No administrator key at all | Confirm that Niscoa can never rescue, pause or upgrade a Safe, and cannot help a user who loses the phrase. | No administrator, no pause, no upgrade, no fee | the prototype |
| 5 | Assets | The native coin only at first. Tokens later, one by one, each with its issuer risk shown. Whether the contract keeps its ERC-20 path at all, which adds audit scope. | ETH only in the app. The contract has an ERC-20 path. | stage 2 |
| 6 | Which phrase | PROTOCOL 6.1 forbids a phrase typed into a devnet web page on a network that carries value. PROTOCOL 6.5 says the browser wallet is for devnet keys. `docs/LIVE-TRADING.md` R7 says the phrase never derives a key that holds real funds on another chain. Options: (a) a Safe on a value network needs a fresh phrase made for real value and never typed into a devnet page, (b) a Safe key from a second phrase that holds nothing else, (c) those rules are changed knowingly. Also: whether browser signing is allowed in a pilot, or the CLI is required as the reference signer. | No Safe on a value network until PROTOCOL.md and `docs/LIVE-TRADING.md` record the decision (section 2.4) | stage 3 |
| 7 | Limits, audit and bounty | `NATIVE_CAP`, `MAX_SAFES`, the audit firm and budget, the bounty and its funding, the length of stage 1. Whether the pilot should ever be by invitation. That needs a change to `docs/LIVE-TRADING.md` 8 and its privacy page first, and a mechanism specified in this document. | Values set at deployment (section 3.2). The pilot is open to every visitor of a build that pins it (section 9.4, item 9). | stage 2 |
| 8 | Delay and recipients | `DELAY` and `EXECUTE_WINDOW`, inside the bounds of section 3.2. `VALUE_MIN_DELAY_S`, the lowest `DELAY` the Rust registry accepts on a network that carries value (section 5.2). Whether recipients must be registered in advance, which adds a step and a stored list to the contract. | 7 days each, proposed. A floor of 86,400 seconds (1 day), proposed. No registered recipients. | the prototype |
| 9 | The verifier | Write it fresh from FIPS 205 and compare it with the SPHINCS- SHA2 verifier. Or adapt that MIT-licensed verifier, which is unaudited research code for another parameter set. | Fresh, compared (section 3.13) | the prototype |
| 10 | Wording | Approve the sentences of sections 5.7 and 7, the NIST wording of sections 7.5 and 7.6 and its condition in section 2.3, and the banned words. | As written. The sentences of `sources_disagree` and `no_second_source` say "your own network sources". They and the line "Network down, CLI" name the CLI only after a flow that the CLI performs (sections 5.4 and 5.7). | the web flow |
| 11 | Legal | A lawyer before anything on a value network, on the questions the studies list: custody and money transmission, the front end, sanctions, claims, liability for faults, tax reporting. The entity and its jurisdiction. The name "Safe", a possible trademark conflict with the Safe multi-signature wallet, and whether "NIST" may appear. | Not started | stage 3 |
| 12 | The emergency plan | How users are told of a fault when there is no pause key and no user account on any Niscoa server | The limits of section 9.4, item 6 | stage 3 |
| 13 | Whether to build the Safe now | Ethereum and Solana are building their own post-quantum answers, with dates not confirmed [U], and no audited product of this kind exists. A Safe on test networks is cheap and honest. A Safe with real value needs the audit budget. | Stages 0 and 1 only until the owner says otherwise | everything |
| 14 | Test ETH for Sepolia | Fund one test wallet whose seed stays in the owner's local settings, for the person who runs G9 to G12 and stage 1 | Agents never sign up for a faucet | gate rows G9 to G12 |
| 15 | One contract per Safe | (a) Each Safe is its own contract, as designed. Under Amsterdam rules `createSafe` is estimated at 8.5 to 13 million gas, about 10 to 16 dollars at the 30-day average base fee (sections 4.4 and 4.5). (b) A smaller Safe that fits the runtime ceiling of G7. (c) One shared contract holds the rules and the verifier, and each user gets a small holder contract that keeps the funds and obeys only the shared contract through a plain `call`. A fault in the shared contract then reaches every Safe. Option (c) is not designed or estimated here and needs a new design and gate. A single contract that keeps every user's coins in one balance is not offered: one fault would reach all of them. | (a), within the ceiling of item 16 | the prototype contracts |
| 16 | Gas ceilings of G6 | The highest gas the owner accepts for `createSafe` and for the one-time deployment under Amsterdam rules. The `createSafe` ceiling sets the largest Safe runtime through G7. | Proposed: 8,000,000 for `createSafe`, which allows a runtime of about 4,700 bytes. Section 4.4 assumes 5,000 to 8,000 bytes, above that limit, so either the Safe is made smaller or the ceiling is raised. 40,000,000 for the deployment. | gate row G6 |
