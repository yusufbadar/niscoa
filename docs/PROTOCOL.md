# Niscoa Protocol v1 (devnet draft)

Status: draft for the first devnet. Nothing here has been independently audited.
The protocol composes standardized primitives only. It defines no new cryptographic primitive.

## 1. Goals and non-goals

Goals

1. Account ownership that survives a cryptographically relevant quantum computer (CRQC) and survives a break of any single hardness assumption.
2. Keys are created and used on the owner's device. No server ever holds a secret.
3. Every key, signature and address names its suite, so algorithms can be replaced without a new address format.
4. A clear path for owners of existing wallets (Bitcoin, Ethereum, Solana) to bind them to a Niscoa account.

Non-goals for v1

- Consensus. The devnet has one sequencer. A post-quantum BFT design is future work.
- Privacy beyond pseudonymous addresses.
- Protecting assets that still sit on another chain. Those stay exactly as safe as that chain until moved (section 9).

## 2. Suite S1 (suite id `0x01`)

| Role | Primitive | Reference |
|---|---|---|
| Account signature | AND-composite of ML-DSA-87 and Ed25519, RFC 10073 combiner, pre-hash SHA-512 | FIPS 204, RFC 8032, RFC 10073 |
| Session signature | AND-composite of ML-DSA-65 and Ed25519, same combiner | same |
| Recovery signature | SLH-DSA-SHA2-256s, hedged | FIPS 205 |
| Key encapsulation | X-Wing (ML-KEM-768 + X25519) | FIPS 203, draft-connolly-cfrg-xwing-kem |
| Hash | SHA3-256 (commitments, ids, Merkle), SHA-512 (pre-hash, KDF) | FIPS 202, FIPS 180-4 |
| Key derivation | BIP-39 (24 words), HKDF-SHA-512 | RFC 5869 |
| Keystore | Argon2id + XChaCha20-Poly1305 | RFC 9106 |
| Address | bech32m | BIP-350 |

Why these choices

- ML-DSA-87 is NIST category 5 and the only ML-DSA set CNSA 2.0 allows. Currency keys live for decades.
- Ed25519 is the classical half. It guards against a lattice break or an ML-DSA implementation bug while no CRQC exists.
  RFC 10073 registers no ML-DSA-87 + Ed25519 pair, so Niscoa reuses the RFC combiner byte for byte under its own label.
  The implementation must pass the RFC's Ed25519 composite test vectors through the same generic code.
  The registered category-5 alternative, `id-MLDSA87-ECDSA-P384-SHA512`, was not chosen because its signatures are variable length and inherit ECDSA malleability.
- SLH-DSA rests on hash functions only. It is the root of ownership: if lattices fall, the recovery key still controls the account.
  The SHA-2 variant gives hash diversity (ML-DSA and ML-KEM use Keccak) and signs about four times faster than the SHAKE variant.
- X-Wing targets 128-bit security (ML-KEM-768, category 3), one level below the signatures. In v1 the KEM only seals optional memos. Ciphertexts are the harvest-now-decrypt-later surface, so suite id `0x02` is reserved for a category-5 hybrid KEM (ML-KEM-1024 with P-384) and must be in place before the KEM protects anything of long-term value.

Sizes (bytes)

| Object | Public | Secret seed | Signature / ciphertext |
|---|---|---|---|
| Account key (ML-DSA-87 + Ed25519) | 2624 | 64 | 4691 |
| Session key (ML-DSA-65 + Ed25519) | 1984 | 64 | 3373 |
| Recovery key (SLH-DSA-SHA2-256s) | 64 | 96 | 29792 |
| KEM key (X-Wing) | 1216 | 32 | 1120 (shared secret 32) |

## 3. Composite signature

```
M'      = Prefix || Label || len(ctx) || ctx || SHA-512(M)
Prefix  = ASCII "CompositeAlgorithmSignatures2025"      (32 bytes)
Label   = "NISCOA-V1-MLDSA87-Ed25519-SHA512"            (account keys)
        = "NISCOA-V1-MLDSA65-Ed25519-SHA512"            (session keys)
len(ctx)= 1 byte; ctx is 1..=255 bytes and never empty

mldsa_sig = ML-DSA.Sign(sk_mldsa, M', ctx = Label)      hedged: 32 fresh random bytes
ed_sig    = Ed25519.Sign(sk_ed, M')                     pure Ed25519

signature  = mldsa_sig || ed_sig
public key = mldsa_pk  || ed_pk
```

