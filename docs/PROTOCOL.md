# Niscoa Protocol v1 (devnet)

Status: specification for the first devnet. Nothing here has been independently audited.
The protocol composes standardized primitives only. It defines no new cryptographic primitive.

## Conventions

- MUST, MUST NOT and MAY are normative. Byte layouts, field rules in tables and numbered checks are normative as written, with or without one of these words.
- `a || b` is byte concatenation. A quoted string such as `"NISCOA-TX-V1"` means its ASCII bytes, with no terminator and no length prefix. `0x01` is one byte.
- `[n]` is a byte array of exactly n bytes.
- Every time is Unix time in milliseconds, a `u64`, UTC, without leap seconds.
- Sums and differences of times are computed without wrap-around, for example in 128 bits. "`x` is within `d` of `y`" means that the absolute difference of `x` and `y` is at most `d`.
- Amounts, prices and quantities are integers that count units of 10^-8 (`SCALE = 100 000 000`). No floating-point value appears anywhere in the protocol.
- Long decimal numbers are written with a space between groups of three digits. The spaces are not part of the value.
- `NCE(x)` is the canonical encoding of `x` (section 7). Everything that is signed or hashed is NCE.
- A **ledger rule** is checked by every validator when a block is applied and again when the block log is replayed. A **node rule** is enforced by the sequencer node when it admits a request and is not checked on replay. The text says which is which.
- A name in code font such as `bad_nonce` is a refusal reason. An implementation MUST report the reason of the first check that fails. The JSON spelling of requests, responses and reasons is in `docs/API.md`.

## 1. Goals and non-goals

Goals

1. Account ownership that survives a cryptographically relevant quantum computer (CRQC).
   Spending requires forging ML-DSA-87 and Ed25519 together.
   Taking over an account through recovery requires forging SLH-DSA-SHA2-256s and, until the recovery key is first used, finding a SHA3-256 preimage.
2. Keys are created and used on the owner's device. No node receives a user secret.
3. The first byte of every address names the suite. An account's suite is fixed by its address, and every key and signature length follows from the suite. A new suite gets a new suite id and new addresses.
4. A clear path for owners of existing wallets (Bitcoin, Ethereum, Solana) to bind them to a Niscoa account.

Non-goals for v1

- Consensus. The devnet has one sequencer. A post-quantum BFT design is future work.
- Verifiable matching. The sequencer matches orders and settles fills. Blocks do not carry the traders' signatures.
- Confidentiality. Nothing is encrypted. Addresses are pseudonymous and every ledger field is public.
- Protecting assets that still sit on another chain. Those stay exactly as safe as that chain (section 9).

What v1 does not protect against

- The sequencer. Whoever controls the node can move every trading balance, mint faucet assets, censor, reorder and rewrite devnet history.
- Theft of the phrase or of an unlocked keystore. Both the account key and the recovery key come from one phrase. The thief owns the account at once and for good.
- A leaked recovery key, or a flaw in the SLH-DSA verifier once a recovery public key is public. Either is total loss of that account.
- A stolen account key. It can transfer every main balance immediately. No timelock exists.
- Whoever serves the web app. They can ship wallet code that steals keys.
- A devnet reset. It erases every account, balance, link and session.

Section 11 lists each case with what the attacker can and cannot do.

## 2. Suite S1 (suite id `0x01`)

| Role | Primitive | Reference |
|---|---|---|
| Account signature | AND-composite of ML-DSA-87 and Ed25519, RFC 10073 combiner, pre-hash SHA-512 | FIPS 204, RFC 8032, RFC 10073 |
| Session signature | AND-composite of ML-DSA-65 and Ed25519, same combiner | same |
| Recovery signature | SLH-DSA-SHA2-256s, pure, hedged | FIPS 205 |
| Hash | SHA3-256 (commitments, ids, Merkle trees), SHA-512 (pre-hash, key derivation) | FIPS 202, FIPS 180-4 |
| Key derivation | BIP-39 (24 words, English word list), HKDF-SHA-512 | BIP-39, RFC 5869 |
| Keystore | Argon2id, XChaCha20-Poly1305 | RFC 9106, draft-irtf-cfrg-xchacha (not an RFC) |
| Address | bech32m | BIP-350 |

Used only to verify legacy wallet signatures inside links (section 9): secp256k1 ECDSA, Keccak-256, SHA-256, RIPEMD-160 and Ed25519.

Sizes (bytes)

| Object | Public key | Secret seed | Signature |
|---|---|---|---|
| Account key (ML-DSA-87 + Ed25519) | 2624 = 2592 + 32 | 64 = 32 + 32 | 4691 = 4627 + 64 |
| Session key (ML-DSA-65 + Ed25519) | 1984 = 1952 + 32 | 64 = 32 + 32 | 3373 = 3309 + 64 |
| Recovery key (SLH-DSA-SHA2-256s) | 64 | 96 | 29792 |

Why these choices

- ML-DSA-87 is NIST category 5 and the only ML-DSA parameter set that CNSA 2.0 allows. Currency keys live for decades.
- Ed25519 is the classical half. It guards against a lattice break or an ML-DSA implementation fault while no CRQC exists.
- RFC 10073 registers six ML-DSA-87 pairs (ECDSA P-384, ECDSA brainpoolP384r1, Ed448, RSA-3072, RSA-4096, ECDSA P-521) and none with Ed25519.
  Niscoa therefore reuses the RFC combiner byte for byte under its own labels.
  The ECDSA P-384 pair, which RFC 10073 section 10.4 recommends for category-5 applications, has variable-length signatures and passes ECDSA malleability through.
  The Ed448 pair has fixed-length signatures, but there is no production-ready Rust implementation of Ed448 to build on.
- Session keys live at most 24 hours and can only spend a bounded budget, so they use the smaller ML-DSA-65.
- SLH-DSA rests on hash functions only. The SHA-2 variant does not share a hash function with ML-DSA, which uses Keccak, and it signs several times faster than the SHAKE variant.
  A recovery signature takes about 0.2 s natively and about 1 s in WebAssembly. Both figures were measured on one arm64 machine; other hardware and browser engines other than V8 were not measured.
- In S1 the recovery key can install another S1 account key and nothing else. It answers loss or exposure of the account key. It does not answer a break of both ML-DSA and Ed25519, because the key it installs is of the same kind.

## 3. Composite signature

### 3.1 Message representative

A composite key signs the message representative `M'`, never the message `M` itself.

| Offset | Length | Content |
|---|---|---|
| 0 | 32 | Prefix: ASCII `CompositeAlgorithmSignatures2025` |
| 32 | 32 | Label: 32 ASCII bytes, fixed per key type (table below) |
| 64 | 1 | `len(ctx)` as one byte; 1 to 255 for every Niscoa context |
| 65 | `len(ctx)` | `ctx`: ASCII bytes from the registry in section 3.2 |
| 65 + `len(ctx)` | 64 | SHA-512(M) |

`M'` is 129 + `len(ctx)` bytes long. For `ctx = "niscoa/tx/v1"` (12 bytes) it is 141 bytes.

| Key type | Label (ASCII, exactly 32 bytes) | ML-DSA parameter set | Public key split | Signature split |
|---|---|---|---|---|
| Account key | `NISCOA-V1-MLDSA87-Ed25519-SHA512` | ML-DSA-87 | 2592, then 32 | 4627, then 64 |
| Session key | `NISCOA-V1-MLDSA65-Ed25519-SHA512` | ML-DSA-65 | 1952, then 32 | 3309, then 64 |

```
secret      = xi [32] || ed_seed [32]
mldsa_sk    = ML-DSA.KeyGen_internal(xi)                 FIPS 204 Algorithm 6
mldsa_sig   = ML-DSA.Sign(mldsa_sk, M', ctx = Label)     FIPS 204 Algorithm 2, hedged: rnd = 32 fresh random bytes
ed_sig      = Ed25519.Sign(ed_seed, M')                  RFC 8032 section 5.1.6, pure Ed25519
signature   = mldsa_sig || ed_sig
public key  = mldsa_pk  || ed_pk
```

The Label is passed to ML-DSA as its own context string, exactly as RFC 10073 section 3.2 does. The Niscoa `ctx` appears only inside `M'`.

### 3.2 Context registry

This is the complete list of contexts in v1. Every signed structure has `version` as its first field and `chain_id` as its second, so a signature is bound to one structure type and one network.

| ctx (ASCII) | Bytes | Signed by | Message `M` |
|---|---|---|---|
| `niscoa/tx/v1` | 12 | account key | `NCE(TxBody)` of a transaction with `Composite` auth |
| `niscoa/block/v1` | 15 | account key of the sequencer | `NCE(BlockHeader)` |
| `niscoa/grant/v1` | 15 | account key | `NCE(SessionGrant)` |
| `niscoa/grant-revoke/v1` | 22 | account key | `NCE(GrantRevoke)` |
| `niscoa/session-open/v1` | 22 | session key | `NCE(SessionOpen)` |
| `niscoa/order/v1` | 15 | session key | `NCE(OrderIntent)` |
| `niscoa/cancel/v1` | 16 | session key | `NCE(CancelIntent)` |

One further context exists outside the composite scheme: `niscoa/recover/v1` (17 bytes) is the SLH-DSA context string of the recovery key (section 4).

Rules

- An implementation MUST NOT sign or accept any other ctx with an account key or a session key.
- An implementation MUST NOT expose a function that signs caller-chosen bytes, or a caller-chosen ctx, with an account, session or recovery key. Each row above has one typed signing function that takes the structure, not bytes.
- The Niscoa signing and verifying functions never use an empty ctx. The generic combiner underneath MUST still accept an empty ctx, because the RFC 10073 test vectors use one.

### 3.3 Verification

Input: a public key, a ctx from the registry, a message `M` and a signature.

1. The public key MUST be exactly 2624 bytes (account) or 1984 bytes (session). The signature MUST be exactly 4691 or 3373 bytes. Any other length is rejected. There is no trailing data.
2. Split both at the fixed offsets of section 3.1.
3. Compute `M'`.
4. `ML-DSA.Verify(mldsa_pk, M', mldsa_sig, ctx = Label)` (FIPS 204 Algorithm 3) MUST return true. A signature whose encoding FIPS 204 rejects, including a malformed hint, is invalid.
5. Ed25519 verification of `ed_sig` over `M'` under `ed_pk` MUST succeed under the strict rules below.
6. The signature is valid only if steps 4 and 5 both succeed. An implementation MUST NOT accept a signature when only one half verifies. It MAY stop at the first failure.

Strict Ed25519. Write the signature as `R [32] || S [32]` and the public key as `A [32]`.

- `A` and `R` MUST decode under RFC 8032 section 5.1.3. An encoding whose y coordinate is not below 2^255 - 19 is rejected.
- `A` and `R` MUST NOT have small order. A point `P` has small order when `[8]P` is the identity.
- `S`, read as a little-endian integer, MUST be less than the group order `L`.
- The check is the cofactorless equation `[S]B = R + [k]A` (RFC 8032 section 5.1.7). `k` is the 64-byte output of `SHA-512(R || A || M')`, read as a little-endian integer and reduced modulo `L`. `B` is the base point.

### 3.4 Malformed keys

A composite public key is **well-formed** when it has the exact length for its type and its last 32 bytes are an Ed25519 point that decodes under RFC 8032 section 5.1.3 and does not have small order. As in section 3.3, an encoding whose y coordinate is not below 2^255 - 19 does not decode. Some decoders accept such an encoding and reduce y modulo 2^255 - 19, and a key checked with one of them is wrongly well-formed. Every byte string of the right length is accepted for the ML-DSA part.

The ledger and the node MUST reject a public key that is not well-formed wherever one is introduced: `Register`, `RecoveryRotate`, `SessionGrant.session_pk` and `GenesisConfig.sequencer_account_pk`. The reason is `invalid_key`.

### 3.5 Properties and limits

- Unforgeable if either component is unforgeable and SHA-512 is collision resistant.
  Against an adversary with a CRQC the Ed25519 half adds nothing, so the composite is then exactly as strong as its ML-DSA half.
- Not strongly unforgeable (RFC 10073 section 9.2.2). Whoever can produce a second Ed25519 signature over the same `M'`, as an adversary with a CRQC can, obtains a second valid composite signature for the same message. Signature bytes MUST NOT be used as an identifier. Transaction, grant and block identifiers are hashes that exclude signatures.
- A component key MUST NOT be used outside its composite. In particular the Ed25519 seed of a Niscoa key MUST NOT be used as a Solana key or for any other purpose.
- Signing fails closed. If the random number generator fails, signing returns an error. There is no deterministic fallback.
- A signer MUST verify every signature it produces before it releases it, and MUST discard a signature that does not verify. This applies to ML-DSA, Ed25519 and SLH-DSA.

## 4. Recovery key

The recovery key is an SLH-DSA-SHA2-256s key. It signs one thing: a transaction whose payload is `RecoveryRotate`.

```
sig = slh_sign(M = NCE(TxBody), ctx = "niscoa/recover/v1", SK)      FIPS 205 Algorithm 22, hedged: addrnd = 32 fresh random bytes
ok  = slh_verify(M, sig, ctx = "niscoa/recover/v1", PK)             FIPS 205 Algorithm 24
```

The public key is 64 bytes (`PK.seed || PK.root`). The signature is exactly 29792 bytes. Any other length is rejected.

Rules

1. The address commits to a hash of the recovery public key, the **recovery commitment** (section 5). The public key itself appears on the ledger only inside a recovery-signed transaction.
2. `RecoveryRotate { new_account_pk, new_recovery_commit option }` replaces the account key and, when the option is present, the recovery commitment.
3. It takes effect in the block that includes it. Nothing can delay or veto it.
4. Recovery-signed transactions consume `recovery_nonce`, a counter separate from the account nonce (section 8.5). No action of the account key changes `recovery_nonce`, so a holder of the account key cannot make a recovery transaction stale.
5. A rotation revokes every session grant of the account (section 10.10).
6. The account key cannot replace itself, cannot replace the recovery commitment and cannot cancel a recovery rotation.
7. The address does not change. Rotation changes the keys stored in the account, not the address.

Wallet rules