Verification splits at fixed offsets, rejects any other length, recomputes `M'`, and accepts only if both halves verify.
Ed25519 verification is strict (canonical `S`, no small-order points).

Properties and limits

- Unforgeable if either component is unforgeable and SHA-512 is collision resistant.
  Against an adversary with a CRQC the Ed25519 half adds nothing, so the composite is then exactly as strong as ML-DSA-87. Only the recovery key (section 4) covers a lattice break after a CRQC exists.
- Not strongly unforgeable: two valid signatures on one message can be mixed. Signature bytes are never used as an identifier.
- A component key is never used outside its composite.

Context registry

| ctx | Signed by | Message |
|---|---|---|
| `niscoa/tx/v1` | account key | canonical `TxBody` |
| `niscoa/block/v1` | sequencer account key | canonical `BlockHeader` |
| `niscoa/grant/v1` | account key | canonical `SessionGrant` |
| `niscoa/req/v1` | session key | canonical `RequestEnvelope` |
| `niscoa/order/v1` | session key | canonical `OrderIntent` |
| `niscoa/link/v1` | account key | `SHA-512(statement) || scheme_id || legacy_sig` |
| `niscoa/auth/v1` | account key | login challenge |
| `niscoa/recover/v1` | recovery key (SLH-DSA ctx) | canonical `TxBody` |

Every signed message carries the chain id (the genesis block hash), so a signature is bound to one network.

## 4. Recovery key

- SLH-DSA-SHA2-256s, hedged with 32 random bytes, ctx `niscoa/recover/v1`.
- The address commits to the recovery public key. The key is revealed at registration and used only for rotation.
- Rotation rules
  1. A rotation signed by the account key takes effect after a timelock (`rotation_delay_blocks`) and the recovery key can cancel it during the delay.
  2. A rotation signed by the recovery key takes effect immediately.
  3. Only the recovery key can replace the recovery key.
- Reserved for governance, not implemented in v1: a "lattice sunset" height after which composite-only signatures stop being valid and each account must present a recovery-signed rotation to a successor suite.
  This only helps accounts that rotate before an attacker acts.

## 5. Addresses

```
commitment = SHA3-256( "NISCOA-ADDR-V1" || suite_id || account_pk (2624) || recovery_pk (64) )
payload    = 0x01 || commitment                      (33 bytes)
address    = bech32m( hrp, payload )                 hrp = "nis" (reserved for mainnet), "tnis" (devnet and testnets)
```

All fields are fixed length per suite, so the encoding is injective. A 33-byte payload gives a 63-character address with `nis`.
The address stays the account identifier for life; rotation changes the keys stored in the account, not the address.

Security margins for a 256-bit commitment: about 2^128 quantum work for a second preimage (Grover) and about 2^85 queries with matching quantum memory for a collision.
Public keys are revealed at registration. The KEM key is registered by a signed transaction and is not part of the commitment.

## 6. Key derivation and storage

```
seed  = BIP-39 seed of a 24-word mnemonic (64 bytes; optional passphrase)
PRK   = HKDF-Extract(SHA-512, salt = "NISCOA-KDF-V1", ikm = seed)
out   = HKDF-Expand(PRK, info = "niscoa/v1/" || account_index_be32 || "/" || label, L)

label                       L    use
mldsa87/xi                  32   ML-DSA.KeyGen_internal(xi)
ed25519/seed                32   Ed25519 seed
slhdsa-sha2-256s/seed       96   SK.seed || SK.prf || PK.seed
xwing/seed                  32   X-Wing decapsulation key seed
```

- Session keys are random, never derived, and live only as long as their grant.
- FIPS 203/204/205 say key seeds shall come from an approved random bit generator. A deterministic wallet departs from that wording on purpose so one phrase restores every key.
- Only seeds are stored. Expanded keys are rebuilt in memory and zeroized.
- The same mnemonic may also drive a legacy wallet. The HKDF salt and info strings are Niscoa-only, so legacy keys and Niscoa keys cannot be derived from one another.
- Niscoa keys are never derived from a legacy signature. A CRQC could recompute a deterministic legacy signature.