- A wallet MUST supply `new_recovery_commit` in every `RecoveryRotate` it builds. Using the recovery key publishes its public key. A fresh commitment hides the next one again.
- A wallet MUST set a non-zero `valid_until_ms` on a `RecoveryRotate` (section 8.3), so that a withheld transaction does not stay valid forever.
- Before it signs a `RecoveryRotate`, a wallet MUST give the notice of section 8.10: the rotation holds on this chain only, and an account whose key leaked has to move to a new phrase.

Limits

- In v1 the wallet derives the account key and the recovery key from one phrase and keeps one keystore. Recovery therefore helps only when the account key alone is exposed, for example through a fault in a signing implementation. It gives no protection when the phrase or the keystore is stolen.
- A recovery rotation restores control of the address on the chain where it is made. It does not bring back balances that a thief moved before it.
- A rotation does not carry over to a devnet reset or to another network (section 8.10). There the leaked generation-0 account key controls the address again, and the generation-0 recovery public key is already public. After a rotation caused by a leak the owner has to move to a new phrase.
- The ledger does not check that the sender holds the new keys. A wrong `new_account_pk` can be repaired by another recovery rotation. A wrong `new_recovery_commit` cannot: the account can never rotate again.

## 5. Addresses

```
recovery_commit = SHA3-256( "NISCOA-REC-V1" || recovery_pk )
commitment      = SHA3-256( "NISCOA-ADDR-V1" || suite_id || account_pk || recovery_commit )
payload         = suite_id || commitment
address         = bech32m( hrp, payload )
```

| Preimage | Offset | Length | Content |
|---|---|---|---|
| `recovery_commit` | 0 | 13 | ASCII `NISCOA-REC-V1` |
| | 13 | 64 | `recovery_pk` |
| `commitment` | 0 | 14 | ASCII `NISCOA-ADDR-V1` |
| | 14 | 1 | `suite_id` = `0x01` |
| | 15 | 2624 | `account_pk` (generation 0) |
| | 2639 | 32 | `recovery_commit` (generation 0) |

| Payload offset | Length | Content |
|---|---|---|
| 0 | 1 | `suite_id`. `0x01` is S1. No other value is valid in v1. |
| 1 | 32 | `commitment` |

Rules

- The address is always the commitment to the generation-0 account key and the generation-0 recovery key (section 6.2). It is the account identifier for life.
- All preimage fields have a fixed length per suite, so the encoding is injective.
- The suite id is the first payload byte and is also inside the commitment. Key and signature lengths follow from it. No key or signature carries a suite tag of its own. Changing the suite of an existing account is reserved.
- The account public key is revealed by `Register`. The recovery public key stays hidden behind `recovery_commit` until the recovery key signs.

Text form

- `hrp` is `tnis` for every testnet and devnet. `nis` is reserved for a main network. v1 software MUST reject `nis` addresses.
- Encoding is bech32m (BIP-350, checksum constant `0x2bc830a3`). The 33 payload bytes are regrouped from 8-bit to 5-bit symbols, most significant bit first, with zero bits appended to fill the last symbol. That gives 53 data symbols and 6 checksum symbols.
- A `tnis` address is exactly 64 characters. A `nis` address would be 63.
- The canonical form is lower case. Encoders MUST emit lower case.
- Decoders MUST reject: any upper-case character, a checksum that is valid only under the original bech32 constant, an hrp other than the network's, a length other than 64, non-zero padding bits, a payload that is not 33 bytes, and a suite id other than `0x01`.
- In NCE an address is the 33 payload bytes. The hrp is not encoded; the enclosing object's `chain_id` fixes the network.

Security margins for a 256-bit commitment: about 2^128 quantum work for a second preimage (Grover) and about 2^85 queries with matching quantum memory for a collision. These are textbook estimates.

## 6. Key derivation and storage

### 6.1 From phrase to keys

```
entropy = 32 random bytes
phrase  = BIP-39 mnemonic of entropy: 24 words, English word list
seed    = PBKDF2-HMAC-SHA-512( password = phrase, salt = "mnemonic", 2048 iterations, 64 bytes )     BIP-39, empty passphrase
PRK     = HKDF-Extract( SHA-512, salt = "NISCOA-KDF-V1", ikm = seed )
out     = HKDF-Expand( PRK, info, L )
info    = "niscoa/v1/" || account_index_be32 || "/" || generation_be32 || "/" || label
```

| label (ASCII) | L | Generation counter used | Output |
|---|---|---|---|
| `mldsa87/xi` | 32 | `account_generation` | `xi` for `ML-DSA.KeyGen_internal` (FIPS 204 Algorithm 6) |
| `ed25519/seed` | 32 | `account_generation` | Ed25519 private key seed (RFC 8032 section 5.1.5) |
| `slhdsa-sha2-256s/seed` | 96 | `recovery_generation` | `SK.seed [32]`, then `SK.prf [32]`, then `PK.seed [32]` for `slh_keygen_internal` (FIPS 205 Algorithm 18) |

The PBKDF2 password is the 24 words in lower case, joined by single spaces, as ASCII bytes.

`account_index_be32` and `generation_be32` are 4-byte big-endian unsigned integers. There are no other separators or length bytes.

Worked layout of `info` for `account_index = 0`, generation 0, label `mldsa87/xi` (30 bytes):

| Offset | Length | Bytes (hex) | Meaning |
|---|---|---|---|
| 0 | 10 | `6e 69 73 63 6f 61 2f 76 31 2f` | ASCII `niscoa/v1/` |
| 10 | 4 | `00 00 00 00` | `account_index` = 0 |
| 14 | 1 | `2f` | ASCII `/` |
| 15 | 4 | `00 00 00 00` | generation = 0 |
| 19 | 1 | `2f` | ASCII `/` |
| 20 | 10 | `6d 6c 64 73 61 38 37 2f 78 69` | ASCII `mldsa87/xi` |

For `account_index = 1`, generation 2 and label `ed25519/seed` the 32 bytes are `6e6973636f612f76312f` `00000001` `2f` `00000002` `2f` `656432353531392f73656564`.

Rules

- Only 24-word phrases are valid. A wallet MUST reject phrases of 12, 15, 18 or 21 words and phrases whose checksum fails.
- There is no BIP-39 passphrase in v1.
- `account_index` is 0 unless the user chooses another value. Each index is a separate account with its own address.
- A Niscoa phrase MUST be created fresh by a Niscoa wallet from 32 bytes of operating-system randomness. The web app MUST NOT ask for the phrase of another wallet for any purpose (section 9.6). A wallet cannot tell a Niscoa phrase from the 24-word phrase of another wallet. Every screen that creates or restores a Niscoa phrase MUST therefore tell the user to use only a phrase created by a Niscoa wallet and never to type the phrase of another wallet as a Niscoa phrase.
- Niscoa keys MUST NOT be derived from a legacy signature. A CRQC could recompute a deterministic legacy signature.
- FIPS 203, 204 and 205 say key seeds shall come from an approved random bit generator. A deterministic wallet departs from that wording on purpose, so that one phrase restores every key.
- Derivation does not depend on the network. One phrase gives the same keys and the same commitment on every network; only the hrp differs. A phrase that has been typed into a devnet web page MUST NOT be used on a network that carries value.

### 6.2 Generations

Each account has two counters in ledger state: `account_generation` and `recovery_generation`. Both start at 0.

- The keys in force are the account key derived at `account_generation` and the recovery key derived at `recovery_generation`.
- `RecoveryRotate` increments `account_generation` by one. It increments `recovery_generation` by one when it carries a new recovery commitment. The ledger stores the new public key, the new commitment and the counters. It cannot check how the wallet derived them.
- The address is computed from generation 0 of both keys, whatever the current generations are.

Before a wallet signs with an account or recovery key it MUST:

1. Derive both generation-0 public keys and compute the address.
2. Read the account record from a node: `account_pk`, `recovery_commit`, `account_generation`, `recovery_generation`. An unregistered account has generations 0 and 0.
3. Derive the account key at `account_generation` and the recovery key at `recovery_generation`.
4. Check that the derived account public key equals `account_pk` and that `SHA3-256("NISCOA-REC-V1" || derived recovery_pk)` equals `recovery_commit`.
5. Refuse to sign if either check fails, and tell the user that this phrase does not control the account at its current generation.

For an unregistered account there is no record to compare. The wallet uses generation 0 and skips steps 4 and 5.

To rotate, the wallet derives the account key at `account_generation + 1` and the recovery key at `recovery_generation + 1`, and signs the `RecoveryRotate` with the recovery key at `recovery_generation`.

### 6.3 Session keys

A session key is 64 bytes from the operating-system random number generator: `xi [32] || ed_seed [32]`, used as in section 3.1 with ML-DSA-65. It is never derived from the phrase. One session key belongs to exactly one grant (section 10.1) and is useless after that grant ends.

### 6.4 Keystore file

The keystore holds the phrase entropy, encrypted under a password. The file is binary. All integers are big-endian.

| Offset | Length | Field | Value |
|---|---|---|---|
| 0 | 9 | magic | ASCII `NISCOA-KS` |
| 9 | 1 | version | `0x01` |
| 10 | 1 | kdf | `0x01` = Argon2id, version `0x13` |
| 11 | 4 | `m_kib` | `u32`, memory in KiB |
| 15 | 4 | `t` | `u32`, passes |
| 19 | 4 | `p` | `u32`, lanes |
| 23 | 16 | salt | random |
| 39 | 1 | aead | `0x01` = XChaCha20-Poly1305 |
| 40 | 24 | nonce | random |
| 64 | 4 | `ct_len` | `u32`, length of the ciphertext without the tag; 37 in v1 |
| 68 | `ct_len` | ciphertext | encryption of `NCE(KeystorePayload)` |
| 68 + `ct_len` | 16 | tag | Poly1305 tag |

A v1 file is exactly 121 bytes.

```
key = Argon2id( password, salt, m_kib, t, p, output 32 bytes )      no secret key, no associated data
AAD = file bytes 0 to 67 (everything before the ciphertext, ct_len included)
ciphertext || tag = XChaCha20-Poly1305-Encrypt( key, nonce, AAD, NCE(KeystorePayload) )
```

`KeystorePayload` (NCE, 37 bytes)

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `entropy` | `[32]` | the BIP-39 entropy of the 24-word phrase |
| 3 | `account_index` | `u32` | the index used in section 6.1 |

Rules

- The password is normalised to Unicode NFKC and then encoded as UTF-8. A writer MUST refuse an empty password.
- Writers use `m_kib = 262144`, `t = 3`, `p = 1` natively and `m_kib = 65536`, `t = 3`, `p = 1` in a browser. Salt and nonce MUST be fresh random bytes on every write.
- Readers MUST reject: a wrong magic, an unknown version, kdf or aead byte, `m_kib` below 19456 or above 1048576, `t` below 2 or above 16, `p` outside 1 to 4, a `ct_len` that is not 37, and a file length other than 68 + `ct_len` + 16. The lower bounds are the OWASP minimum.
- A reader in a browser MUST also reject `m_kib` above 262144.
- A reader MUST allocate the Argon2 memory fallibly and return an error when it cannot. It MUST NOT abort the process or the WebAssembly instance.
- After decryption the reader decodes `KeystorePayload` with the rules of section 7.4. Any failure is reported as one error, "wrong password or damaged file".
- Keystores written by the browser wallet and by the CLI are interchangeable.
- A wallet MAY keep the address in the clear next to the keystore, so that a locked wallet can show it.
- Where the 121 bytes are kept is outside this document. In a browser they sit in storage that every script of the web app's origin can read. Whoever reads them can guess the password offline against the browser parameters.

### 6.5 Handling of secrets

- Only the entropy is stored, and only inside a keystore. Expanded keys are rebuilt in memory and zeroized after use.
- The phrase is shown when the wallet is created and again only when the user asks to view it. It is never logged and never sent anywhere.
- A field that takes a phrase MUST have autocomplete and spell checking switched off. A wallet MUST NOT write the phrase to the clipboard, to storage or to a log.
- Pages that create, unlock or use the wallet MUST NOT load a script from another origin.
- In a browser the wallet code runs in a dedicated Web Worker and is reached by asynchronous messages only. The phrase, the entropy and every account, recovery and session key MUST stay inside that worker. The single exception is the phrase when the user asks to view it.
- The page thread never holds a key. The market-data and paper-trading engine is a separate WebAssembly instance and never holds a key.
- A browser wallet MUST NOT export, import or persist a session key. A page reload ends the session and trading again needs a new grant. The CLI MAY keep a session seed in a file that only its owner can read.
- The browser wallet is for devnet keys. The CLI is the reference signer.

## 7. Canonical encoding (NCE)

Everything that is signed or hashed uses one hand-written binary encoding. JSON is transport only: a receiver decodes the JSON, re-encodes the object in NCE and verifies signatures and hashes over the NCE bytes.

NCE is canonical: every value has exactly one encoding, and a decoder accepts exactly those encodings.

### 7.1 Primitive types

| Type | Encoding |
|---|---|
| `u8`, `u16`, `u32`, `u64`, `u128` | fixed width, big-endian |
| `bool` | one byte: `0x00` false, `0x01` true |
| `[n]` | n raw bytes, no length prefix |
| `bytes(max)` | `u32` length, then that many bytes; length at most `max` |
| `string(max)` | `u32` length in bytes, then well-formed UTF-8; length at most `max` |
| `option<T>` | `0x00` for none; `0x01` then `T` for some |
| `list<T>(max)` | `u32` count, then the items; count at most `max` |
| struct | its fields in the listed order, with no names, padding or separators |
| enum | one `u8` tag, then the fields of that variant |

There are no signed integers, no floating-point values and no maps.

### 7.2 Domain types

| Type | Encoding | Rule |
|---|---|---|
| `Address` | `[33]` | byte 0 is the suite id and MUST be `0x01`; bytes 1 to 32 are the commitment |
| `AssetId` | `u8` length, then ASCII | length 1 to 16; every byte is `A` to `Z` or `0` to `9` |
| `MarketId` | `u8` length, then ASCII | length 3 to 33; the text is `BASE-QUOTE` with exactly one `-`; both parts are valid `AssetId` texts; the parts differ |
| price | `u64` | 1 to 2^63 - 1; zero and larger values are rejected |
| quantity | `u64` | at least 1 |
| amount | `u128` | any value; rules that need a positive amount say so |
| time | `u64` | Unix milliseconds |
| hash, id | `[32]` | |