Keystore file (all integers big-endian)

```
"NISCOA-KS" | ver 0x01 | kdf 0x01 (Argon2id v1.3) | m_kib u32 | t u32 | p u32 | salt[16]
| aead 0x01 (XChaCha20-Poly1305) | nonce[24] | ct_len u32 | ciphertext || tag[16]
key = Argon2id(password, salt, m, t, p, 32)      AAD = every header byte before the ciphertext
```

Defaults: native m = 256 MiB, t = 3, p = 1; browser m = 64 MiB, t = 3, p = 1. Readers reject m < 19 MiB or t < 2 (the OWASP minimum). Salt and nonce are fresh on every write.

## 7. Canonical encoding (NCE)

Everything that is signed or hashed uses one hand-written binary encoding. JSON is transport only.

- Unsigned integers: fixed width, big-endian (`u8`, `u16`, `u32`, `u64`, `u128`).
- Fixed-size byte arrays: raw. Variable byte strings and UTF-8 strings: `u32` length then bytes.
- Enums: one `u8` tag, then the variant's fields. Options: `0x00` or `0x01` then the value. Lists: `u32` count then items.
- Decoders reject trailing bytes, unknown tags and over-long lengths.

## 8. Ledger objects

```
TxBody      { version u8 = 1, chain_id [32], account Address, nonce u64, payload }
SignedTx    { body TxBody, auth }           auth = Composite(sig 4691) | Recovery(sig 29792) | Sequencer(sig 4691)
txid        = SHA3-256( "NISCOA-TX-V1" || NCE(body) )         signatures are excluded

BlockHeader { version u8 = 1, chain_id [32], height u64, prev [32], tx_root [32], state_root [32], time_ms u64, sequencer Address }
block hash  = SHA3-256( "NISCOA-BLK-V1" || NCE(header) )
Merkle      leaf = SHA3-256(0x00 || item), node = SHA3-256(0x01 || left || right); an odd node is promoted unchanged
```

Payloads

| Tag | Payload | Signed by | Effect |
|---|---|---|---|
| 1 | `Register { account_pk, recovery_pk }` | account key | Reveals keys; must match the address commitment; nonce 0 |
| 2 | `SetKemKey { kem_pk }` | account key | Publishes the X-Wing key |
| 3 | `Transfer { to, asset, amount u128, memo <= 256 bytes }` | account key | Moves `amount` base units |
| 4 | `LinkCommit { commitment [32] }` | account key | Records `SHA3-256(attestation)` without revealing it |
| 5 | `Link { attestation }` | account key | Records a wallet link (section 9) |
| 6 | `Rotate { new_account_pk }` | account key | Starts a timelocked rotation |
| 7 | `CancelRotation {}` | recovery key | Cancels a pending rotation |
| 8 | `RecoveryRotate { new_account_pk, new_recovery_pk option }` | recovery key | Immediate rotation |
| 32 | `Faucet { to, asset, amount }` | sequencer | Devnet only |
| 33 | `Settle { market, fills[] }` | sequencer | Applies matched trades to balances |

Amounts are integers in base units of 10^-8. Nonces are strictly sequential per account. A transaction with a wrong chain id, nonce, signature or insufficient balance is rejected and changes nothing.

## 9. Porting an existing wallet (NLINK v1)

A link is one human-readable statement signed twice.

```
Niscoa wallet link v1
Legacy account: <CAIP-10 account id>
Niscoa address: tnis1...
Niscoa network: <network name> <chain id hex>
Nonce: <16 random bytes hex>
Issued: <RFC 3339>   Expires: <RFC 3339>
This message links accounts. It does not move funds.
```

1. The legacy wallet signs the statement in its native message format.
   - Ethereum and other EVM chains: EIP-191 `personal_sign`; the address is recovered from the signature; low-s is enforced. One EVM key is one identity across all `eip155` chains.
   - Bitcoin: BIP-322 "simple" for P2WPKH, BIP-137 for P2PKH and for wallets that sign SegWit addresses the legacy way.
   - Solana: Ed25519 over the raw statement bytes, or over the off-chain message envelope (the verifier branches on the envelope version byte and, for version 1, enforces the sorted unique signer list); strict verification.