**Order.** Where this document says a list is sorted, items are in strictly ascending order of a key, compared as unsigned bytes from the first byte on; when one key is a prefix of another the shorter key is first. Strictly ascending means duplicates are not allowed. The key is the item's ASCII text for `AssetId` and `MarketId` (the length prefix is not part of the key), the UTF-8 bytes for a string, and the raw bytes for an address, a hash or a nonce. For a struct the key is the named field.

### 7.3 Enum tags

Tag `0x00` is invalid in every enum. Tags are never reused. A tag not listed here is unknown.

| Enum | Tag | Variant |
|---|---|---|
| `TxAuth` | 1 | `Composite` |
| | 2 | `Recovery` |
| `Payload` | 1 | `Register` |
| | 2 | reserved |
| | 3 | `Transfer` |
| | 4 | reserved |
| | 5 | `Link` |
| | 6, 7 | reserved |
| | 8 | `RecoveryRotate` |
| | 9 | `Unlink` |
| | 10 | `TradingDeposit` |
| | 11 | `TradingWithdraw` |
| | 32 | `Faucet` |
| | 33 | `Settle` |
| `NetworkKind` | 1 | reserved for a main network (hrp `nis`) |
| | 2 | `Testnet` (hrp `tnis`) |
| `Side` | 1 | `Buy` |
| | 2 | `Sell` |
| `Tif` | 1 | `Gtc` (good till cancelled) |
| | 2 | `Ioc` (immediate or cancel) |
| | 3 | reserved |
| `LegacyScheme` | 1 | `Eip191` |
| | 2 | `Bip322Simple` |
| | 3 | reserved |
| | 4 | `SolanaRaw` |
| | 5 | reserved |
| `LegacyId` | 1 | `Evm { address [20] }` |
| | 2 | `BitcoinP2wpkh { program [20] }` |
| | 3 | `Solana { pubkey [32] }` |

`NetworkKind`, `Side`, `Tif` and `LegacyScheme` have no fields; each is a single `u8`. A reserved tag is rejected like an unknown tag.

### 7.4 Decoding rules

A decoder MUST reject, with reason `malformed`:

- input that ends early, and any bytes left after the object ends;
- an unknown or reserved enum tag, and tag `0x00`;
- a `bool` or option marker other than `0x00` or `0x01`;
- a length or count above the stated maximum; the check happens before any memory is allocated for the content;
- a string that is not well-formed UTF-8, and an `AssetId`, `MarketId`, network name or origin that breaks its grammar;
- a list that this document says is sorted and that is not strictly ascending;
- a value outside the range its type or field states.

A `version` field whose value is not the one this document states is rejected with the reason `unsupported_version` instead. The version of an object is its first byte and is checked before the rest is decoded, because a later version may change the layout.

Where a step in this document says that an object "decodes", a wrong version is reported as `unsupported_version` and every other failure as `malformed`.

Decoding then re-encoding an accepted input yields the same bytes.

### 7.5 Limits

| Constant | Value | Applies to |
|---|---|---|
| `MAX_TX_BYTES` | 65 536 | length of `NCE(SignedTx)` |
| `MAX_BLOCK_TXS` | 1 000 | transactions in a block |
| `MAX_BLOCK_BYTES` | 4 194 304 | length of `NCE(SignedBlock)` |
| `MAX_FILLS` | 500 | fills in one `Settle` |
| `MAX_MEMO_BYTES` | 256 | `Transfer.memo` |
| `MAX_ASSETS` | 32 | `ChainParams.assets`, balance entries per account, budgets per grant |
| `MAX_MARKETS` | 64 | `ChainParams.markets`, markets per grant |
| `MAX_LINK_ORIGINS` | 8 | `ChainParams.link_origins` |
| `MAX_ORIGIN_BYTES` | 128 | an origin string |
| `MAX_LEGACY_SIG_BYTES` | 128 | `Link.legacy_sig` |
| `MAX_LINKS_PER_ACCOUNT` | 16 | live links held by one Niscoa account |
| `MAX_GRANT_MS` | 86 400 000 | lifetime of a session grant (24 hours) |
| `MAX_LINK_VALIDITY_MS` | 86 400 000 | `expires_at_ms - issued_at_ms` of a link |
| `CLOCK_SKEW_MS` | 60 000 | tolerance for request times |

### 7.6 Hash tags

Every hash that the protocol defines starts with a fixed ASCII tag. The tags are pairwise prefix-free.

| Tag | Hash input after the tag | Result |
|---|---|---|
| `NISCOA-REC-V1` | `recovery_pk [64]` | `recovery_commit` |
| `NISCOA-ADDR-V1` | `suite_id`, `account_pk`, `recovery_commit` | address commitment |
| `NISCOA-CHAIN-V1` | `NCE(GenesisConfig)` | `chain_id` |
| `NISCOA-TX-V1` | `NCE(TxBody)` | `txid` |
| `NISCOA-BLK-V1` | `NCE(BlockHeader)` | block hash |
| `NISCOA-GRANT-V1` | `NCE(SessionGrant)` | `grant_id` |
| `NISCOA-MERKLE-EMPTY-V1` | nothing | Merkle root of an empty list |

All of these are SHA3-256. Merkle leaf and node hashes use the one-byte prefixes of section 8.7 instead of a tag. `NISCOA-KDF-V1` is the HKDF salt of section 6.1 and `NISCOA-KS` is the keystore magic; neither is a hash tag.

## 8. Ledger

### 8.1 Genesis and chain id

A network is defined by its `GenesisConfig`.

| # | Field | Type | Rule | Devnet default |
|---|---|---|---|---|
| 1 | `version` | `u8` | 1 | 1 |
| 2 | `network_name` | `string(32)` | 1 to 32 bytes of `a` to `z`, `0` to `9` and `-`; the first and last byte are not `-` | `niscoa-devnet` |
| 3 | `network_kind` | `NetworkKind` | `Testnet`; tag 1 is reserved and does not decode (section 7.4) | `Testnet` |
| 4 | `created_at_ms` | `u64` | time the network was created | set at creation |
| 5 | `salt` | `[16]` | fresh random bytes | set at creation |
| 6 | `sequencer` | `Address` | address of the sequencer account | from the sequencer keys |
| 7 | `sequencer_account_pk` | `[2624]` | well-formed (section 3.4) | from the sequencer keys |
| 8 | `sequencer_recovery_commit` | `[32]` | | from the sequencer keys |
| 9 | `params` | `ChainParams` | valid (section 8.2) | section 8.2 |

```
chain_id = SHA3-256( "NISCOA-CHAIN-V1" || NCE(GenesisConfig) )
```

Rules

- `sequencer` MUST equal the address computed from `sequencer_account_pk` and `sequencer_recovery_commit` by section 5. A node MUST refuse a `GenesisConfig` that fails this or any rule in the table.
- The sequencer keys MUST come from fresh randomness or from the operator. Software MUST NOT contain a built-in sequencer key.
- `chain_id` appears in every signed structure. The network name, kind, creation time, salt, sequencer and every chain parameter are bound into it.
- A wallet obtains the `GenesisConfig` from the node it uses and MUST compute `chain_id` from it itself. It takes the network name and the chain parameters from the same object.

Genesis state: one account, the sequencer, already registered. Its `account_pk` is `sequencer_account_pk`, its `recovery_commit` is `sequencer_recovery_commit`, both generations are 0, both nonces are 0, and it has no balances. There are no other accounts, no links and no used link nonces.

Genesis block: the `SignedBlock` at height 0. Its header has `version = 1`, the `chain_id`, `height = 0`, `prev` = 32 zero bytes, `tx_root` = the empty Merkle root, `tx_count = 0`, `state_root` = the root of the genesis state and `time_ms = created_at_ms`. It has no transactions and carries the sequencer's signature like any block.

### 8.2 Chain parameters

`ChainParams`

| # | Field | Type | Rule | Devnet default |
|---|---|---|---|---|
| 1 | `block_interval_ms` | `u32` | at least 1 | 1 000 |
| 2 | `assets` | `list<AssetSpec>(32)` | not empty; sorted by `asset` | `NIS` and `USD`, below |
| 3 | `markets` | `list<MarketSpec>(64)` | sorted by `market` | `NIS-USD`, below |
| 4 | `link_origins` | `list<string(128)>(8)` | sorted; each entry is an origin (section 9.3) | `http://127.0.0.1:8787`, `http://localhost:5173`, `http://localhost:8787` |
| 5 | `link_sunset_height` | `option<u64>` | MUST be none in v1 | none |

`AssetSpec`

| # | Field | Type | Rule | Devnet default |
|---|---|---|---|---|
| 1 | `asset` | `AssetId` | | `NIS`; `USD` |
| 2 | `faucet_amount` | `u128` | amount one `Faucet` transaction mints; 0 means the asset has no faucet | 100 000 000 000 (1 000 NIS); 1 000 000 000 000 (10 000 USD) |

`MarketSpec`

| # | Field | Type | Rule | Devnet default for `NIS-USD` |
|---|---|---|---|---|
| 1 | `market` | `MarketId` | base and quote are both in `assets` | `NIS-USD` |
| 2 | `price_tick` | `u64` | at least 1; every order price is a multiple of it | 10 000 (0.0001 USD) |
| 3 | `qty_step` | `u64` | at least 1; every order quantity is a multiple of it | 1 000 000 (0.01 NIS) |
| 4 | `min_qty` | `u64` | at least 1 and a multiple of `qty_step` | 1 000 000 (0.01 NIS) |

In every market the product `price_tick * qty_step`, computed in 128 bits, MUST be a multiple of 10^8. This makes `price * qty / 10^8` an exact integer for every valid order and fill.

Devnet assets are test tokens without value. `USD` on the devnet is a ledger entry and has no relation to any currency.

`link_sunset_height` is reserved. A later version will refuse new links at or after that height.

### 8.3 Transactions

`TxBody`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `chain_id` | `[32]` | |
| 3 | `account` | `Address` | the sender |
| 4 | `nonce` | `u64` | from the nonce space the payload uses (section 8.4) |
| 5 | `valid_until_ms` | `u64` | 0 means no expiry; otherwise the transaction is invalid in a block whose `time_ms` is greater |
| 6 | `payload` | `Payload` | tagged enum (section 8.4) |

`TxAuth`

| Tag | Variant | Fields | Verification |
|---|---|---|---|
| 1 | `Composite` | `sig [4691]` | composite verification (section 3.3) of `NCE(TxBody)` with ctx `niscoa/tx/v1` under the account key |
| 2 | `Recovery` | `recovery_pk [64]`, `sig [29792]` | the recovery commitment of `recovery_pk` (section 5) MUST equal the account's stored `recovery_commit`; then `slh_verify` (section 4) of `NCE(TxBody)` with ctx `niscoa/recover/v1` under `recovery_pk` |

`SignedTx`

| # | Field | Type |
|---|---|---|
| 1 | `body` | `TxBody` |
| 2 | `auth` | `TxAuth` |

```
txid = SHA3-256( "NISCOA-TX-V1" || NCE(body) )
```

The `txid` excludes `auth`. Two signatures over one body are the same transaction.

Wallets MUST set `valid_until_ms` to a non-zero time at most 600 000 ms after their clock. The sequencer sets 0 on the transactions it builds.

### 8.4 Payloads

A validator MUST reject any pair of payload tag and auth kind that is not in this table (`auth_not_allowed`), and any sender the last column does not allow (`sender_not_allowed`).

| Tag | Payload | Auth kind | Nonce consumed | Who may send it |
|---|---|---|---|---|
| 1 | `Register` | `Composite` | account nonce (it is 0) | an address that is not registered |
| 3 | `Transfer` | `Composite` | account nonce | a registered account other than the sequencer |
| 5 | `Link` | `Composite` | account nonce | a registered account other than the sequencer |
| 8 | `RecoveryRotate` | `Recovery` | recovery nonce | a registered account other than the sequencer |
| 9 | `Unlink` | `Composite` | account nonce | a registered account other than the sequencer |
| 10 | `TradingDeposit` | `Composite` | account nonce | a registered account other than the sequencer |
| 11 | `TradingWithdraw` | `Composite` | account nonce | a registered account other than the sequencer |
| 32 | `Faucet` | `Composite` | account nonce | the sequencer only |
| 33 | `Settle` | `Composite` | account nonce | the sequencer only |

The sequencer account sends tags 32 and 33 and nothing else. In particular it cannot rotate its keys.

Payload fields, in encoding order after the tag byte:

| Payload | # | Field | Type |
|---|---|---|---|
| `Register` | 1 | `account_pk` | `[2624]` |
| | 2 | `recovery_commit` | `[32]` |
| `Transfer` | 1 | `to` | `Address` |
| | 2 | `asset` | `AssetId` |
| | 3 | `amount` | `u128` |
| | 4 | `memo` | `string(256)` |
| `Link` | 1 | `scheme` | `LegacyScheme` |
| | 2 | `legacy_id` | `LegacyId` |
| | 3 | `origin` | `string(128)` |
| | 4 | `nonce` | `[16]` |
| | 5 | `issued_at_ms` | `u64` |
| | 6 | `expires_at_ms` | `u64` |
| | 7 | `legacy_sig` | `bytes(128)` |
| `RecoveryRotate` | 1 | `new_account_pk` | `[2624]` |
| | 2 | `new_recovery_commit` | `option<[32]>` |
| `Unlink` | 1 | `legacy_id` | `LegacyId` |
| `TradingDeposit` | 1 | `asset` | `AssetId` |
| | 2 | `amount` | `u128` |
| `TradingWithdraw` | 1 | `asset` | `AssetId` |
| | 2 | `amount` | `u128` |
| `Faucet` | 1 | `to` | `Address` |
| | 2 | `asset` | `AssetId` |
| | 3 | `amount` | `u128` |
| `Settle` | 1 | `market` | `MarketId` |
| | 2 | `fills` | `list<Fill>(500)` |

`Fill` (99 bytes)

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `maker` | `Address` | account of the resting order |
| 2 | `taker` | `Address` | account of the incoming order |
| 3 | `taker_side` | `Side` | |
| 4 | `price` | price | the maker's price |
| 5 | `qty` | quantity | |
| 6 | `maker_order` | `u64` | order id (section 10.6) |
| 7 | `taker_order` | `u64` | order id |

The memo is public plaintext. It MUST NOT be used for anything confidential.

### 8.5 Validation

All rules in this section are ledger rules. A transaction is applied to a state `S` in a block with time `T`. The checks run in this order. The first failure rejects the transaction, and a rejected transaction changes nothing.

Common checks

| Step | Check | Reason |
|---|---|---|
| 1 | `NCE(SignedTx)` is at most `MAX_TX_BYTES` long | `malformed` |
| 2 | its first byte, `body.version`, is 1 | `unsupported_version` |
| 3 | it decodes under section 7.4 | `malformed` |
| 4 | `body.chain_id` equals the chain id | `wrong_chain` |
| 5 | `body.valid_until_ms` is 0, or `T` is not greater than it | `expired` |
| 6 | the payload tag and auth kind are a pair in the table of section 8.4 | `auth_not_allowed` |
| 7 | tags 32 and 33: `body.account` is the sequencer; every other tag: it is not the sequencer | `sender_not_allowed` |
| 8 | `Register`: the account is not registered | `already_registered` |
| 9 | every other tag: the account is registered | `not_registered` |
| 10 | `body.nonce` equals the account's `nonce` (`Composite`) or `recovery_nonce` (`Recovery`) | `bad_nonce` |
| 11 | `Register` only: rules R1 and R2 below | see below |
| 12 | `Recovery` auth: the recovery commitment of `auth.recovery_pk` equals the account's `recovery_commit` | `recovery_key_mismatch` |
| 13 | the signature verifies. The key is `payload.account_pk` for `Register`, the account's stored `account_pk` for other `Composite` transactions, and `auth.recovery_pk` for `Recovery` | `invalid_signature` |
| 14 | the payload rules below, for every payload except `Register` | see below |

If every check passes the effects are applied and the consumed nonce is incremented by one. An account is **registered** when its `keys` field is present. An address that has no state entry is treated as an unregistered account with both nonces 0 and no balances.

Every addition and subtraction on balances, nonces and generations is checked. A result that does not fit its type rejects the transaction with `overflow`. No balance is ever negative.

`Register { account_pk, recovery_commit }`

| Rule | Check | Reason |
|---|---|---|
| R1 | `account_pk` is well-formed (section 3.4) | `invalid_key` |
| R2 | `body.account` equals the address computed from `account_pk` and `recovery_commit` by section 5 | `address_mismatch` |

Effect: `keys` is set to `account_pk`, `recovery_commit`, `account_generation = 0`, `recovery_generation = 0`. Balances the address already received are kept.

`Transfer { to, asset, amount, memo }`

| Rule | Check | Reason |
|---|---|---|
| T1 | `asset` is in `ChainParams.assets` | `unknown_asset` |
| T2 | `amount` is at least 1 | `zero_amount` |
| T3 | `to` is neither `body.account` nor the sequencer | `invalid_recipient` |
| T4 | the sender's main balance of `asset` is at least `amount` | `insufficient_balance` |

Effect: the sender's main balance decreases by `amount` and the main balance of `to` increases by `amount`. `to` does not need to be registered; a state entry is created for it when needed.

`TradingDeposit { asset, amount }` and `TradingWithdraw { asset, amount }`

| Rule | Check | Reason |
|---|---|---|
| D1 | `asset` is in `ChainParams.assets` | `unknown_asset` |
| D2 | `amount` is at least 1 | `zero_amount` |
| D3 | deposit: the main balance is at least `amount`; withdraw: the trading balance is at least `amount` | `insufficient_balance` |

Effect: a deposit moves `amount` of `asset` from the account's main balance to its trading balance. A withdrawal moves it back. The node adds one node rule to withdrawals (section 10.8).

`RecoveryRotate { new_account_pk, new_recovery_commit }`

| Rule | Check | Reason |
|---|---|---|
| K1 | `new_account_pk` is well-formed | `invalid_key` |
| K2 | `new_account_pk` differs from the stored `account_pk`; a present `new_recovery_commit` differs from the stored `recovery_commit` | `key_unchanged` |

Effect: `account_pk` becomes `new_account_pk` and `account_generation` increases by one. When `new_recovery_commit` is present, `recovery_commit` becomes that value and `recovery_generation` increases by one. The effect is immediate: the next transaction of the account, even in the same block, is checked against the new keys.

`Link` and `Unlink`: section 9.5.

`Faucet { to, asset, amount }`

| Rule | Check | Reason |
|---|---|---|
| F1 | `asset` is in `ChainParams.assets` | `unknown_asset` |
| F2 | `amount` is at least 1 and equals that asset's `faucet_amount` | `wrong_faucet_amount` |
| F3 | `to` is not the sequencer | `invalid_recipient` |

Effect: the main balance of `to` increases by `amount`. Nothing is debited. `to` does not need to be registered.

`Settle { market, fills }`

| Rule | Check | Reason |
|---|---|---|
| S1 | `market` is in `ChainParams.markets` | `unknown_market` |
| S2 | `fills` has at least one item | `empty_settle` |
| S3 | for every fill: `maker` differs from `taker`; `price` is a multiple of `price_tick`; `qty` is a multiple of `qty_step` | `invalid_fill` |
| S4 | for every fill, in list order, after the effects of the fills before it: the buyer's trading balance of the quote asset is at least `quote`, and the seller's trading balance of the base asset is at least `qty` | `insufficient_balance` |

For one fill, `quote = price * qty / 10^8`, computed in 128 bits; it is an exact integer and at least 1 because of the market rule in section 8.2. The buyer is `taker` when `taker_side` is `Buy`, otherwise `maker`. The seller is the other one.

Effect of one fill: the buyer's trading balance of the quote asset decreases by `quote` and the seller's increases by `quote`. The seller's trading balance of the base asset decreases by `qty` and the buyer's increases by `qty`. `Settle` touches trading balances only. There are no fees in v1. If any fill fails, the whole transaction is invalid; fills are never applied in part.

### 8.6 State

Ledger state has three parts.

1. Accounts, keyed by address.
2. Live links, keyed by `LegacyId` (section 9.5).
3. Used link nonces, a set of 16-byte values (section 9.5).

`AccountState`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `address` | `Address` | |
| 2 | `keys` | `option<KeyState>` | none until `Register` |
| 3 | `nonce` | `u64` | next nonce for `Composite` transactions |
| 4 | `recovery_nonce` | `u64` | next nonce for `Recovery` transactions |
| 5 | `balances` | `list<BalanceEntry>(32)` | sorted by `asset`; an entry whose `main` and `trading` are both 0 is omitted |

`KeyState`

| # | Field | Type |
|---|---|---|
| 1 | `account_pk` | `[2624]` |
| 2 | `recovery_commit` | `[32]` |
| 3 | `account_generation` | `u32` |
| 4 | `recovery_generation` | `u32` |

`BalanceEntry`

| # | Field | Type | Meaning |
|---|---|---|---|
| 1 | `asset` | `AssetId` | |
| 2 | `main` | `u128` | spendable by `Transfer`; credited by `Transfer` and `Faucet` |
| 3 | `trading` | `u128` | the only balance `Settle` can change; backs orders |

An account has a state entry exactly when it is registered or has at least one non-zero balance. An unregistered account can receive but cannot send: it has to `Register` first, with nonce 0.

Order reservations, open orders, session grants and budgets are not ledger state. They live on the node (section 10) and are not in the state root.

### 8.7 Merkle trees and the state root

```
merkle_root(items):
    if items is empty: return SHA3-256( "NISCOA-MERKLE-EMPTY-V1" )
    level = [ SHA3-256( 0x00 || item ) for each item, in order ]
    while level has more than one hash:
        pair the hashes from the left: (0,1), (2,3), ...
        each pair becomes SHA3-256( 0x01 || left || right )
        a last hash without a partner moves up unchanged
    return the remaining hash
```

`tx_root` is `merkle_root` over `NCE(SignedTx)` of each transaction in block order. It commits to the signatures as well as the bodies.

`state_root` is `merkle_root` over the state leaves in this order:

| Order | Leaf: one prefix byte, then | One leaf per | Sorted by |
|---|---|---|---|
| 1 | `0x01`, then `NCE(AccountState)` | account with a state entry | the 33 address bytes |
| 2 | `0x02`, then `NCE(LinkRecord)` | live link | `NCE(legacy_id)` |
| 3 | `0x03`, then the 16 nonce bytes | used link nonce | the 16 nonce bytes |

All account leaves come first, then all link leaves, then all nonce leaves. Each leaf is one item of `merkle_root`.

The chain parameters and the sequencer are not state. They are fixed by the `chain_id` in every header.

The state root makes replay deterministic. No inclusion-proof format is defined in v1.

### 8.8 Blocks

`BlockHeader` (149 bytes)

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `chain_id` | `[32]` | |
| 3 | `height` | `u64` | parent height plus 1; 0 for genesis |
| 4 | `prev` | `[32]` | block hash of the parent; 32 zero bytes for genesis |
| 5 | `tx_root` | `[32]` | section 8.7 |
| 6 | `tx_count` | `u32` | number of transactions in the block |
| 7 | `state_root` | `[32]` | root of the state after the last transaction of this block |
| 8 | `time_ms` | `u64` | strictly greater than the parent's |

```
block_hash = SHA3-256( "NISCOA-BLK-V1" || NCE(header) )
```

`SignedBlock`

| # | Field | Type |
|---|---|---|
| 1 | `header` | `BlockHeader` |
| 2 | `txs` | `list<SignedTx>(1000)` |
| 3 | `sequencer_sig` | `[4691]` |

`sequencer_sig` is a composite signature over `NCE(header)` with ctx `niscoa/block/v1`, verified under `GenesisConfig.sequencer_account_pk`.

A block at height 1 or above is valid when all of the following hold. These are ledger rules.

1. `NCE(SignedBlock)` is at most `MAX_BLOCK_BYTES` and decodes under section 7.4.
2. `header.version` is 1 and `header.chain_id` is the chain id.
3. `header.height` is the parent's height plus 1 and `header.prev` is the parent's block hash.
4. `header.time_ms` is strictly greater than the parent's `time_ms`.
5. `header.tx_count` equals the number of transactions, which is at least 1 and at most `MAX_BLOCK_TXS`. Only the genesis block is empty.
6. `sequencer_sig` verifies.
7. `header.tx_root` equals the Merkle root of the transactions.
8. Every transaction is valid under section 8.5 when applied in order, starting from the parent's state, with `T = header.time_ms`. One invalid transaction makes the whole block invalid.
9. `header.state_root` equals the root of the resulting state.

Every time comparison in a ledger rule reads `header.time_ms`. No ledger rule reads a wall clock, and no state changes between blocks.

The genesis block is valid when its header has exactly the values of section 8.1, it has no transactions and `sequencer_sig` verifies.

A node that starts from a stored block log MUST replay it from the genesis block and MUST check every rule above for every block. A block that was not written completely is not part of the log.

### 8.9 Admission and block production

This section describes the sequencer node. Its rules are node rules unless they repeat a ledger rule.

1. The node keeps one **pending block**: the current head, a fixed `time_ms`, an ordered list of transactions, and the **pending state** that results from applying that list to the head state.
2. While the list is empty, the node sets the pending `time_ms` to `max(now_ms, head.time_ms + 1)` each time before it evaluates a transaction. Once the first transaction is admitted, the value stays fixed until the block is sealed.
3. A transaction is admitted when it passes every ledger rule of section 8.5 against the pending state with `T` = the pending `time_ms`, and every node rule. It is then appended to the list and applied to the pending state. Because the time is fixed first, a transaction that was admitted is valid in the block that carries it.
4. The **pending nonce** of an account is its nonce in the pending state. Several transactions of one account can enter one block, in nonce order. A transaction whose nonce is not exactly the pending nonce is rejected with `bad_nonce`; the node does not queue it.
5. A rejected transaction is not recorded anywhere and consumes no nonce.
6. The node also rejects a user transaction whose `valid_until_ms` is not 0 and is less than `now_ms` (`expired`).
7. No later than `block_interval_ms` after the pending `time_ms` was fixed, the node seals the block: it builds the header with that `time_ms`, signs it, writes the `SignedBlock` to durable storage, and only then makes it the head and reports its transactions as included.
8. If admitting a transaction would exceed `MAX_BLOCK_TXS` or `MAX_BLOCK_BYTES`, the node seals the pending block first and admits the transaction to the next one.
9. With an empty list the node produces no block.
10. `Faucet` and `Settle` transactions are built by the node, signed with the sequencer key, and admitted through the same steps with the sequencer's pending nonce. The node MUST refuse a transaction with tag 32 or 33 that a client submits (`sender_not_allowed`). When the node builds a `Faucet` transaction, and how often for one address, is node policy and not part of this document.
11. The pending list is not persistent. If the node stops before sealing, the pending transactions are lost. "Accepted" is not final. A transaction is final when the block that contains it is durable. A client that no longer finds its `txid` after a restart submits the transaction again.

### 8.10 Devnet reset

A reset creates a new `GenesisConfig` with a new `salt` and a new `created_at_ms`. Therefore:

- The `chain_id` changes. Every transaction, grant, order, cancel, revocation and link statement signed for the old chain is invalid on the new one.
- Every account, balance, link, used nonce, session and order of the old chain is gone.
- Keys and addresses do not change, because an address does not depend on the chain. Each account has to `Register` again and its generations start at 0. A wallet whose account had been rotated on the old chain derives generation 0 again.
- A recovery rotation therefore holds only on the chain where it was made. It does not carry over to a reset or to another network. If the rotation was made because the generation-0 account key leaked, whoever holds that key controls the address again on the new chain and can `Register` it first. The rotation also put the generation-0 `recovery_pk` in the old chain's log, so the recovery commitment no longer hides that key. Before a wallet signs a `RecoveryRotate` it MUST tell the user that the rotation holds on this chain only and that an account whose key leaked has to move to a new phrase.
- A wallet MUST compare the node's `chain_id` with the one it last saw and discard cached nonces, grants and session keys when it differs.
- A node MUST refuse to start when its data directory holds blocks of a different `chain_id` than its `GenesisConfig`.
- The sequencer key MAY be kept across resets. The salt alone makes the chain id new.