2. The Niscoa account key signs `SHA-512(statement) || scheme_id || legacy_sig` with ctx `niscoa/link/v1`. This proves control of the destination and stops anyone binding a legacy account to an address they do not hold.
3. The ledger stores the statement, both signatures and the block height. One live link per legacy account. Nonce, expiry, chain id and ctx stop replay.

The second path is "import phrase": the user restores the same BIP-39 phrase and section 6 derives Niscoa keys from it. A CRQC that breaks a legacy key recovers only an elliptic-curve scalar, which sits downstream of HMAC-SHA-512 (BIP-32) or SHA-512 (Ed25519) from the seed, so it does not reveal the seed or the Niscoa keys. The limits: this does not hold for a wallet that used seed bytes directly as a private key, and anyone who learns the phrase by ordinary means controls both the legacy and the Niscoa account.

What a link does and does not do

- Before a CRQC exists, a link proves that whoever controlled the legacy key at a recorded block height also controlled the Niscoa key. It protects nothing on the legacy chain.
- After a CRQC exists, any account whose public key is visible can be forged: every Solana account, every Ethereum account that has sent a transaction, and Bitcoin P2PK, Taproot and reused addresses. New links from such accounts must be refused after a sunset height. Links recorded earlier remain evidence of ownership.
- Signing a link reveals the public key of a hash-shielded account (an unspent Bitcoin P2WPKH address, an Ethereum account that never sent). `LinkCommit` lets the owner record the commitment first and reveal later, or link and move funds together.
- Out of scope in v1: custodial accounts, contract wallets, multisig, and zero-knowledge proofs of seed knowledge.

## 10. Sessions and orders

A session lets a short-lived key trade without exposing the account key to every click.

```
SessionGrant { version u8 = 1, chain_id [32], account Address, session_pk [1984], not_before_ms u64, expires_at_ms u64,
               salt [16], rules[], budgets[] }
Rule         { action Accept|Reject, operation OrderPlace|OrderCancel, criteria[] }
Criterion    = MarketIn(list of market ids) | OrderNotionalMax(u128 quote base units)
Budget       { kind Notional, limit u128 }               counted over the life of the grant
```

- Default deny: an operation with no accepting rule is refused. A matching `Reject` beats any `Accept`.
- Transfers, links, rotations and key changes can never be granted to a session.
- A grant lasts at most 24 hours. The node keeps a revocation list.
- Budgets are reserved when an order is accepted and released when it is cancelled unfilled.

```
OrderIntent     { version u8 = 1, chain_id [32], account Address, grant_id [32], market, side, kind Limit(price)|Market,
                  qty u64, tif Gtc|Ioc|Fok, post_only bool, client_id [16], expires_at_ms u64 }
RequestEnvelope { method, path, body_hash [64] (SHA-512), jti [16], issued_at_ms u64 }
grant_id        = SHA3-256( "NISCOA-GRANT-V1" || NCE(grant) )
```

Prices and quantities are fixed-point integers at 10^-8. The node rejects a repeated `client_id` or `jti`, an expired intent, and any intent outside the grant.

## 11. Threat model summary

| Threat | Defence | Residual risk |
|---|---|---|
| Quantum attack on signatures | ML-DSA-87 in every account signature; SLH-DSA root | Unaudited implementations |
| Lattice break before a CRQC | Ed25519 half keeps composites unforgeable; recovery rotation | Composite-only spends are forgeable once both lattices and discrete log fall |
| Stolen session key | Scope, budget, expiry, revocation | Losses up to the budget |
| Stolen device | Argon2id keystore, phrase never leaves the device | Weak passphrase |
| Malicious or compromised node | Node holds no secrets; every state change is signed | Single sequencer can censor or reorder on devnet |
| Replay | Chain id, nonce, `jti`, `client_id`, expiry, ctx | None known |
| Harvest now, forge later | No long-lived classical-only signature authorises anything | Legacy chains remain exposed until funds move |

Implementation notes that reviewers will check

- ML-DSA and SLH-DSA signing must use the randomized entry points.
- The RustCrypto `ml-dsa`, `ml-kem`, `slh-dsa` and `x-wing` crates have not been independently audited. They sit behind traits and are differentially tested against a second implementation.
- Secret material in the browser lives in WebAssembly memory. The phrase is shown once, never logged, never sent.