## 9. Wallet links (NLINK v1)

### 9.1 Overview

A link binds one legacy account (EVM, Bitcoin or Solana) to one Niscoa address. It is one human-readable statement signed twice.

1. The legacy wallet signs the statement in its native message format.
2. The Niscoa account signs a `Link` transaction that carries the statement fields and the legacy signature. The transaction signature is the second signature. It proves control of the Niscoa address and stops anyone binding a legacy account to an address they do not hold.

The `Link` payload carries fields, not text. The ledger renders the statement from the fields with the fixed templates of section 9.3 and checks the legacy signature over those bytes. No parser ever runs on signed text.

No ledger rule gives a balance or any right because of a link.

### 9.2 Legacy identity

| `LegacyId` variant | Bytes | Normalised text | Statement text |
|---|---|---|---|
| `Evm` | the 20-byte address | `eip155:0x` then 40 lower-case hex digits | `0x` then the EIP-55 mixed-case form |
| `BitcoinP2wpkh` | the 20-byte witness program | `bip122:` then the lower-case bech32 address | same as the normalised text |
| `Solana` | the 32-byte Ed25519 public key | `solana:` then the base58 public key | same as the normalised text |

- EVM: there is no chain number. One EVM key is one identity on every EVM chain.
- Bitcoin: mainnet P2WPKH only. The address is BIP-173 bech32 (not bech32m) with hrp `bc`, witness version 0 and a 20-byte program; it is 42 characters. Taproot, P2PKH, P2SH and other networks are not supported in v1. A wallet MUST detect such an address and say that it cannot be linked.
- Solana: base58 with the Bitcoin alphabet. The text MUST decode to exactly 32 bytes and re-encode to the same text. One key is one identity on every Solana cluster.
- The link index is keyed by `NCE(LegacyId)`. An interface that takes a legacy identity as text MUST convert it to the normalised text first and MUST reject text that does not convert.

User text. The conversion accepts exactly the forms below and rejects any other text. It removes no white space. The prefix is optional and, when present, is in lower case.

| Variant | Accepted text |
|---|---|
| `Evm` | `eip155:` (optional), then `0x`, then 40 hex digits that are all lower case, all upper case, or the EIP-55 mixed-case form of the address. Mixed case that is not the EIP-55 form is rejected. |
| `BitcoinP2wpkh` | `bip122:` (optional), then a mainnet P2WPKH address under the rules above, in all lower case or all upper case |
| `Solana` | `solana:` (optional), then base58 text that decodes to exactly 32 bytes and re-encodes to the same text |

### 9.3 Statement

Common rules

- The statement is ASCII. Lines are joined by one line feed (`0x0a`). There is no trailing line feed and no carriage return. Words are separated by one space.
- `<niscoa address>` is the sender of the `Link` transaction (`TxBody.account`) in the text form of section 5, with the hrp of the network.
- `<network name>` is `GenesisConfig.network_name`. `<chain id>` is the `chain_id` as 64 lower-case hex digits.
- `<nonce>` is `Link.nonce` as 32 lower-case hex digits.
- `<issued>` and `<expires>` are `Link.issued_at_ms` and `Link.expires_at_ms` rendered as `YYYY-MM-DDTHH:MM:SSZ`: UTC, proleptic Gregorian calendar, zero-padded, 20 characters, no fraction. Both values MUST be multiples of 1 000 and below 253 402 300 800 000 (year 10000).
- `<origin>` is `Link.origin`. An origin is `http://` or `https://`, then a host of 1 to 253 bytes from `a` to `z`, `0` to `9`, `.` and `-`, then optionally `:` and a port of 1 to 5 digits without a leading zero. It has no path, no trailing slash, no upper-case letter, and is at most 128 bytes.
- A rendered statement is never longer than 1 024 bytes.

Template for scheme `Eip191` (13 lines; lines 3 and 5 are empty). The shape follows EIP-4361 so that wallets which implement it compare the first line with the requesting site.

```
<origin> wants you to sign in with your Ethereum account:
<EIP-55 address>

Link this account to the Niscoa address <niscoa address> on network <network name>. Signing lets that address claim this account on Niscoa and reveals this account's public key. The link covers this account on every EVM chain. Sign only if you created that Niscoa address.

URI: <origin>
Version: 1
Chain ID: 1
Nonce: <nonce>
Issued At: <issued>
Expiration Time: <expires>
Resources:
- niscoa:chain:<chain id>
```

`Chain ID: 1` is fixed. It is a field EIP-4361 requires and does not limit the link to one EVM chain.

Template for schemes `Bip322Simple` and `SolanaRaw` (10 lines):

```
Niscoa wallet link v1
Origin: <origin>
Legacy account: <normalised legacy identity>
Niscoa address: <niscoa address>
Niscoa network: <network name>
Niscoa chain id: <chain id>
Nonce: <nonce>
Issued: <issued>
Expires: <expires>
Signing lets the Niscoa address above claim this account on Niscoa and reveals this account's public key. Sign only if you created that address.
```

Worked examples. The Niscoa address is the encoding of suite id `0x01` followed by 32 zero bytes; no key corresponds to it. The chain id and the nonce are placeholders. The legacy accounts are public test values: the EIP-55 example address, the BIP-173 example P2WPKH address, and the Solana public key of 32 zero bytes. The times are `issued_at_ms = 1 796 472 000 000` and `expires_at_ms = 1 796 472 600 000`. Nobody can sign these statements, so no signature is shown.

`Eip191` (686 bytes):

```
http://localhost:8787 wants you to sign in with your Ethereum account:
0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed

Link this account to the Niscoa address tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha on network niscoa-devnet. Signing lets that address claim this account on Niscoa and reveals this account's public key. The link covers this account on every EVM chain. Sign only if you created that Niscoa address.

URI: http://localhost:8787
Version: 1
Chain ID: 1
Nonce: 000102030405060708090a0b0c0d0e0f
Issued At: 2026-12-05T12:00:00Z
Expiration Time: 2026-12-05T12:10:00Z
Resources:
- niscoa:chain:0000000000000000000000000000000000000000000000000000000000000000
```

`Bip322Simple` (554 bytes):

```
Niscoa wallet link v1
Origin: http://localhost:8787
Legacy account: bip122:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4
Niscoa address: tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha
Niscoa network: niscoa-devnet
Niscoa chain id: 0000000000000000000000000000000000000000000000000000000000000000
Nonce: 000102030405060708090a0b0c0d0e0f
Issued: 2026-12-05T12:00:00Z
Expires: 2026-12-05T12:10:00Z
Signing lets the Niscoa address above claim this account on Niscoa and reveals this account's public key. Sign only if you created that address.
```

`SolanaRaw` (544 bytes):

```
Niscoa wallet link v1
Origin: http://localhost:8787
Legacy account: solana:11111111111111111111111111111111
Niscoa address: tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha
Niscoa network: niscoa-devnet
Niscoa chain id: 0000000000000000000000000000000000000000000000000000000000000000
Nonce: 000102030405060708090a0b0c0d0e0f
Issued: 2026-12-05T12:00:00Z
Expires: 2026-12-05T12:10:00Z
Signing lets the Niscoa address above claim this account on Niscoa and reveals this account's public key. Sign only if you created that address.
```

### 9.4 Schemes

A scheme is valid only with the `LegacyId` variant in its row. Any other pairing is rejected (`link_scheme_mismatch`). `legacy_sig` holds raw bytes. Text encodings such as hex or base64 are undone by the wallet before it builds the transaction.

| Scheme | `LegacyId` | `legacy_sig` |
|---|---|---|
| `Eip191` | `Evm` | exactly 65 bytes: `r [32]`, `s [32]`, `v [1]` |
| `Bip322Simple` | `BitcoinP2wpkh` | 45 to 108 bytes: the witness stack described below |
| `SolanaRaw` | `Solana` | exactly 64 bytes: `R [32]`, `S [32]` |

Below, `n` is the order of the secp256k1 group and `stmt` is the rendered statement.

`Eip191` acceptance

1. `r` and `s` are big-endian integers. `1 <= r < n` and `1 <= s <= (n - 1) / 2` (low s).
2. `v` is 27 or 28. A wallet that receives 0 or 1 from a signer adds 27 before it builds the transaction. A wallet that receives a high `s` replaces `s` by `n - s` and swaps `v` between 27 and 28; the result recovers to the same key.
3. `digest = Keccak-256( 0x19 || "Ethereum Signed Message:\n" || decimal(len(stmt)) || stmt )`. `decimal` is the byte length in ASCII decimal digits without leading zeros.
4. Recover the public key `Q` (SEC 1 version 2.0, section 4.1.6). `R` is the curve point with x coordinate `r` whose y coordinate is odd exactly when `v` is 28. `e` is the digest read as a big-endian integer. `Q = r^-1 * (s * R - e * G)`, with the inverse taken modulo `n` and `G` the base point. If no point `R` exists, or `Q` is the point at infinity, reject.
5. The last 20 bytes of `Keccak-256( Qx [32] || Qy [32] )` MUST equal `legacy_id.address`.

`Bip322Simple` acceptance (BIP-322 version 2.1.0, "simple" variant, P2WPKH only)

`legacy_sig` MUST be exactly these bytes and nothing more:

| Bytes | Content |
|---|---|
| 1 | `0x02`, the number of witness items |
| 1 | `L1`, from 9 to 72 |
| `L1` | a strict-DER ECDSA signature (BIP-66) followed by the sighash byte `0x01` |
| 1 | `0x21` |
| 33 | a compressed secp256k1 public key (first byte `0x02` or `0x03`) |

1. In the DER signature `1 <= r < n` and `1 <= s <= (n - 1) / 2`. The public key MUST be a point on the curve.
2. `RIPEMD-160( SHA-256( public key ) )` MUST equal `legacy_id.program`.
3. `message_hash = SHA-256( SHA-256(tag) || SHA-256(tag) || stmt )` with `tag = "BIP0322-signed-message"`.
4. Build `to_spend`, serialized without witness data (116 bytes, hex):

| Bytes | Content |
|---|---|
| 4 | `00000000`, version |
| 1 | `01`, input count |
| 32 | 32 zero bytes, previous transaction id |
| 4 | `ffffffff`, previous output index |
| 1 | `22`, script length (34) |
| 34 | `00 20`, then `message_hash` |
| 4 | `00000000`, sequence |
| 1 | `01`, output count |
| 8 | 8 zero bytes, value |
| 1 | `16`, script length (22) |
| 22 | `00 14`, then `program` |
| 4 | `00000000`, locktime |

Below, `H(x)` is SHA-256 applied twice: SHA-256 of the SHA-256 of `x`. `txid = H(to_spend)`, used in the byte order the hash outputs, not reversed.

5. Build the BIP-143 preimage for input 0 of `to_sign` (182 bytes, hex):

| Bytes | Content |
|---|---|
| 4 | `00000000`, version |
| 32 | hashPrevouts: `H` of the 36 outpoint bytes below |
| 32 | hashSequence: `H` of the 4 bytes `00000000` |
| 36 | the outpoint: `txid`, then `00000000` |
| 26 | the script code: `19 76 a9 14`, then `program`, then `88 ac` |
| 8 | 8 zero bytes, the amount |
| 4 | `00000000`, sequence |
| 32 | hashOutputs: `H` of the 10 bytes `00 00 00 00 00 00 00 00 01 6a` |
| 4 | `00000000`, locktime |
| 4 | `01000000`, sighash type |

6. ECDSA verification of `(r, s)` under the public key MUST succeed with `e = H(preimage)` read as a big-endian integer. `H(preimage)` is the digest itself and is not hashed again (in k256 this is `PrehashVerifier::verify_prehash`).

A Bitcoin signer returns base64 text, with the BIP-322 variant prefix `smp` when it follows the current BIP. The wallet turns that into the raw bytes above.

`SolanaRaw` acceptance

1. Strict Ed25519 verification (section 3.3) of `legacy_sig` over `stmt` under `legacy_id.pubkey` MUST succeed. The signature is over the statement bytes themselves, with no envelope.

Any failure in this section has the reason `invalid_legacy_signature`.

### 9.5 Ledger rules

`Link` rules, checked in this order after the common checks of section 8.5. `T` is the block's `time_ms`.

| Rule | Check | Reason |
|---|---|---|
| L1 | `scheme` and the `legacy_id` variant are a row of section 9.4, and `legacy_sig` has a length that row allows | `link_scheme_mismatch` |
| L2 | `origin` is an entry of `ChainParams.link_origins` | `link_origin_not_allowed` |
| L3 | `issued_at_ms` and `expires_at_ms` are multiples of 1 000 and below 253 402 300 800 000; `issued_at_ms < expires_at_ms`; `expires_at_ms - issued_at_ms <= MAX_LINK_VALIDITY_MS` | `link_time_invalid` |
| L4 | `issued_at_ms <= T + CLOCK_SKEW_MS` | `link_not_yet_valid` |
| L5 | `T < expires_at_ms` | `link_expired` |
| L6 | `nonce` is not in the set of used link nonces | `link_nonce_used` |
| L7 | no live link exists for `legacy_id` | `link_exists` |
| L8 | the sender holds fewer than `MAX_LINKS_PER_ACCOUNT` live links | `link_limit` |
| L9 | the legacy signature is accepted under section 9.4 for the statement rendered from this payload, `TxBody.account` and the chain's `GenesisConfig` | `invalid_legacy_signature` |

The statement's Niscoa address, network name and chain id are not carried in the payload. They are taken from the transaction and the chain, so they cannot disagree with them.

Effect: the nonce is added to the set of used link nonces, and this record becomes the live link for `legacy_id`:

`LinkRecord`

| # | Field | Type | Content |
|---|---|---|---|
| 1 | `legacy_id` | `LegacyId` | |
| 2 | `account` | `Address` | the Niscoa account that sent the `Link` |
| 3 | `scheme` | `LegacyScheme` | |
| 4 | `origin` | `string(128)` | |
| 5 | `nonce` | `[16]` | |
| 6 | `issued_at_ms` | `u64` | |
| 7 | `expires_at_ms` | `u64` | |
| 8 | `legacy_sig` | `bytes(128)` | |
| 9 | `height` | `u64` | height of the block that included the `Link` |
| 10 | `time_ms` | `u64` | `time_ms` of that block |

The record holds everything needed to render the statement again and re-verify the legacy signature.

Lifecycle

- **First valid link wins.** While a live link exists for a legacy identity, every other `Link` for it is rejected, whoever sends it and however recent its signature.
- `Unlink { legacy_id }` removes the live link. Rule U1: a live link exists for `legacy_id` (`link_not_found`). Rule U2: its `account` is the sender (`not_link_owner`). Only the Niscoa account that holds a link can remove it.
- After an `Unlink` the legacy identity can be linked again, to any address, with a new statement and a new nonce.
- Used link nonces are never removed in v1. A statement can therefore be used once, even after its link was removed.
- Expiry of the statement limits when a link can be recorded. A recorded link does not expire.

### 9.6 Wallet requirements

Sources of the legacy signature

- The web app MUST NOT ask for, derive from or store the seed phrase or private key of an existing wallet. The link page MUST state that the Niscoa web app never asks for the phrase or private key of another wallet.
- A wallet cannot tell a Niscoa phrase from the 24-word phrase of another wallet. Every screen that creates or restores a Niscoa phrase MUST tell the user to use only a phrase created by a Niscoa wallet and never to type the phrase of another wallet as a Niscoa phrase (section 6.1).
- In the web app the legacy signature comes from the user's own wallet (EIP-1193 `personal_sign`, a Solana wallet's `signMessage`) or is pasted by the user.
- For trying the flow without a wallet, the browser wallet MAY create a throwaway random legacy key in memory, sign the statement with it and discard it. The interface MUST label it "demo wallet: generated here, holds nothing". The ledger sees an ordinary link to a key that never held anything.
- Deriving legacy keys from a phrase exists only in the native wallet library and the CLI, for tests and for users who accept that risk on their own machine.

Before requesting a legacy signature a wallet MUST

- set `origin` to the origin of the page it runs on; a signer that is not a web page, such as the CLI, uses the first entry of `ChainParams.link_origins`;
- set `issued_at_ms` to the current time rounded down to a whole second, and `expires_at_ms` at most 600 000 ms later when a connected wallet signs at once, and at most `MAX_LINK_VALIDITY_MS` later otherwise;
- draw the nonce from the operating-system random number generator;
- show the statement exactly as it will be signed;
- show the Niscoa address in full and have the user confirm it;
- obtain an explicit acknowledgement that signing publishes the legacy account's public key;
- on a devnet, state that the network resets, that a link is erased with it and is evidence of nothing, and recommend a throwaway legacy wallet.

After the legacy wallet returns a signature and before the Niscoa key signs, the wallet MUST run the acceptance rules of section 9.4 itself and MUST check that the signing account is the account the user selected.

### 9.7 What a link does and does not prove

- A link shows that the legacy key signed a statement naming this Niscoa address, no later than the recorded block time. It does not show that one person controls both.
- The legacy side of a link is authorised by a classical signature alone. Nothing post-quantum protects it.
- A link protects nothing on the legacy chain. Funds there stay exactly as safe as that chain.
- Signing a statement reveals the public key of a hash-shielded account (an unspent Bitcoin P2WPKH address, an Ethereum account that never sent a transaction). That exposure is permanent and outlives a devnet reset.
- Anyone who obtains a valid legacy signature over a statement naming their own Niscoa address can record the link. A phished signature therefore takes the slot, and only the account that holds the link can remove it.
- For `Eip191`, a signature can be manufactured that recovers to an address whose private key nobody knows. A link to an EVM address that never signed anything else proves nothing.
- After a CRQC exists, every legacy account whose public key is known can be forged: every Solana account, every Ethereum account that has sent a transaction, Bitcoin P2PK, Taproot and reused addresses, and every account that has ever signed a message, including a link statement. New links from such accounts then prove nothing. Links recorded earlier remain evidence only as far as the recorded time is trusted.
- Recorded heights and times are exactly as trustworthy as the sequencer, which can rewrite history.
- Out of scope in v1: custodial accounts, contract wallets, multisig, and zero-knowledge proofs of seed knowledge.

## 10. Sessions and orders

A session lets a short-lived key trade without exposing the account key to every click. Sessions, orders and budgets live on the node. Unless a rule says "ledger rule", everything in this section is a node rule. `now_ms` is the node's clock, and it never decreases: the node uses the larger of its system clock and the largest `now_ms` it has used before. The node stores that largest value durably (section 10.11), so the rule also holds across a restart.

### 10.1 Session grant

`SessionGrant`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `chain_id` | `[32]` | |
| 3 | `account` | `Address` | the account that grants |
| 4 | `session_pk` | `[1984]` | well-formed (section 3.4); checked in step 5 of section 10.2 |
| 5 | `not_before_ms` | `u64` | |
| 6 | `expires_at_ms` | `u64` | greater than `not_before_ms`; `expires_at_ms - not_before_ms` is at most `MAX_GRANT_MS` |
| 7 | `salt` | `[16]` | random |
| 8 | `markets` | `list<MarketId>(64)` | not empty; sorted; the allow-list of markets |
| 9 | `budgets` | `list<Budget>(32)` | not empty; sorted by `asset` |

`Budget`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `asset` | `AssetId` | the asset an order gives up |
| 2 | `limit` | `u128` | at least 1; the largest cumulative amount of `asset` that orders under the grant may spend |
| 3 | `per_order_max` | `u128` | at least 1 and at most `limit`; the largest amount one order may spend |

`SignedGrant`

| # | Field | Type |
|---|---|---|
| 1 | `grant` | `SessionGrant` |
| 2 | `sig` | `[4691]`, account key, ctx `niscoa/grant/v1`, over `NCE(grant)` |

```
grant_id = SHA3-256( "NISCOA-GRANT-V1" || NCE(grant) )
```

A grant is an allow-list. Default deny applies everywhere:

- An order in a market that is not in `markets` is refused.
- An order whose spend asset has no budget is refused.
- A session key can place and cancel orders. Nothing else can be granted: no transfer, link, unlink, rotation, trading deposit or withdrawal, and no key change. Those need the account key or the recovery key.
- One session key is bound to exactly one grant.

A wallet MUST generate a new session key for every grant, MUST draw `salt` from the operating-system random number generator, and MUST set `not_before_ms` to its current time.

### 10.2 Opening a session

`SessionOpen`

| # | Field | Type |
|---|---|---|
| 1 | `version` | `u8`, 1 |
| 2 | `chain_id` | `[32]` |
| 3 | `grant_id` | `[32]` |
| 4 | `issued_at_ms` | `u64` |

The open request carries a `SignedGrant`, a `SessionOpen` and `open_sig [3373]`: the session key's signature over `NCE(SessionOpen)` with ctx `niscoa/session-open/v1`. That signature proves possession of the session key. A grant alone opens nothing.

The node checks, in this order:

| Step | Check | Reason |
|---|---|---|
| 1 | both objects decode under section 7.4, with the field rules of section 10.1 for `expires_at_ms`, `markets` and `budgets` | `malformed` |
| 2 | both `chain_id` values equal the chain id | `wrong_chain` |
| 3 | every market is in `ChainParams.markets` | `unknown_market` |
| 4 | every budget asset is in `ChainParams.assets` | `unknown_asset` |
| 5 | `session_pk` is well-formed | `invalid_key` |
| 6 | `open.grant_id` equals the `grant_id` of the grant | `grant_mismatch` |
| 7 | `grant.account` is registered in the pending state | `not_registered` |
| 8 | the grant signature verifies under the account's `account_pk` in the pending state | `invalid_signature` |
| 9 | `open_sig` verifies under `grant.session_pk` | `invalid_signature` |
| 10 | `open.issued_at_ms` is within `CLOCK_SKEW_MS` of `now_ms` | `stale_request` |
| 11 | `grant.not_before_ms <= now_ms + CLOCK_SKEW_MS` | `grant_not_yet_valid` |
| 12 | `now_ms < grant.expires_at_ms` | `grant_expired` |
| 13 | the grant is not revoked, and `grant.not_before_ms` is greater than the account's revocation floor (section 10.4) when one exists | `grant_revoked` |
| 14 | `session_pk` is not bound to a different `grant_id` | `session_key_reused` |

If all pass, the grant is **open**. Opening is idempotent: opening a grant that is already open returns the same session, the same read token and the current counters, and resets nothing. A revoked or expired grant can never be opened again.

A grant is verified under the account key in force at the time of opening. A grant signed by a key that has since been rotated away fails step 8.

### 10.3 Read token

Opening a session returns a read token: 32 bytes from the node's random number generator.

- The token is bound to the grant. It lets its holder read the orders and fills of the grant's account and subscribe to that account's private order and fill events.
- It is read-only. A node MUST NOT accept a read token on any request that changes state: placing or cancelling an order, opening or revoking a grant, or submitting a transaction.
- It stops working when the grant expires or is revoked. On every read the node checks the token against the grant's `expires_at_ms` with the `now_ms` of that read, and refuses it when `expires_at_ms` is at most `now_ms`, even before the node has processed the expiry (section 10.10).

### 10.4 Revocation by the account key

`GrantRevoke`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `chain_id` | `[32]` | |
| 3 | `account` | `Address` | |
| 4 | `grant_id` | `option<[32]>` | none revokes every grant of the account |
| 5 | `issued_at_ms` | `u64` | |

The request carries the `GrantRevoke` and `sig [4691]`: the account key's signature over its NCE with ctx `niscoa/grant-revoke/v1`.

| Step | Check | Reason |
|---|---|---|
| 1 | the object decodes | `malformed` |
| 2 | `chain_id` equals the chain id | `wrong_chain` |
| 3 | `account` is registered in the pending state | `not_registered` |
| 4 | the signature verifies under the account's `account_pk` in the pending state | `invalid_signature` |
| 5 | `issued_at_ms` is within `CLOCK_SKEW_MS` of `now_ms` | `stale_request` |
| 6 | when `grant_id` is present: that grant has been opened on this node and its `account` equals `account` | `unknown_grant` |

Repeats. The node keeps the NCE bytes of every `GrantRevoke` it has accepted until `now_ms` is greater than its `issued_at_ms + CLOCK_SKEW_MS`. After step 5 it compares the request's `GrantRevoke` with the kept ones. A request whose `GrantRevoke` is kept is a repeat: step 6 is skipped, the request changes nothing, and its answer is the list of revoked grants of the first answer with no cancelled orders. The signature takes no part in the comparison. After that time step 5 refuses the request.

Effect with a `grant_id`: that grant is revoked.
Effect without one: every open grant of the account is revoked, and the account's **revocation floor** is set to `issued_at_ms` if that is higher than the current floor. A grant of the account whose `not_before_ms` is not above the floor cannot be opened. The node keeps the floor until `now_ms` reaches the floor plus `MAX_GRANT_MS`. By then every grant it covers has expired, because such a grant's `not_before_ms` is at most the floor.

Revoking twice has no further effect. A repeat of an accepted request does not revoke grants opened after the first one. Revocation cancels the grant's resting orders (section 10.10).

A grant that the account key signed with a later `not_before_ms` can still be opened after a revoke-all. Only a key rotation invalidates every grant a key has ever signed.

There is no session-signed close in v1. It would need its own ctx and object, and is deferred (section 12). A wallet that wants to end a session without the account key cancels its orders and discards the session key.

### 10.5 Order intent

Every order is a limit order. A market order is expressed as a limit order with `tif = Ioc` at a price that crosses the book.

`OrderIntent`

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `chain_id` | `[32]` | |
| 3 | `account` | `Address` | MUST equal the grant's account |
| 4 | `grant_id` | `[32]` | |
| 5 | `market` | `MarketId` | |
| 6 | `side` | `Side` | |
| 7 | `price` | price (`u64`) | limit price, 1 to 2^63 - 1 |
| 8 | `qty` | quantity (`u64`) | at least 1 |
| 9 | `tif` | `Tif` | |
| 10 | `post_only` | `bool` | |
| 11 | `client_id` | `[16]` | random; unique within the grant |
| 12 | `expires_at_ms` | `u64` | the order stops existing at this time |

`SignedOrder`

| # | Field | Type |
|---|---|---|
| 1 | `intent` | `OrderIntent` |
| 2 | `sig` | `[3373]`, session key, ctx `niscoa/order/v1`, over `NCE(intent)` |

`expires_at_ms` is the lifetime of the order, not only a deadline for delivery. An intent that has not been submitted stays usable until that time, so a wallet that wants a tight bound sets a near expiry.

### 10.6 Order evaluation

The node runs these checks in this order on a `SignedOrder`. The first failure refuses the order.

The **spend** of an order is what it gives up:

```
buy:   spend asset = quote asset of the market,  spend = ceil( price * qty / 10^8 )
sell:  spend asset = base asset of the market,   spend = qty
```

The product is taken in 128 bits. For every order that passes steps 12 and 13 the division is exact (section 8.2), so the ceiling changes nothing; it is stated so that an implementation never rounds in the trader's favour.

| Step | Check | Reason |
|---|---|---|
| 1 | the `SignedOrder` decodes under section 7.4 | `malformed` |
| 2 | `intent.chain_id` equals the chain id | `wrong_chain` |
| 3 | `intent.grant_id` is a grant that has been opened on this node | `unknown_grant` |
| 4 | the grant is not revoked | `grant_revoked` |
| 5 | `now_ms < grant.expires_at_ms` | `grant_expired` |
| 6 | `sig` verifies under `grant.session_pk` | `invalid_signature` |
| 7 | `intent.account` equals `grant.account` | `account_mismatch` |
| 8 | `now_ms < intent.expires_at_ms` | `intent_expired` |
| 9 | `intent.expires_at_ms <= grant.expires_at_ms` | `expiry_beyond_grant` |
| 10 | `client_id` has not been seen under this grant. The node then records it as seen, whatever the later steps decide | `duplicate_client_id` |
| 11 | `market` is in `grant.markets` | `market_not_allowed` |
| 12 | `price` is a multiple of the market's `price_tick` | `invalid_price` |
| 13 | `qty` is a multiple of `qty_step` and at least `min_qty` | `invalid_qty` |
| 14 | `post_only` is false, or `tif` is `Gtc` | `invalid_order` |
| 15 | the grant has a budget for the spend asset | `no_budget` |
| 16 | `spend <= budget.per_order_max` | `per_order_limit` |
| 17 | `charged + spend <= budget.limit`, with `charged` from section 10.8 | `budget_exhausted` |
| 18 | the account's trading balance of the spend asset in the pending state, minus its reservation (section 10.8), is at least `spend` | `insufficient_balance` |
| 19 | when `post_only` is true and the order is a buy: no resting sell has a price at most the order's price. When it is true and the order is a sell: no resting buy has a price at least the order's price | `post_only_would_cross` |

If all pass the order is **accepted**: the node assigns an `order_id`, adds `spend` to `charged`, and hands the order to the matching engine.

- `order_id` is a `u64` chosen by the node. It starts at 1, increases, and is never reused on a chain, across restarts included.
- An intent that passed step 10 has consumed its `client_id` even when a later step refuses it. The wallet signs a new intent with a new `client_id` to try again.
- Every market in `grant.markets` was checked against `ChainParams.markets` when the grant was opened (section 10.2, step 3). Steps 12 and 13 therefore always find a `MarketSpec`.
- Steps 1, 2, 5, 7 to 9 and 11 to 17 need only the grant, the intent, the chain parameters, the time and the grant's counters. A wallet can run them locally before it signs.

### 10.7 Matching and settlement

The node keeps one order book per market. The sequencer is trusted for matching in v1; the ledger cannot check these rules.

- An incoming buy matches the lowest-priced resting sell whose price is at most the buy's limit. An incoming sell matches the highest-priced resting buy whose price is at least the sell's limit. Among resting orders at one price the oldest matches first.
- A fill happens at the resting order's price. Its quantity is the smaller of the two remaining quantities.
- Self-trade prevention: if the resting order that would match next belongs to the same account, the incoming order's remainder is cancelled and the resting order is left unchanged.
- Matching repeats until the incoming order is filled, nothing matches, or self-trade prevention cancels the remainder. A `Gtc` remainder that was not cancelled then rests on the book. An `Ioc` remainder is cancelled.
- The matching engine never refuses an order that passed section 10.6. If it does, the node has a fault and MUST stop.
- For every incoming order that produced fills the node builds `Settle` transactions with those fills in match order, at most `MAX_FILLS` each, and admits them to the pending block (section 8.9) before it processes the next order.
- If a `Settle` built by the node is not valid against the pending state, the node has a fault. It MUST stop. It MUST NOT apply fills in part or skip them.
- A fill is final when the block that contains its `Settle` is durable. Until then it is provisional and is lost if the node stops.

### 10.8 Budget and reservation arithmetic

Two quantities are tracked. Both use `spend(side, price, quantity)` from section 10.6.

**Budget charge**, per grant and asset: `charged`, a `u128`.

| Event | Change to `charged` |
|---|---|
| order accepted | plus `spend(side, price, qty)` |
| fill | none. Filled spend is never given back, even when the fill price was better than the limit |
| order ends with an unfilled remainder `r` (cancel, `Ioc` remainder, self-trade cancel, order expiry, grant expiry, revocation, rotation) | minus `spend(side, price, r)` |
| order refused at any step of section 10.6 | none; nothing was charged |

So `charged` is the spend of everything filled, valued at each order's own limit price, plus the spend of what is still open.

**Reservation**, per account and asset: the sum of `spend(side, price, remaining)` over the account's open orders, across all its grants. It is derived from the open orders and is not stored in the ledger.

- Available trading balance = trading balance in the pending state minus reservation. Step 18 of section 10.6 checks against it.
- A fill reduces the remaining quantity, so the reservation falls by the spend of the filled part at the limit price. The `Settle` debits the actual amount, which is never more.
- `TradingWithdraw` node rule: the node refuses to admit a withdrawal that would leave the trading balance of that asset below the account's reservation (`reserved_by_orders`). This is enforced by the node at admission. It is not a ledger rule and a validator replaying blocks does not check it.

### 10.9 Cancel

`CancelIntent`

| # | Field | Type |
|---|---|---|
| 1 | `version` | `u8`, 1 |
| 2 | `chain_id` | `[32]` |
| 3 | `grant_id` | `[32]` |
| 4 | `order_id` | `u64` |
| 5 | `issued_at_ms` | `u64` |

The request carries the `CancelIntent` and `sig [3373]`: the session key's signature over its NCE with ctx `niscoa/cancel/v1`.

| Step | Check | Reason |
|---|---|---|
| 1 | the object decodes | `malformed` |
| 2 | `chain_id` equals the chain id | `wrong_chain` |
| 3 | `grant_id` is a grant that has been opened on this node | `unknown_grant` |
| 4 | the grant is not revoked | `grant_revoked` |
| 5 | `now_ms < grant.expires_at_ms` | `grant_expired` |
| 6 | `sig` verifies under `grant.session_pk` | `invalid_signature` |
| 7 | `issued_at_ms` is within `CLOCK_SKEW_MS` of `now_ms` | `stale_request` |
| 8 | an order with `order_id` exists and belongs to `grant.account` | `order_not_found` |
| 9 | that order is open | `order_not_open` |

Effect: the order's remainder is cancelled. Any open session of an account can cancel any open order of that account, whichever grant placed it. The budget charge is released to the grant that placed the order.

A cancel that is replayed within the time window finds the order closed and is refused. Order ids are never reused, so it can never hit another order.

### 10.10 Lifecycle

| Event | Effect |
|---|---|
| an order reaches its `expires_at_ms` | its remainder is cancelled |
| a grant reaches its `expires_at_ms` | its resting orders are cancelled; its read token stops working; its state may be deleted; it can never be opened again |
| `GrantRevoke` | the named grant, or every open grant of the account, is revoked; resting orders placed under a revoked grant are cancelled; the revoked flag is kept until the grant's `expires_at_ms` |
| a `RecoveryRotate` of the account is admitted to the pending block | every grant of the account is revoked at once, with the same effects; grants signed by the old key can no longer be opened |
| the node restarts | every order book is empty; see section 10.11 |
| devnet reset | everything is gone (section 8.10) |

Every cancellation in this table releases the budget charge and the reservation of the unfilled remainder (section 10.8).

Before the node handles a request that can change state at `now_ms`, it cancels every order whose `expires_at_ms` is at most `now_ms` and ends every grant whose `expires_at_ms` is at most `now_ms`, with the effects of the table above. An expired order is therefore never matched, whenever the node's timer last ran. A read changes nothing. It MAY be answered from state the node produced before the read, so it can still show an order or a grant that has reached its `expires_at_ms` as open until the node next processes expiry. The read token is the exception: it is checked at the time of the read (section 10.3).

### 10.11 Durable session state

All session state is keyed by `grant_id`. The node MUST write each of the following to durable storage before it acknowledges the request that changed it, and MUST keep it until the grant's `expires_at_ms`:

- the opened `SignedGrant`, the binding of its `session_pk` to its `grant_id`, and its read token;
- the revoked flag;
- every `client_id` seen under the grant;
- per budget asset, the pair (`charged`, `open`), where `open` is the part of `charged` that belongs to unfilled remainders of open orders.

It MUST also keep, with the same rule for when they are written:

- each account's revocation floor, until `now_ms` reaches the floor plus `MAX_GRANT_MS`;
- the NCE bytes of each accepted `GrantRevoke` and the list of grants its first answer revoked, until `now_ms` is greater than its `issued_at_ms + CLOCK_SKEW_MS` (section 10.4);
- the last assigned `order_id`, for the life of the chain;
- the largest `now_ms` used (section 10), written at least together with every other write of this section.

A command can produce several `Settle` transactions, and admitting one of them can seal a block (section 8.9 step 8). Before a block that contains a `Settle` becomes durable, the node MUST write to durable storage the session state that the command producing that `Settle` has changed so far, the last assigned `order_id` included.

Order books are not persistent. After a restart there are no open orders: for every grant and asset the node subtracts `open` from `charged` and sets `open` to 0. A fill whose `Settle` was not in a durable block before the stop never happened on the ledger; its budget charge is not given back.

A restart therefore never resets a budget, never forgets a revocation and never accepts a `client_id` twice.

## 11. Threat model

| Attacker capability | Can | Cannot | Mitigation and residual risk |
|---|---|---|---|
| A quantum computer that breaks elliptic curves (CRQC) | Forge the Ed25519 half of any composite. Forge legacy signatures of any EVM, Bitcoin or Solana key whose public key is known, and so record new links for them. | Forge an account, session or block signature, which also needs ML-DSA. Forge a recovery signature. Decrypt anything: v1 encrypts nothing on the ledger. | ML-DSA in every composite; SLH-DSA for recovery. The composite is then exactly as strong as ML-DSA. Links: section 9.7. |
| A break of ML-DSA while no CRQC exists, or a fault in the ML-DSA or Ed25519 code that leaks only one component key | Nothing alone. | Forge a composite. The other half still holds. | The AND-composite. The two component keys come from separate HKDF outputs (labels `mldsa87/xi` and `ed25519/seed`, section 6.1), so a leak of one does not reveal the other. |
| A break of ML-DSA together with a CRQC, or a fault that leaks a whole account secret (both `xi` and `ed_seed`) | Spend from affected accounts. | Use the recovery path. | For one leaked account key, `RecoveryRotate` restores control of the address on that chain (section 8.10). For a break of the algorithms it does not help: the new key is of the same kind, and changing suite is reserved. Balances already moved are gone. |
| A flaw in SLH-DSA or in its verifier, or one faulted recovery signature | Take over any account whose recovery public key is public. It becomes public when the recovery key first signs and stays public unless that rotation installs a new commitment. A new commitment does not carry over to a devnet reset or to another network: there the address is back at generation 0, and the generation-0 recovery public key is in the old chain's log (section 8.10). The takeover is immediate and permanent. | Take over an account whose recovery key has never signed, without also finding a SHA3-256 preimage of its commitment. | The recovery commitment; wallets install a new commitment in every rotation; signers verify before release; the unaudited `slh-dsa` crate is differentially tested against a second implementation, malformed signatures included. Residual: account control is "composite or recovery", so a second, independent signature scheme can lose an account. |
| A leaked recovery key | Rotate the account to their own keys at once. Nothing can veto or delay it. Total, permanent loss. | | None in the protocol. In v1 the recovery key comes from the same phrase as the account key and cannot be kept in a separate place. |
| A stolen account key, without the phrase | Transfer every main balance immediately. Withdraw trading balances. Sign and revoke grants. Link and unlink. | Change the keys. Block or delay a recovery rotation: recovery uses its own nonce and no account-key action cancels it. | `RecoveryRotate` returns the address to its owner on that chain (section 8.10) and revokes all grants. There is no timelock: balances the thief moved first are lost. |
| A stolen phrase, or an unlocked keystore | Everything the owner can do, with both keys. | | None. The owner's only move is to transfer balances to a new account from a new phrase before the thief does. |
| A stolen keystore file | Guess the password offline at Argon2id cost. In a browser, any script of the web app's origin can read the stored file. | Read the entropy without the password. | Argon2id parameters; password strength is the residual. Browser keystores use the weaker 64 MiB setting. |
| A crafted keystore file given to a user | Learn which of several candidate passwords the user typed, from whether unlocking succeeded (XChaCha20-Poly1305 is not key-committing). | | Accepted risk. Wallets open only keystores the user created. |
| A stolen session key | Place orders in the granted markets until the grant ends, at prices the attacker chooses, and cancel every open order of the account in any market, whichever grant placed it (section 10.9). By trading against their own orders they can take up to each budget's `limit` of each budgeted asset. | Exceed a budget. Place orders in other markets. Transfer, withdraw, link or rotate. Outlive the grant (at most 24 hours). | Budgets, the market allow-list, expiry, `GrantRevoke` by the account key, revocation on rotation. Residual: the full budget, since v1 grants have no price limit. |
| A stolen read token | Read the account's orders and fills until the grant ends. | Change anything. | Read-only by rule (section 10.3). Fills are public on the ledger anyway. |
| A captured grant without its session key | Nothing. | Open the session; that needs a signature by the session key. | Proof of possession (section 10.2). |
| Control of the sequencer node | The sequencer key lives on the node. A compromised node can move every trading balance through `Settle`, at any price and without any order; mint faucet assets; censor, reorder and withhold transactions; ignore every node rule of section 10; and rewrite devnet history, including the heights and times that links record. It also holds the key of any bot account the node runs. | Debit a main balance, change an account's keys, or create or remove a link, without that account's signature. It holds no user key. | Devnet matching and settlement are trusted to the sequencer in v1. Users choose how much to move to a trading balance. The block log lets anyone detect, but not prevent, what the sequencer did. The sequencer account cannot rotate: a leaked sequencer key stays valid until the devnet is reset with a new key. |
| Whoever serves the web app, or a dependency in its bundle | Ship wallet code that sends the phrase away at the next unlock or signs what the user did not ask for. Every key entered in that browser is lost. | Read keys from a wallet they did not serve. | Open source; a strict Content-Security-Policy; the wallet runs in its own worker, so scripts on the page thread cannot read its memory, although they can still ask it to sign; the web app can be hosted separately from any node; the CLI for higher assurance. Residual: a web-delivered wallet is only as honest as its host. |
| A network attacker who records and replays messages | Replay a `SessionOpen`, `GrantRevoke` or `CancelIntent` within 60 s; each is idempotent or refused, and a repeated `GrantRevoke` changes nothing (section 10.4). Obtain the read token of a session by replaying its open request within 60 s. | Replay a transaction (account nonce, recovery nonce), an order (`client_id` kept until the grant ends), a link statement (nonce kept for the life of the chain), or anything on another network or after a reset (`chain_id` in every signed structure). | The retained sets of sections 8.6 and 10.11. Replay protection across resets rests on the fresh genesis salt. Residual: a replayed open request returns the read token, which only reads (section 10.3). |
| A site that asks a user to sign a link statement naming the attacker's address | Record that link if the user signs: it occupies the legacy account's slot until the attacker unlinks, and the legacy public key is published. | Use an origin outside `link_origins` and still have the link accepted. Gain any balance or right. | The origin allow-list; the EIP-4361 shape, which lets supporting wallets warn on a foreign site; the statement text; the wallet requirements of section 9.6. Residual: a user who signs anyway. |
| Someone else who holds a legacy key (a thief today, anyone with a CRQC later) | Link that legacy account to their own address if it has no live link. | Replace or remove an existing link. | First valid link wins. A link is evidence of a signature, not of ownership (section 9.7). |
| Anyone sending many requests | Grow the state and the block log: registering, transferring to new addresses and linking cost nothing. | | No fees in v1. Rate limits on the node only. |
| The operator resetting the devnet | Erase all accounts, balances, links and sessions. | | None. Devnet assets have no value and devnet links are evidence of nothing. |

Implementation requirements

- ML-DSA and SLH-DSA signing MUST use the randomized entry points with fresh randomness. Every operation that draws randomness MUST return an error when the generator fails.
- Lengths MUST be checked before they are passed to the SLH-DSA library; the library aborts on a seed or randomness slice of the wrong length.
- The RustCrypto `ml-dsa` and `slh-dsa` crates have not been independently audited. They sit behind traits and are differentially tested against a second implementation, including malformed keys and signatures.
- Secret types are zeroized on drop and have no debug output that prints secrets.
- Ed25519 points MUST be decoded canonically, as section 3.3 requires: an encoding whose y coordinate is not below 2^255 - 19 is rejected. In curve25519-dalek 5.1.0 the canonical decoder is `CompressedEdwardsY::decompress_rfc8032`. `CompressedEdwardsY::decompress`, and therefore `ed25519_dalek::VerifyingKey::from_bytes`, accept non-canonical encodings and MUST NOT decide whether a key is well-formed.
- Legacy ECDSA verification MUST enforce low s explicitly; recovery functions do not.
- Address decoding MUST use a bech32m-only decoder. A decoder that also accepts the original bech32 checksum gives two valid strings per address.

## 12. Deferred to a later version

Nothing in this section is part of v1. An implementation MUST reject the reserved tags and identifiers named here and MUST NOT derive a key with the reserved label.

Protocol

| Not in v1 | Reserved | Consequence of not having it |
|---|---|---|
| A hybrid KEM (X-Wing: ML-KEM-768 with X25519, still an Internet-Draft), a `SetKemKey` payload, sealed memos, KEM keys in accounts | payload tag 2; HKDF label `xwing/seed`; suite id `0x02` | Nothing on the ledger is confidential. Memos are public plaintext. X-Wing targets 128-bit security, below the signatures; a category-5 hybrid KEM is required before a KEM protects anything of long-term value. |
| Rotation signed by the account key, with a timelock and a recovery-key cancel (`Rotate`, `CancelRotation`, a pending-rotation record in the account, a `rotation_delay_blocks` chain parameter) | payload tags 6 and 7 | Only the recovery key changes keys, with a 29 792-byte signature each time. No delay stands between a stolen recovery key and the account. |
| Proof of possession of the new keys in a rotation | | A wallet fault can install an account key nobody holds (repairable by another rotation) or a recovery commitment nobody can open (permanent). |
| Suite tags inside keys and signatures; changing suite by rotation | | An S1 account stays S1. Moving to a later suite means a new address and transferring balances. If ML-DSA and Ed25519 both fail, recovery cannot move an account to safety. |
| A mode in which every transaction needs the recovery key | | Same as above: no hash-only fallback for an existing account. |
| A recovery key from a second phrase or cold storage; a keystore that holds signing keys only | | Whoever gets the phrase or the unlocked keystore gets both keys. Rotating to keys of another phrase is not possible, because the address could no longer be recomputed from the phrase. |
| Network-separated key derivation | | The same keys on every network. A phrase exposed on a devnet is exposed everywhere. |
| A BIP-39 passphrase | | No second factor on the phrase. |
| A key-committing keystore cipher | | The crafted-file risk in section 11. |
| Signing of free-form user messages with the account key | | An owner cannot prove control of an address off-ledger. |
| `LinkCommit`: record a hidden commitment first, reveal the link later | payload tag 4 | Linking always publishes the legacy public key at once. |
| BIP-137 signatures; the Solana off-chain message envelope; Taproot, P2PKH and P2SH addresses; contract wallets, multisig, custodial accounts | scheme ids 3 and 5 | Owners of such accounts, and of hardware wallets that sign only the Solana off-chain format, cannot link. |
| Replacing or evicting a link with a newer legacy signature | | A link obtained by phishing stays until the Niscoa account that holds it unlinks. |
| Removal of used link nonces | | The set grows for the life of the chain. |
| Link sunset and lattice sunset (governance) | `ChainParams.link_sunset_height`, unset | Non-normative note. Link sunset: once a CRQC exists new links prove nothing and should be refused from a set height. Lattice sunset: if ML-DSA is weakened, composite signatures need an end date and accounts need a move to a successor suite. v1 has no governance code and neither rule is in force. Both only help accounts that act before an attacker does. |
| Signed request envelopes and header signatures (ctx `niscoa/req/v1`), a login challenge (ctx `niscoa/auth/v1`), idempotency keys, a node endpoint that simulates grant evaluation | the two ctx strings are unassigned and MUST NOT be accepted | Every authenticated action is one of the typed objects of section 10. There is no sign-in by signature. A wallet previews grant evaluation locally (section 10.6). |
| A close message signed by the session key | | Ending a session early and cancelling all its orders in one step needs the account key. |
| A price limit in grants | | A stolen session key can lose the whole budget at the worst price. |
| Market orders, fill-or-kill, amend, and self-trade modes other than cancel-taker | `Tif` tag 3 | A marketable limit with `Ioc` stands in for a market order. Changing an order is cancel plus place. |
| Verifiable settlement: grants on the ledger and both signed intents inside each fill | | Fills are trusted to the sequencer (section 11). |
| Order books that survive a restart; a durable pending list | | A restart cancels every resting order and loses unsealed transactions and fills. |
| Inclusion proofs and light clients | | The state root serves replay only. A client trusts the node it asks. |
| Fees | | Spam is limited by rate limits alone. |
| More than one validator; post-quantum BFT consensus | | One sequencer. See section 11. |
| A main network | hrp `nis`; `NetworkKind` tag 1 | v1 software exposes `tnis` only. A `GenesisConfig` with tag 1 does not decode (`malformed`). |

Product features outside the protocol, listed so that the scope of v1 is stated in one place.

| Not in v1 | Consequence |
|---|---|
| A market-data proxy in the node, and the feed's native transport inside the node | Each user's own client reads market data from the venue. The node relays none. |
| Paper trading: latency simulation, trade-through fills capped by the trade's quantity, quote assets other than USD, short positions | Paper results are simpler than a real venue: no latency, a trade through the price of a resting paper order fills all of it, USD-quoted pairs only, long positions only. |
| Import and export of appearance settings as JSON; live contrast badges | Colour schemes stay in the browser that made them. |
| A designed layout below 1024 px | Small screens get a simple stacked fallback. |

## 13. Test vectors

An implementation MUST produce each vector below, check it against a second implementation where one exists, and freeze it in its test suite. A change that alters a frozen vector is a protocol change. This document names the vectors; it does not contain their bytes.

Composite and recovery signatures

| Name | Content |
|---|---|
| `composite/rfc10073-mldsa65-ed25519` | RFC 10073 Appendix E vector for `id-MLDSA65-Ed25519-SHA512`, verified through the generic combiner |
| `composite/rfc10073-mldsa44-ed25519` | RFC 10073 Appendix E vector for `id-MLDSA44-Ed25519-SHA512`, same code |
| `composite/account-kat` | fixed `xi` and `ed_seed`, fixed ctx and message: the public key, `M'`, and a stored signature that verifies |
| `composite/session-kat` | the same for a session key |
| `composite/reject` | one case each: wrong signature length, wrong key length, trailing byte, tampered ML-DSA half, tampered Ed25519 half, wrong label, wrong ctx, halves taken from two valid signatures by different keys |
| `ed25519/strict` | non-canonical `A`, non-canonical `R`, small-order `A`, small-order `R`, `S` not below `L`; each rejected |
| `ed25519/edge-cases` | published Ed25519 edge-case vectors generated independently of this project, for example those of Project Wycheproof, run through the strict check of section 3.3 as the composite verifier and the `SolanaRaw` verifier use it. Where a vector expects acceptance but breaks a rule of section 3.3, the rule wins and the test records a rejection. |
| `key/well-formed` | accepted and rejected account and session public keys under section 3.4. The rejected keys include an account key and a session key whose Ed25519 part is the 32 bytes `f0`, then thirty `ff`, then `7f`: y = 2^255 - 16, which is 2^255 - 19 plus 3, with sign bit 0. A decoder that reduces y accepts it as a point that does not have small order. Both keys are rejected with `invalid_key`. |
| `recovery/kat` | fixed 96-byte seed: the public key and its `recovery_commit`; a stored signature over a fixed `TxBody` that verifies |
| `recovery/reject` | wrong length, tampered signature, wrong ctx, public key that does not match the commitment |

Derivation, addresses, keystore

| Name | Content |
|---|---|
| `derive/phrase-to-seed` | fixed entropy: the 24 words and the 64-byte seed |
| `derive/info` | the `info` bytes for several (index, generation, label) triples, including the two in section 6.1 |
| `derive/keys-g0` | fixed entropy, index 0: `xi`, `ed_seed`, the 96-byte recovery seed, and the three public keys at generation 0 |
| `derive/keys-g1` | the same at account generation 1 and recovery generation 1 |
| `address/from-entropy` | fixed entropy: `recovery_commit`, commitment, payload and the `tnis` address; the address is unchanged at generation 1 |
| `address/zero-payload` | the address of suite id `0x01` and a zero commitment, as used in section 9.3 |
| `address/reject` | upper case, mixed case, original bech32 checksum, wrong hrp, `nis` hrp, wrong length, non-zero padding, unknown suite id |
| `keystore/decrypt` | a fixed 121-byte file and password: the decoded `KeystorePayload` |
| `keystore/reject` | each reader rejection of section 6.4, and a wrong password |
| `keystore/password-nfkc` | two spellings of one password that normalise to the same bytes open the same file |

Canonical encoding and ledger

| Name | Content |
|---|---|
| `nce/primitives` | each type of sections 7.1 and 7.2: a value and its bytes |
| `nce/reject` | one case for each rejection of section 7.4 |
| `nce/genesis-config` | a fixed `GenesisConfig` with the devnet default parameters: its bytes |
| `chain-id/fixed-genesis` | the `chain_id` of that `GenesisConfig` |
| `nce/tx-body` | one `TxBody` per payload of section 8.4: bytes and `txid` |
| `nce/signed-tx` | a `SignedTx` with `Composite` auth and one with `Recovery` auth: bytes |
| `merkle/shapes` | roots for 0, 1, 2, 3, 5 and 8 items |
| `state/account-leaf` | an unregistered account with one balance; a registered account with two assets and one zero entry omitted: leaf bytes |
| `state/link-leaf` | a `LinkRecord`: leaf bytes |
| `state/root` | a small state with accounts, one link and one used nonce: the `state_root` |
| `nce/block-header` | a header: bytes and block hash |
| `block/genesis` | the genesis header and its hash for the fixed `GenesisConfig` |
| `ledger/validation` | for every reason in sections 8.5 and 9.5, a transaction that is refused with exactly that reason. The cases include a `RecoveryRotate` whose `new_account_pk` has the Ed25519 part of `key/well-formed` above, refused with `invalid_key`. |
| `ledger/replay` | a block log replayed twice gives the same state root at every height |

Links

| Name | Content |
|---|---|
| `link/statement-eip191` | fixed fields: the statement string of section 9.3 |
| `link/statement-bip322` | the same for `Bip322Simple` |
| `link/statement-solana` | the same for `SolanaRaw` |
| `link/time-format` | times rendered at second, day, month, leap-day and year boundaries |
| `link/legacy-id` | text to `LegacyId` and back for each variant: each accepted user form of section 9.2 with and without its prefix, and rejected spellings (mixed case that is not EIP-55, mixed-case bech32, an upper-case prefix, surrounding white space) |
| `link/eip191-accept` | a statement signed by a fixed test key: accepted |
| `link/eip191-reject` | high s, `v` of 0, 1 and 29, `r` of zero, `r` not below `n`, wrong address |
| `link/bip322-bip-vectors` | the P2WPKH "simple" vectors published with BIP-322: message hash, `to_spend` id, and signature acceptance |
| `link/bip322-reject` | three witness items, non-minimal length byte, sighash byte other than `0x01`, uncompressed key, high s, non-strict DER, trailing byte, wrong program |
| `link/bip322-client-text` | the wallet layer turns the BIP's base64 text, with and without the `smp` prefix, into the same raw `legacy_sig` bytes |
| `link/ecdsa-edge-cases` | published secp256k1 ECDSA edge-case vectors, for example those of Project Wycheproof, run through the `Eip191` and `Bip322Simple` verifiers |
| `link/solana-accept` and `link/solana-reject` | a statement signed by a fixed test key; the strict Ed25519 rejections |

Sessions and orders

| Name | Content |
|---|---|
| `nce/session-grant` | a grant: bytes and `grant_id` |
| `nce/session-open`, `nce/grant-revoke`, `nce/order-intent`, `nce/cancel-intent` | one value each: bytes |
| `session/open-table` | for every reason in section 10.2, a request refused with exactly that reason |
| `order/evaluation-table` | for every reason in section 10.6, an order refused with exactly that reason, and one accepted |
| `order/spend` | spend of buys and sells, including the largest price and quantity |
| `order/budget-lifecycle` | accept, partial fill at a better price, cancel: `charged` and the reservation after each step |
| `session/restart` | counters before and after the restart rule of section 10.11 |
