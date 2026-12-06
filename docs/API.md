# Niscoa API v1 (devnet)

Status: wire contract for the first devnet. Nothing here has been independently audited.

This document defines the JSON that crosses three boundaries:

1. the REST interface of `niscoa-node` (section 3);
2. the WebSocket of `niscoa-node` (section 4);
3. the JavaScript interface of the `niscoa-wasm` package and the message protocol of the wallet worker (section 5).

How it relates to the other documents

- `docs/PROTOCOL.md` is authoritative for cryptography and for every signed or hashed byte. This file gives the JSON form of the objects defined there. It never adds, removes or reorders their fields.
- `docs/ARCHITECTURE.md` is authoritative for crate interfaces and for behaviour. This file is authoritative for JSON: every route, every frame, every error type and every TypeScript type.
- "PROTOCOL 10.6" means section 10.6 of `docs/PROTOCOL.md`. "ARCHITECTURE 3.9" means section 3.9 of `docs/ARCHITECTURE.md`.
- MUST, MUST NOT and MAY are normative. Tables and numbered rules are normative as written.

TypeScript in this file

- Every `type` and `interface` declaration in this file is copied without change into `web/src/lib/api/types.ts`. The four worker protocol types of section 5.4 are the exception: they are copied into `web/src/lib/wallet/protocol.ts`, which imports the others. All declarations together compile as one file.
- The `declare class` and `declare function` blocks in section 5 describe the generated wasm package. They are not copied.
- A Rust type that has a row in section 6 MUST serialize to exactly the JSON of its TypeScript declaration here.

## 1. Conventions

### 1.1 Transport

| Item | Rule |
|---|---|
| Base URL | The origin of a node. The default node listens on `http://127.0.0.1:8787`. The development web server at `http://localhost:5173` forwards `/v1` to it. |
| Version | Every route starts with `/v1`. It is the only version. |
| Methods | `GET` reads. `POST` changes state. No other method is used. |
| Request body | One JSON value, UTF-8, with `Content-Type: application/json`. At most 262 144 bytes. A `GET` request has no body. |
| Response body | One JSON value, UTF-8, with `Content-Type: application/json` and `Cache-Control: no-store`. |
| Success | HTTP 200 and the type the route documents. |
| Failure | Any other status and an `ErrorBody` (section 1.8). |
| Query parameters | Names are camelCase. An unknown parameter is ignored. A parameter that does not parse is refused with `malformed`. |
| Path parameters | Percent-decoded, then parsed as their type. Text that does not parse is refused with `malformed`. |
| State | The node keeps no cookie and no login. Every request stands alone. |

A path that is not a route, or a method that a route does not have, gives `not_found`.

### 1.2 JSON rules

Every Rust type serializes by these rules. `niscoa_types` follows them. For a plain `u64` field of another crate, `niscoa_types::wire` provides `u64_text` for the decimal strings of digits below and `u64_number` for the JSON numbers below.

| Rust | JSON |
|---|---|
| struct field `issued_at_ms` | key `issuedAtMs`: the Rust field name in camelCase, with no other renaming |
| enum without fields | lower-case text; several words are joined in snake_case: `"buy"`, `"gtc"`, `"1h"`, `"bip322_simple"` |
| enum with fields | object with a key `type` that names the variant in snake_case; the fields of the variant sit beside it |
| `OrderKind` | the one exception: `{"limit":"<price>"}` or `"market"` |
| `Price`, `Qty`, `Amount`, `Notional`, and the raw fields `price_tick`, `qty_step`, `min_qty` | decimal string in whole units (below) |
| `OrderId`, trade ids, sequence numbers | decimal string of digits (below) |
| times, durations, heights, nonces, generations, versions, counts | JSON number (below) |
| hashes, ids, keys, signatures, salts, 16-byte nonces, `legacy_sig`, read tokens | lower-case hex string |
| `Address` | the bech32m text of PROTOCOL 5: 64 characters, hrp `tnis`, lower case |
| `LegacyId` | the normalised text of PROTOCOL 9.2 |
| `Option<T>` without a value | `null` |
| list | JSON array, in the order the type states |

Key names

- Keys are case-sensitive. A reader MUST NOT accept `issued_at_ms` for `issuedAtMs`.
- A reader MUST ignore a key it does not know.
- A writer MUST write every key of a type, with `null` for an absent optional value. A reader MUST also accept an optional key that is missing and read it as `null`.

Decimal strings in whole units

- The value is an integer count of 10^-8 units, written as a decimal number of whole units. Raw value 10 000 is `"0.0001"`. Raw value 100 000 000 000 is `"1000"`.
- Canonical form: an optional `-`, one or more digits, then optionally `.` and one to eight digits. There is no exponent, no `+`, no leading zero except a single `0` before the point, and no trailing zero after the point. Zero is `"0"`.
- A writer MUST write the canonical form.
- A reader MUST accept the canonical form. It MUST reject a JSON number, a value with more than eight decimal places, and a value outside the range of the type. It MAY accept other spellings of the same value: the reader in `niscoa-types` also accepts a leading `+`, trailing zeros, a missing digit on one side of the point, and an exponent such as `"7e-8"`.
- `Price` is signed in `niscoa-types`. A negative value appears in one place only, `Ticker.change24h`. `Notional` is signed. `Qty` and `Amount` are never negative.

| Type | Raw integer | Largest value |
|---|---|---|
| `Price` | `i64` | `"92233720368.54775807"` |
| `Qty` | `u64` | `"184467440737.09551615"` |
| `Amount` | `u128` | `"3402823669209384634633746074317.68211455"` |
| `Notional` | `i128` | `"1701411834604692317316873037158.84105727"`; the smallest is `"-1701411834604692317316873037158.84105728"` |

Decimal strings of digits

- These carry 64-bit integers that can exceed 2^53. The form is digits only, without sign and without leading zeros: `"0"`, `"42"`, `"18446744073709551615"`. A reader MUST reject any other spelling and MUST reject a JSON number.
- The fields are: every `OrderId` (`orderId`, `makerOrder`, `takerOrder`, `nextOrderId`, and `id` in `L3Order`, `L3Delta` and `PaperOrder`), `Trade.id`, `BookMeta.seq`, `JournalEntry.seq`, and `seq` of every WebSocket server frame.

JSON numbers

- A field written as a JSON number holds an integer from 0 to 2^53 - 1 (9 007 199 254 740 991). A writer MUST refuse to write a larger value. A reader MUST reject a fraction, a negative value and a larger value.
- `Ticker.change24hBps` is the one signed number: an integer from -2 147 483 648 to 2 147 483 647.
- Every time is Unix time in milliseconds, UTC. A key that holds a time or a duration ends in `Ms`.

Hex strings

- Two lower-case hex digits per byte, no prefix, no separator. A reader MUST reject upper-case digits, a `0x` prefix and a length other than the one the field states.

### 1.3 Signed objects

A signed object travels as its JSON form, with its signature in a hex field beside it. The receiver decodes the JSON, encodes the object in NCE (PROTOCOL 7) and verifies the signature over those bytes. This is the only form. No route takes NCE bytes or a signature header.

- The JSON form has exactly the fields of the PROTOCOL object, in any key order, under the rules of section 1.2.
- A value that NCE cannot encode is refused with `malformed`: a list that PROTOCOL says is sorted and is not strictly ascending, a string or list above its maximum length, a price that is not positive, a quantity of zero, `"fok"` as a time in force. The receiver does not sort or repair anything.
- A `version` that is not 1 is refused with `unsupported_version`.
- A JSON number in a signed object is a `u64` or `u32` in NCE. A value above 2^53 - 1 cannot be sent.

### 1.4 Authorisation

| Kind | How | Routes |
|---|---|---|
| none | nothing | every public read |
| signature inside | the body is a signed object of PROTOCOL sections 8 or 10 | every `POST` except the faucet |
| read token | header `Authorization: Bearer <token>`; the token is 64 hex digits | the routes marked "read token" in section 3 and the private WebSocket topics |

- The read token is returned when a session is opened (section 3.5). It is bound to one grant. It lets its holder read the orders and fills of the grant's account. It stops working when the grant expires or is revoked (PROTOCOL 10.3).
- The read token is read-only. A `POST` request that carries an `Authorization` header is refused with `unauthorized` before its body is read.
- A private read without a token, or with a token that is unknown, expired or revoked, is refused with `unauthorized`. A token is expired from the moment its grant's `expiresAtMs` is at most the node's clock, whether or not the node has processed that expiry yet (PROTOCOL 10.3). The same check applies to an `auth` frame and to every `subscribe` to `orders` or `fills` (section 4.2).
- The node MUST NOT log a read token and MUST NOT return one from any route other than `POST /v1/sessions`.

### 1.5 Pagination

Lists that can grow are paged with a cursor.

| Parameter | Type | Rule |
|---|---|---|
| `pageSize` | integer | 1 to 200; default 50 |
| `pageToken` | string | the `nextPageToken` of the previous page; omit it for the first page |

- The response is an object with the items under a key named after the resource, and `nextPageToken`. `nextPageToken` is `null` on the last page.
- Lists are newest first unless a route says otherwise.
- A token is opaque. It is 1 to 128 characters from `A` to `Z`, `a` to `z`, `0` to `9`, `-` and `_`. It marks a position in the list, so items that arrive later do not shift the next page.
- A token is valid for the same route with the same filters until the node restarts. Any other token is refused with `malformed`.

Candles are the exception: they are paged by time (section 3.7).

### 1.6 Rate limits

| Limit | Value | Error |
|---|---|---|
| every `POST` route, per client IP address | 20 requests per second, burst of 40 | `rate_limited` |
| faucet, per address | one request per `--faucet-cooldown-ms`; default 60 000 ms | `faucet_limited` |
| faucet, per client IP address | 20 requests per hour | `faucet_limited` |
| WebSocket | section 4.7 | `rate_limited` |

- The client IP address is the peer address of the connection. The node does not read forwarding headers.
- Both errors are HTTP 429. The response carries the header `Retry-After` with a whole number of seconds, rounded up, after which the request can succeed.
- `GET` routes are not rate-limited in v1.
- The counters are in memory and start again when the node restarts.

### 1.7 CORS

- By default the node sends no CORS header. A page can call the node only from the node's own origin, or through a same-origin proxy.
- Each `--cors-origin <origin>` flag allows one more origin. For a request whose `Origin` header equals an allowed origin, the node answers with `Access-Control-Allow-Origin: <that origin>` and `Vary: Origin`.
- A preflight `OPTIONS` request from an allowed origin is answered with HTTP 200 or 204 and the headers `Access-Control-Allow-Methods: GET, POST`, `Access-Control-Allow-Headers: authorization, content-type` and `Access-Control-Max-Age: 600`.
- The node never sends `Access-Control-Allow-Credentials`.
- The WebSocket upgrade is not subject to CORS. The node does not check its `Origin` header, because no cookie or other ambient credential exists.

### 1.8 Errors

Every failure, on every boundary, has the same two fields.

```ts
interface ErrorBody {
  errorType: ErrorType;
  errorMessage: string;
}
```

Example `ErrorBody`:
```json
{ "errorType": "bad_nonce", "errorMessage": "expected nonce 2, got 1" }
```

- `errorType` is stable. Programs act on it.
- `errorMessage` is English text for a person. Its wording is not stable. It never contains a secret.
- A REST failure is an HTTP status from the table below with an `ErrorBody` as the response body.
- A WebSocket failure is an `error` frame (section 4.4).
- A wasm export that fails throws an `ErrorBody` object. The wallet worker returns it in its reply (section 5.4).
- A protocol refusal uses the reason of PROTOCOL.md as `errorType`, unchanged. When several checks fail, the reason is that of the first failing check in the order PROTOCOL gives.

HTTP status by error type

| HTTP | Error types |
|---|---|
| 400 | `malformed`, `unsupported_version` |
| 401 | `unauthorized` |
| 404 | `not_found` |
| 422 | every other protocol reason |
| 429 | `rate_limited`, `faucet_limited` |
| 500 | `internal` |
| 503 | `unavailable` |

After HTTP 500 or 503, or when no response arrives, the outcome of a `POST` is unknown. Section 3 says for each `POST` route how a client finds out.

```ts
type Reason =
  | "malformed" | "unsupported_version"
  | "wrong_chain" | "expired" | "auth_not_allowed" | "sender_not_allowed" | "already_registered" | "not_registered"
  | "bad_nonce" | "recovery_key_mismatch" | "invalid_signature" | "overflow" | "invalid_key" | "address_mismatch"
  | "unknown_asset" | "zero_amount" | "invalid_recipient" | "insufficient_balance" | "key_unchanged" | "wrong_faucet_amount"
  | "unknown_market" | "empty_settle" | "invalid_fill"
  | "link_scheme_mismatch" | "link_origin_not_allowed" | "link_time_invalid" | "link_not_yet_valid" | "link_expired"
  | "link_nonce_used" | "link_exists" | "link_limit" | "invalid_legacy_signature" | "link_not_found" | "not_link_owner"
  | "grant_mismatch" | "stale_request" | "grant_not_yet_valid" | "grant_expired" | "grant_revoked" | "session_key_reused"
  | "unknown_grant"
  | "account_mismatch" | "intent_expired" | "expiry_beyond_grant" | "duplicate_client_id" | "market_not_allowed"
  | "invalid_price" | "invalid_qty" | "invalid_order" | "no_budget" | "per_order_limit" | "budget_exhausted"
  | "post_only_would_cross" | "reserved_by_orders" | "order_not_found" | "order_not_open";

type NodeErrorType = "not_found" | "unauthorized" | "rate_limited" | "faucet_limited" | "unavailable" | "internal";

type WalletErrorType =
  | "wrong_password" | "invalid_phrase" | "invalid_keystore" | "out_of_memory" | "key_mismatch" | "unknown_session"
  | "invalid_request" | "entropy_failed";

type PaperRefusal =
  | "unknown_market" | "quote_not_supported" | "unsupported_tif" | "post_only_needs_gtc" | "post_only_would_cross"
  | "below_min_qty" | "invalid_price" | "insufficient_cash" | "insufficient_position" | "market_not_live"
  | "unknown_order" | "order_not_open" | "subscription_limit";

type ErrorType = Reason | NodeErrorType | WalletErrorType | PaperRefusal;
```

This is the complete list. No boundary uses another error type.

Protocol reasons (`Reason`). The last column names the routes that can answer with the reason: `txs` is `POST /v1/txs`, `faucet` is `POST /v1/faucet`, `open` is `POST /v1/sessions`, `revoke` is `POST /v1/sessions/revoke`, `order` is `POST /v1/orders`, `cancel` is `POST /v1/orders/cancel`. "all" means every route and every WebSocket client frame.

| `errorType` | HTTP | Meaning | PROTOCOL | Routes |
|---|---|---|---|---|
| `malformed` | 400 | The request cannot be decoded: the body is not JSON of the documented type, a value breaks its grammar, range or length, a sorted list is not sorted, a path or query parameter does not parse, or the body is too large. | 7.4 | all |
| `unsupported_version` | 400 | A `version` field is not 1. | 7.4 | `txs`, `open`, `revoke`, `order`, `cancel` |
| `wrong_chain` | 422 | `chainId` is not the id of this chain. | 8.5, 10 | `txs`, `open`, `revoke`, `order`, `cancel` |
| `expired` | 422 | `validUntilMs` is not 0 and has passed. | 8.5, 8.9 | `txs` |
| `auth_not_allowed` | 422 | The payload and the auth kind are not a pair of PROTOCOL 8.4. | 8.5 | `txs` |
| `sender_not_allowed` | 422 | A client submitted a `faucet` or `settle` payload, or the sender is the sequencer account. | 8.5, 8.9 | `txs` |
| `already_registered` | 422 | `register` from an account that is registered. | 8.5 | `txs` |
| `not_registered` | 422 | The account has to `register` first. | 8.5, 10.2, 10.4 | `txs`, `open`, `revoke` |
| `bad_nonce` | 422 | `nonce` is not the pending nonce of the account, or of its recovery sequence. | 8.5, 8.9 | `txs` |
| `recovery_key_mismatch` | 422 | `auth.recoveryPk` does not match the account's recovery commitment. | 8.5 | `txs` |
| `invalid_signature` | 422 | A signature does not verify under the key in force. | 8.5, 10 | `txs`, `open`, `revoke`, `order`, `cancel` |
| `overflow` | 422 | A balance, nonce or generation would leave the range of its type. | 8.5 | `txs`, `faucet` |
| `invalid_key` | 422 | A public key is not well-formed (PROTOCOL 3.4). | 8.5, 10.2 | `txs`, `open` |
| `address_mismatch` | 422 | `register`: the address is not the one computed from the keys. | 8.5 | `txs` |
| `unknown_asset` | 422 | The asset is not in `ChainParams.assets`. | 8.5, 10.2 | `txs`, `open` |
| `zero_amount` | 422 | `amount` is 0. | 8.5 | `txs` |
| `invalid_recipient` | 422 | `to` is the sender or the sequencer. | 8.5 | `txs`, `faucet` |
| `insufficient_balance` | 422 | The balance that the action spends is too low. For an order: the trading balance minus the reservation. | 8.5, 10.6 | `txs`, `order` |
| `key_unchanged` | 422 | `recovery_rotate` installs a key or commitment that is already in force. | 8.5 | `txs` |
| `wrong_faucet_amount` | 422 | A `faucet` amount is not the asset's faucet amount. Block validation only. | 8.5 | none |
| `unknown_market` | 422 | The market is not in `ChainParams.markets`. | 8.5, 10.2 | `open` |
| `empty_settle` | 422 | A `settle` has no fills. Block validation only. | 8.5 | none |
| `invalid_fill` | 422 | A fill breaks the rules of the market. Block validation only. | 8.5 | none |
| `link_scheme_mismatch` | 422 | The scheme, the kind of legacy identity and the signature length do not belong together. | 9.5 | `txs` |
| `link_origin_not_allowed` | 422 | `origin` is not in `ChainParams.linkOrigins`. | 9.5 | `txs` |
| `link_time_invalid` | 422 | The times of the link are not whole seconds, are out of range, are not in order, or span more than 24 hours. | 9.5 | `txs` |
| `link_not_yet_valid` | 422 | `issuedAtMs` is too far ahead of the block time. | 9.5 | `txs` |
| `link_expired` | 422 | `expiresAtMs` has passed. | 9.5 | `txs` |
| `link_nonce_used` | 422 | The link nonce was used before. | 9.5 | `txs` |
| `link_exists` | 422 | The legacy identity already has a live link. | 9.5 | `txs` |
| `link_limit` | 422 | The account already holds 16 live links. | 9.5 | `txs` |
| `invalid_legacy_signature` | 422 | The legacy signature is not accepted for the rendered statement. | 9.4, 9.5 | `txs` |
| `link_not_found` | 422 | `unlink`: the legacy identity has no live link. | 9.5 | `txs` |
| `not_link_owner` | 422 | `unlink`: the link belongs to another account. | 9.5 | `txs` |
| `grant_mismatch` | 422 | `open.grantId` is not the id of the grant. | 10.2 | `open` |
| `stale_request` | 422 | `issuedAtMs` is more than 60 000 ms from the node's clock. | 10.2, 10.4, 10.9 | `open`, `revoke`, `cancel` |
| `grant_not_yet_valid` | 422 | `notBeforeMs` is too far ahead of the node's clock. | 10.2 | `open` |
| `grant_expired` | 422 | The grant has reached `expiresAtMs`. | 10.2, 10.6, 10.9 | `open`, `order`, `cancel` |
| `grant_revoked` | 422 | The grant was revoked, or lies at or below the account's revocation floor. | 10.2, 10.6, 10.9 | `open`, `order`, `cancel` |
| `session_key_reused` | 422 | The session key is bound to another grant. | 10.2 | `open` |
| `unknown_grant` | 422 | The grant was never opened on this node, or belongs to another account. | 10.4, 10.6, 10.9 | `revoke`, `order`, `cancel` |
| `account_mismatch` | 422 | `intent.account` is not the grant's account. | 10.6 | `order` |
| `intent_expired` | 422 | The order intent has reached `expiresAtMs`. | 10.6 | `order` |
| `expiry_beyond_grant` | 422 | The order would outlive its grant. | 10.6 | `order` |
| `duplicate_client_id` | 422 | `clientId` was seen before under this grant. | 10.6 | `order` |
| `market_not_allowed` | 422 | The market is not in the grant. | 10.6 | `order` |
| `invalid_price` | 422 | The price is not a multiple of `priceTick`. | 10.6 | `order` |
| `invalid_qty` | 422 | The quantity is not a multiple of `qtyStep`, or is below `minQty`. | 10.6 | `order` |
| `invalid_order` | 422 | `postOnly` with a time in force other than `gtc`. | 10.6 | `order` |
| `no_budget` | 422 | The grant has no budget for the asset the order spends. | 10.6 | `order` |
| `per_order_limit` | 422 | The order spends more than `perOrderMax`. | 10.6 | `order` |
| `budget_exhausted` | 422 | The order would take the budget above `limit`. | 10.6 | `order` |
| `post_only_would_cross` | 422 | A post-only order would match at once. | 10.6 | `order` |
| `reserved_by_orders` | 422 | A `trading_withdraw` would leave less than the open orders reserve. | 10.8 | `txs` |
| `order_not_found` | 422 | No order with this id belongs to the grant's account. | 10.9 | `cancel` |
| `order_not_open` | 422 | The order is already filled or cancelled. | 10.9 | `cancel` |

Node error types (`NodeErrorType`)

| `errorType` | HTTP | Meaning |
|---|---|---|
| `not_found` | 404 | The path is not a route, or it names something that does not exist: a block height above the head, a transaction id the node does not know, a market that is not a devnet market, a legacy identity without a live link, an order that does not belong to the account of the token. |
| `unauthorized` | 401 | A private read or private topic without a valid read token; a read token used for another grant's state; a `POST` request with an `Authorization` header. |
| `rate_limited` | 429 | A rate limit of section 1.6 or 4.7. |
| `faucet_limited` | 429 | A faucet limit of section 1.6. |
| `unavailable` | 503 | The node cannot take the request now: it is stopping, or its sequencer does not answer. The request can be sent again. |
| `internal` | 500 | A fault in the software. |

Error types of the wasm package (`WalletErrorType`, `PaperRefusal`): section 5.7.

### 1.9 Examples

- Values in examples are made up. They show shapes, not vectors. No example is a test vector.
- A string of the form `"<5248 hex>"` stands for that many lower-case hex digits that are not written out. `"<opaque>"` stands for a page token. `"<statement>"` stands for a rendered link statement (PROTOCOL 9.3).
- The chain id in examples is 64 zero digits, as in PROTOCOL 9.3.
- Example addresses are the encodings of suite id `0x01` followed by 32 equal bytes. No key corresponds to them.

| Role in examples | Address | Commitment bytes |
|---|---|---|
| the user | `tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha` | `00` |
| another user | `tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459` | `11` |
| the sequencer | `tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj` | `22` |
| the bot's maker account | `tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2` | `33` |
| the bot's taker account | `tnis1q9zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygcjrgs8` | `44` |

## 2. Shared types

Each type has its declaration, one line of meaning and one example. Section 6 names the Rust type behind each.

### 2.1 Scalars

```ts
type Price = string;
type Qty = string;
type Amount = string;
type Notional = string;
type OrderId = string;
type U64 = string;
type Hex = string;
type Hash32 = string;
type Address = string;
type AssetId = string;
type MarketId = string;
type LegacyId = string;
```

| Type | Meaning | Form (section 1.2) | Example |
|---|---|---|---|
| `Price` | Quote units per base unit. | decimal string in whole units | `"1.0002"` |
| `Qty` | Quantity of the base asset. | decimal string in whole units | `"25"` |
| `Amount` | A ledger balance, a budget, a fee or a volume. | decimal string in whole units | `"10000"` |
| `Notional` | Price times quantity in quote units. Signed. | decimal string in whole units | `"-12.5"` |
| `OrderId` | An order id. On the devnet it is unique within the chain. On the paper venue it is the venue's id in a book and the account's own counter for paper orders. | decimal string of digits | `"42"` |
| `U64` | Another 64-bit counter: a trade id or a sequence number. | decimal string of digits | `"7"` |
| `Hex` | Bytes. | hex string | `"000102030405060708090a0b0c0d0e0f"` |
| `Hash32` | 32 bytes: a chain id, transaction id, block hash, grant id, Merkle root or commitment. | 64 hex digits | `"0000000000000000000000000000000000000000000000000000000000000000"` |
| `Address` | A Niscoa address (PROTOCOL 5). | 64 characters, hrp `tnis`, lower case | `"tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha"` |
| `AssetId` | An asset. | 1 to 16 characters of `A` to `Z` and `0` to `9` | `"NIS"` |
| `MarketId` | A market, `BASE-QUOTE`, of two different assets. | 3 to 33 characters | `"NIS-USD"` |
| `LegacyId` | A legacy account in the normalised text of PROTOCOL 9.2. | `eip155:0x` and 40 lower-case hex digits; `bip122:` and a lower-case bech32 P2WPKH address; `solana:` and a base58 public key | `"eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"` |

A `LegacyId` inside a JSON body MUST be the normalised text exactly. Any other spelling is refused with `malformed`.

Lengths of `Hex` values

| Value | Bytes | Hex digits |
|---|---|---|
| account public key | 2624 | 5248 |
| account signature | 4691 | 9382 |
| session public key | 1984 | 3968 |
| session signature | 3373 | 6746 |
| recovery public key | 64 | 128 |
| recovery signature | 29792 | 59584 |
| hash, id, commitment, read token | 32 | 64 |
| salt, link nonce, client id | 16 | 32 |
| legacy signature, scheme `eip191` | 65 | 130 |
| legacy signature, scheme `bip322_simple` | 45 to 108 | 90 to 216 |
| legacy signature, scheme `solana_raw` | 64 | 128 |
| keystore file | 121 | 242 |

### 2.2 Enums

```ts
type Side = "buy" | "sell";
type Tif = "gtc" | "ioc" | "fok";
type OrderKind = { limit: Price } | "market";
type Timeframe = "1m" | "5m" | "15m" | "30m" | "1h" | "4h" | "1d" | "1w";
type FeedState = "connecting" | "subscribing" | "live" | "resyncing" | "stale" | "closed";
type NetworkKind = "testnet";
type LegacyScheme = "eip191" | "bip322_simple" | "solana_raw";
type Liquidity = "maker" | "taker";
type OrderStatus = "open" | "filled" | "cancelled";
type CancelReason = "requested" | "ioc_remainder" | "self_trade" | "order_expired" | "grant_expired" | "grant_revoked";
```

| Type | Meaning | Example |
|---|---|---|
| `Side` | `"buy"` buys the base asset, `"sell"` sells it. In Rust the variants are `Bid` and `Ask`. | `"buy"` |
| `Tif` | Time in force. `"gtc"` rests the remainder. `"ioc"` cancels the remainder. `"fok"` exists in the type and is refused everywhere in v1: a signed object cannot carry it (`malformed`) and the paper venue answers `unsupported_tif`. | `"gtc"` |
| `OrderKind` | How a paper order is priced: a limit price, or the market. Devnet orders have no kind; every devnet order is a limit order. | `{ "limit": "43782.5" }` |
| `Timeframe` | Length of a candle. | `"1h"` |
| `FeedState` | How far the data of one market can be trusted (section 2.3). | `"live"` |
| `NetworkKind` | Kind of network. v1 has one value. NCE tag 1 is reserved for a main network and does not decode (PROTOCOL 7.3), so it has no JSON value. | `"testnet"` |
| `LegacyScheme` | How a legacy wallet signed a link statement (PROTOCOL 9.4). | `"eip191"` |
| `Liquidity` | Whether a fill added liquidity (the resting order) or took it (the incoming order). | `"taker"` |
| `OrderStatus` | State of a devnet or paper order. `"cancelled"` covers every end with an unfilled remainder. | `"open"` |
| `CancelReason` | Why a devnet order was cancelled (PROTOCOL 10.8 and 10.10). A grant that ends through a key rotation gives `"grant_revoked"`. | `"ioc_remainder"` |

### 2.3 Market data

These are the types of `niscoa_types::md`. `niscoa-feed` builds them from Bitfinex frames in the browser. `niscoa-node` builds them for devnet markets. The terminal engine reads both.

```ts
interface L3Order {
  id: OrderId;
  side: Side;
  price: Price;
  qty: Qty;
}

type L3Delta =
  | { type: "set"; id: OrderId; side: Side; price: Price; qty: Qty }
  | { type: "remove"; id: OrderId; side: Side };

interface BookMeta {
  seq: U64 | null;
  venueTimeMs: number | null;
  recvTimeMs: number | null;
  verified: boolean | null;
}

interface Trade {
  id: U64;
  timeMs: number;
  price: Price;
  qty: Qty;
  takerSide: Side;
}

interface Ticker {
  bid: Price | null;
  ask: Price | null;
  last: Price | null;
  volume24h: Amount;
  high24h: Price | null;
  low24h: Price | null;
  change24h: Price | null;
  change24hBps: number | null;
}

interface Candle {
  openTimeMs: number;
  timeframe: Timeframe;
  open: Price;
  high: Price;
  low: Price;
  close: Price;
  volume: Amount;
}
```

`L3Order`: one resting order of an order-by-order book.

Example `L3Order`:
```json
{ "id": "41", "side": "sell", "price": "1.0002", "qty": "10" }
```

`L3Delta`: one change to a book. `set` adds the order when the book does not hold the id and changes it otherwise; a change can move the order to another price. `remove` says the order left the book; the cause is not known.

Example `L3Delta`:
```json
{ "type": "set", "id": "42", "side": "buy", "price": "1.0002", "qty": "15" }
```

Example `L3Delta`:
```json
{ "type": "remove", "id": "41", "side": "sell" }
```

`BookMeta`: what the source says about one snapshot or batch.

| Field | Bitfinex (paper venue) | Devnet |
|---|---|---|
| `seq` | the venue's sequence number of the message; one counter runs over all channels of a connection, so one market sees gaps | the number of `book_batch` events the node has produced for the market since it started; a snapshot carries the number of the last batch it includes, `"0"` when there is none |
| `venueTimeMs` | the venue's timestamp of the frame; `null` when the frame has none or its timestamp is above 2^53 - 1 | the node's clock when the event was built |
| `recvTimeMs` | the browser's clock when the frame was read | `null` |
| `verified` | `true` after a checksum matched since the last snapshot, `false` before | `null` |

Example `BookMeta`:
```json
{ "seq": "1", "venueTimeMs": 1796472001000, "recvTimeMs": null, "verified": null }
```

`Trade`: one executed trade. `id` is unique within one market and is the key for merging a trade snapshot into a tape. On the devnet a trade is one fill, `id` counts the fills settled on the chain from 1, and `timeMs` is the `timeMs` of the block that carries its `settle` transaction. `takerSide` `"buy"` means the taker bought.

Example `Trade`:
```json
{ "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" }
```

`Ticker`: the headline numbers of a market. Only `volume24h` is always present. Every other field is `null` when the market has nothing to report for it. A producer MUST NOT fill a gap with zero.

| The market | `last` | `high24h`, `low24h` | `volume24h` | `change24h`, `change24hBps` |
|---|---|---|---|---|
| has never traded | `null` | `null` | `"0"` | `null` |
| first traded less than 24 hours ago | set | set | above zero | `null` |
| last traded more than 24 hours ago | set | `null` | `"0"` | `"0"` and `0` |
| traded both before and within the last 24 hours | set | set | above zero | set |

- `change24h` is `last` minus the reference price. The reference price is the price of the most recent trade that is at least 24 hours old. `change24hBps` is that change in hundredths of a percent of the reference price, rounded to a whole number: `-782` is a fall of 7.82%. It is `null` whenever `change24h` is `null`, and when the reference price is zero.
- The node follows this table. The feed passes on the figures of the Bitfinex ticker as they are.

Example `Ticker`:
```json
{
  "bid": "0.9998",
  "ask": "1.0002",
  "last": "1.0002",
  "volume24h": "120.5",
  "high24h": "1.003",
  "low24h": "0.99",
  "change24h": null,
  "change24hBps": null
}
```

`Candle`: open, high, low, close and volume of one interval. `openTimeMs` and `timeframe` identify a candle within a market. `openTimeMs` is a multiple of the timeframe's length. No candle exists for an interval without a trade.

Example `Candle`:
```json
{
  "openTimeMs": 1796472060000,
  "timeframe": "1m",
  "open": "1.0002",
  "high": "1.0002",
  "low": "1.0002",
  "close": "1.0002",
  "volume": "10"
}
```

`MarketEvent`: one message of the market-data stream of one market.

```ts
interface BookSnapshotEvent {
  type: "book_snapshot";
  market: MarketId;
  meta: BookMeta;
  depth: number | null;
  orders: L3Order[];
}

interface BookBatchEvent {
  type: "book_batch";
  market: MarketId;
  meta: BookMeta;
  deltas: L3Delta[];
}

interface TradeEvent {
  type: "trade";
  market: MarketId;
  trade: Trade;
}

interface TradeSnapshotEvent {
  type: "trade_snapshot";
  market: MarketId;
  trades: Trade[];
}

interface TickerEvent {
  type: "ticker";
  market: MarketId;
  ticker: Ticker;
}

interface CandleEvent {
  type: "candle";
  market: MarketId;
  candle: Candle;
}

interface CandleSnapshotEvent {
  type: "candle_snapshot";
  market: MarketId;
  timeframe: Timeframe;
  candles: Candle[];
}

interface StatusEvent {
  type: "status";
  market: MarketId;
  state: FeedState;
  reason: string | null;
}

type MarketEvent =
  | BookSnapshotEvent
  | BookBatchEvent
  | TradeEvent
  | TradeSnapshotEvent
  | TickerEvent
  | CandleEvent
  | CandleSnapshotEvent
  | StatusEvent;
```

| Variant | Meaning |
|---|---|
| `book_snapshot` | The whole book as the source shows it. It replaces the book the consumer held. `depth` is the largest number of orders per side when the source publishes only a window of the best orders, otherwise `null`. Orders of one side and price are listed in queue order, earliest first. |
| `book_batch` | Changes that belong together, in the order to apply them. A consumer applies all of them before it reads the book. |
| `trade` | A new print. A producer sends each trade as this event at most once and never sends one it already delivered in a `trade_snapshot`. |
| `trade_snapshot` | Trades that had already happened when the trade stream started or restarted, oldest first. History only: a consumer merges it into its tape by `Trade.id`, or replaces the tape with it, and MUST NOT fill an order or advance a queue because of it. |
| `ticker` | The current `Ticker`. It replaces the previous one as a whole. |
| `candle` | One candle changed or opened. It replaces the candle with the same `timeframe` and `openTimeMs`, or is new. |
| `candle_snapshot` | Candle history of one timeframe, oldest first. It replaces what the consumer held for that market and timeframe. |
| `status` | The `FeedState` of the market changed. `reason` is text for a person; programs act on `state`. ARCHITECTURE 3.6 lists the codes the Bitfinex feed uses. |

`FeedState` values

| State | Meaning |
|---|---|
| `connecting` | No connection to the source: one is being opened, or a retry is pending. |
| `subscribing` | Connected and requested, but the data that makes the market usable has not arrived. |
| `live` | The data is current. With a book stream: the book has had its snapshot and every change since. |
| `resyncing` | The book was thrown away and a new one was requested over the same connection. |
| `stale` | Connected, but the data may be out of date. A book is kept. |
| `closed` | The streams have ended and will not resume by themselves. |

Order of events. Every producer MUST keep these rules.

1. A book stream starts with `book_snapshot`, followed by `status` with state `live`.
2. `live` comes after the data that justifies it. Every other state comes before the events it describes. From a `status` with `connecting`, `subscribing` or `resyncing` on, the book the consumer holds is void until the next `book_snapshot`.
3. `live` after `stale` with no `book_snapshot` between them means that nothing was missed.
4. A trade stream starts with `trade_snapshot` and sends one again after every reconnection.
5. A candle stream starts with `candle_snapshot`.
6. A market has one state. With a book stream it is the state of the book stream. Without one it is `subscribing` until the first data event and `live` after it, and it is never `resyncing`.
7. Until the first `status` arrives a market is not `live`.
8. No order is promised between a `status` and the events of the trade, ticker and candle streams.

Example `MarketEvent`:
```json
{
  "type": "book_snapshot",
  "market": "NIS-USD",
  "meta": { "seq": "0", "venueTimeMs": 1796472001000, "recvTimeMs": null, "verified": null },
  "depth": null,
  "orders": [
    { "id": "40", "side": "buy", "price": "0.9998", "qty": "12.5" },
    { "id": "41", "side": "sell", "price": "1.0002", "qty": "10" }
  ]
}
```

Example `MarketEvent`:
```json
{
  "type": "book_batch",
  "market": "NIS-USD",
  "meta": { "seq": "1", "venueTimeMs": 1796472063050, "recvTimeMs": null, "verified": null },
  "deltas": [
    { "type": "remove", "id": "41", "side": "sell" },
    { "type": "set", "id": "42", "side": "buy", "price": "1.0002", "qty": "15" }
  ]
}
```

Example `MarketEvent`:
```json
{
  "type": "trade",
  "market": "NIS-USD",
  "trade": { "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" }
}
```

Example `MarketEvent`:
```json
{
  "type": "trade_snapshot",
  "market": "NIS-USD",
  "trades": [
    { "id": "6", "timeMs": 1796472031000, "price": "1.0001", "qty": "0.5", "takerSide": "sell" },
    { "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" }
  ]
}
```

Example `MarketEvent`:
```json
{
  "type": "ticker",
  "market": "NIS-USD",
  "ticker": {
    "bid": "1.0002",
    "ask": null,
    "last": "1.0002",
    "volume24h": "10.5",
    "high24h": "1.0002",
    "low24h": "1.0001",
    "change24h": null,
    "change24hBps": null
  }
}
```

Example `MarketEvent`:
```json
{
  "type": "candle",
  "market": "NIS-USD",
  "candle": {
    "openTimeMs": 1796472060000,
    "timeframe": "1m",
    "open": "1.0002",
    "high": "1.0002",
    "low": "1.0002",
    "close": "1.0002",
    "volume": "10"
  }
}
```

Example `MarketEvent`:
```json
{
  "type": "candle_snapshot",
  "market": "NIS-USD",
  "timeframe": "1m",
  "candles": [
    {
      "openTimeMs": 1796472000000,
      "timeframe": "1m",
      "open": "1.0001",
      "high": "1.0001",
      "low": "1.0001",
      "close": "1.0001",
      "volume": "0.5"
    }
  ]
}
```

Example `MarketEvent`:
```json
{ "type": "status", "market": "NIS-USD", "state": "live", "reason": null }
```

### 2.4 Chain and genesis

These are the JSON forms of PROTOCOL 8.1 and 8.2.

```ts
interface AssetSpec {
  asset: AssetId;
  faucetAmount: Amount;
}

interface MarketSpec {
  market: MarketId;
  priceTick: Price;
  qtyStep: Qty;
  minQty: Qty;
}

interface ChainParams {
  blockIntervalMs: number;
  assets: AssetSpec[];
  markets: MarketSpec[];
  linkOrigins: string[];
  linkSunsetHeight: number | null;
}

interface GenesisConfig {
  version: 1;
  networkName: string;
  networkKind: NetworkKind;
  createdAtMs: number;
  salt: Hex;
  sequencer: Address;
  sequencerAccountPk: Hex;
  sequencerRecoveryCommit: Hash32;
  params: ChainParams;
}

interface NetworkInfo {
  genesis: GenesisConfig;
  chainId: Hash32;
  serverTimeMs: number;
  botAccounts: Address[];
}
```

`AssetSpec`: one asset of the chain and the amount one faucet transaction mints. `"0"` means the asset has no faucet.

Example `AssetSpec`:
```json
{ "asset": "NIS", "faucetAmount": "1000" }
```

`MarketSpec`: one devnet market. Every order price is a multiple of `priceTick`. Every order quantity is a multiple of `qtyStep` and at least `minQty`. The three fields are raw `u64` values in Rust and decimal strings in whole units here.

Example `MarketSpec`:
```json
{ "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }
```

`ChainParams`: the parameters fixed by the chain id. `assets` is sorted by `asset`, `markets` by `market`, `linkOrigins` by its text. `linkSunsetHeight` is `null` in v1.

Example `ChainParams`:
```json
{
  "blockIntervalMs": 1000,
  "assets": [
    { "asset": "NIS", "faucetAmount": "1000" },
    { "asset": "USD", "faucetAmount": "10000" }
  ],
  "markets": [
    { "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }
  ],
  "linkOrigins": ["http://127.0.0.1:8787", "http://localhost:5173", "http://localhost:8787"],
  "linkSunsetHeight": null
}
```

`GenesisConfig`: the definition of a network. Its NCE bytes give the chain id (PROTOCOL 8.1). `salt` is 32 hex digits and `sequencerAccountPk` 5248.

Example `GenesisConfig`:
```json
{
  "version": 1,
  "networkName": "niscoa-devnet",
  "networkKind": "testnet",
  "createdAtMs": 1796472000000,
  "salt": "000102030405060708090a0b0c0d0e0f",
  "sequencer": "tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj",
  "sequencerAccountPk": "<5248 hex>",
  "sequencerRecoveryCommit": "<64 hex>",
  "params": {
    "blockIntervalMs": 1000,
    "assets": [
      { "asset": "NIS", "faucetAmount": "1000" },
      { "asset": "USD", "faucetAmount": "10000" }
    ],
    "markets": [
      { "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }
    ],
    "linkOrigins": ["http://127.0.0.1:8787", "http://localhost:5173", "http://localhost:8787"],
    "linkSunsetHeight": null
  }
}
```

`NetworkInfo`: what a client needs to bind itself to a network.

| Field | Meaning |
|---|---|
| `genesis` | The `GenesisConfig` of the node's chain. |
| `chainId` | The chain id as the node computed it. A wallet MUST compute the chain id from `genesis` itself (PROTOCOL 8.1) and MUST NOT sign anything when the two differ. |
| `serverTimeMs` | The node's clock when it built the response. |
| `botAccounts` | The addresses of the node's bot: the maker account, then the taker account. They are listed whether or not the bot is running. Their orders and trades are simulated activity. |

Example `NetworkInfo`:
```json
{
  "genesis": {
    "version": 1,
    "networkName": "niscoa-devnet",
    "networkKind": "testnet",
    "createdAtMs": 1796472000000,
    "salt": "000102030405060708090a0b0c0d0e0f",
    "sequencer": "tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj",
    "sequencerAccountPk": "<5248 hex>",
    "sequencerRecoveryCommit": "<64 hex>",
    "params": {
      "blockIntervalMs": 1000,
      "assets": [
        { "asset": "NIS", "faucetAmount": "1000" },
        { "asset": "USD", "faucetAmount": "10000" }
      ],
      "markets": [
        { "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }
      ],
      "linkOrigins": ["http://127.0.0.1:8787", "http://localhost:5173", "http://localhost:8787"],
      "linkSunsetHeight": null
    }
  },
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "serverTimeMs": 1796472060000,
  "botAccounts": [
    "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2",
    "tnis1q9zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygcjrgs8"
  ]
}
```

### 2.5 Transactions

These are the JSON forms of PROTOCOL 8.3 and 8.4. A payload is an object whose `type` names the variant. Its other keys are the payload's fields.

```ts
interface RegisterPayload {
  type: "register";
  accountPk: Hex;
  recoveryCommit: Hash32;
}

interface TransferPayload {
  type: "transfer";
  to: Address;
  asset: AssetId;
  amount: Amount;
  memo: string;
}

interface LinkPayload {
  type: "link";
  scheme: LegacyScheme;
  legacyId: LegacyId;
  origin: string;
  nonce: Hex;
  issuedAtMs: number;
  expiresAtMs: number;
  legacySig: Hex;
}

interface RecoveryRotatePayload {
  type: "recovery_rotate";
  newAccountPk: Hex;
  newRecoveryCommit: Hash32 | null;
}

interface UnlinkPayload {
  type: "unlink";
  legacyId: LegacyId;
}

interface TradingDepositPayload {
  type: "trading_deposit";
  asset: AssetId;
  amount: Amount;
}

interface TradingWithdrawPayload {
  type: "trading_withdraw";
  asset: AssetId;
  amount: Amount;
}

interface FaucetPayload {
  type: "faucet";
  to: Address;
  asset: AssetId;
  amount: Amount;
}

interface Fill {
  maker: Address;
  taker: Address;
  takerSide: Side;
  price: Price;
  qty: Qty;
  makerOrder: OrderId;
  takerOrder: OrderId;
}

interface SettlePayload {
  type: "settle";
  market: MarketId;
  fills: Fill[];
}

type Payload =
  | RegisterPayload
  | TransferPayload
  | LinkPayload
  | RecoveryRotatePayload
  | UnlinkPayload
  | TradingDepositPayload
  | TradingWithdrawPayload
  | FaucetPayload
  | SettlePayload;

interface TxBody {
  version: 1;
  chainId: Hash32;
  account: Address;
  nonce: number;
  validUntilMs: number;
  payload: Payload;
}

type TxAuth =
  | { type: "composite"; sig: Hex }
  | { type: "recovery"; recoveryPk: Hex; sig: Hex };

interface SignedTx {
  body: TxBody;
  auth: TxAuth;
}
```

| `type` | PROTOCOL tag | Auth | Sender | Effect |
|---|---|---|---|---|
| `register` | 1 | `composite` | an address that is not registered | records the account's keys; nonce 0 |
| `transfer` | 3 | `composite` | a registered account | moves `amount` of `asset` from the sender's main balance to the main balance of `to` |
| `link` | 5 | `composite` | a registered account | records a wallet link (PROTOCOL 9.5) |
| `recovery_rotate` | 8 | `recovery` | a registered account | installs a new account key and, when present, a new recovery commitment; revokes every grant |
| `unlink` | 9 | `composite` | the account that holds the link | removes the link |
| `trading_deposit` | 10 | `composite` | a registered account | moves `amount` from the main balance to the trading balance |
| `trading_withdraw` | 11 | `composite` | a registered account | moves `amount` from the trading balance to the main balance |
| `faucet` | 32 | `composite` | the sequencer only | mints `amount` of `asset` to the main balance of `to` |
| `settle` | 33 | `composite` | the sequencer only | applies fills to trading balances |

"A registered account" excludes the sequencer. The sequencer account sends `faucet` and `settle` and nothing else. A client never submits `faucet` or `settle`. They appear in blocks and in transaction records.

`RegisterPayload`: the generation-0 account key and recovery commitment of the sender's address.

Example `Payload`:
```json
{ "type": "register", "accountPk": "<5248 hex>", "recoveryCommit": "<64 hex>" }
```

`TransferPayload`: `memo` is public text of at most 256 UTF-8 bytes. The empty string means no memo.

Example `Payload`:
```json
{
  "type": "transfer",
  "to": "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459",
  "asset": "NIS",
  "amount": "12.5",
  "memo": "lunch"
}
```

`LinkPayload`: the fields of a link statement and the legacy signature over it. `nonce` is 32 hex digits. `legacySig` holds the raw bytes of PROTOCOL 9.4.

Example `Payload`:
```json
{
  "type": "link",
  "scheme": "solana_raw",
  "legacyId": "solana:11111111111111111111111111111111",
  "origin": "http://localhost:8787",
  "nonce": "000102030405060708090a0b0c0d0e0f",
  "issuedAtMs": 1796472000000,
  "expiresAtMs": 1796472600000,
  "legacySig": "<128 hex>"
}
```

`RecoveryRotatePayload`: the account key of the next generation and the recovery commitment of the next generation. A wallet always sends a commitment.

Example `Payload`:
```json
{ "type": "recovery_rotate", "newAccountPk": "<5248 hex>", "newRecoveryCommit": "<64 hex>" }
```

`UnlinkPayload`: removes the live link of `legacyId`.

Example `Payload`:
```json
{ "type": "unlink", "legacyId": "solana:11111111111111111111111111111111" }
```

`TradingDepositPayload`: funds the trading balance, which backs orders.

Example `Payload`:
```json
{ "type": "trading_deposit", "asset": "USD", "amount": "1000" }
```

`TradingWithdrawPayload`: returns funds to the main balance. The node refuses it with `reserved_by_orders` when open orders need the amount.

Example `Payload`:
```json
{ "type": "trading_withdraw", "asset": "USD", "amount": "250" }
```

`FaucetPayload`: built and signed by the node.

Example `Payload`:
```json
{
  "type": "faucet",
  "to": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "asset": "USD",
  "amount": "10000"
}
```

`Fill`: one match between a resting order (`maker`) and an incoming order (`taker`), at the maker's price. The quote amount is `price * qty / 10^8` in raw units and is exact.

Example `Fill`:
```json
{
  "maker": "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2",
  "taker": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "takerSide": "buy",
  "price": "1.0002",
  "qty": "10",
  "makerOrder": "41",
  "takerOrder": "42"
}
```

`SettlePayload`: built and signed by the node. At most 500 fills of one market, in match order.

Example `Payload`:
```json
{
  "type": "settle",
  "market": "NIS-USD",
  "fills": [
    {
      "maker": "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2",
      "taker": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "takerSide": "buy",
      "price": "1.0002",
      "qty": "10",
      "makerOrder": "41",
      "takerOrder": "42"
    }
  ]
}
```

`TxBody`: what is signed. `nonce` is the account nonce for `composite` auth and the recovery nonce for `recovery` auth. `validUntilMs` 0 means no expiry; a wallet sets a time at most 600 000 ms ahead.

Example `TxBody`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "nonce": 2,
  "validUntilMs": 1796472660000,
  "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
}
```

`TxAuth`: the signature over `NCE(TxBody)`. `composite` carries an account signature (9382 hex digits). `recovery` carries the recovery public key (128 hex digits) and a recovery signature (59584 hex digits).

Example `TxAuth`:
```json
{ "type": "composite", "sig": "<9382 hex>" }
```

Example `TxAuth`:
```json
{ "type": "recovery", "recoveryPk": "<128 hex>", "sig": "<59584 hex>" }
```

`SignedTx`: a transaction. Its id is `txid = SHA3-256("NISCOA-TX-V1" || NCE(body))` and does not cover `auth`.

Example `SignedTx`:
```json
{
  "body": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "nonce": 3,
    "validUntilMs": 1796472660000,
    "payload": {
      "type": "transfer",
      "to": "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459",
      "asset": "NIS",
      "amount": "12.5",
      "memo": ""
    }
  },
  "auth": { "type": "composite", "sig": "<9382 hex>" }
}
```

### 2.6 Accounts and links

```ts
interface KeyState {
  accountPk: Hex;
  recoveryCommit: Hash32;
  accountGeneration: number;
  recoveryGeneration: number;
}

interface Balance {
  asset: AssetId;
  main: Amount;
  trading: Amount;
  reserved: Amount;
}

interface LinkRecord {
  legacyId: LegacyId;
  account: Address;
  scheme: LegacyScheme;
  origin: string;
  nonce: Hex;
  issuedAtMs: number;
  expiresAtMs: number;
  legacySig: Hex;
  height: number;
  timeMs: number;
}

interface AccountRecord {
  address: Address;
  keys: KeyState | null;
  nonce: number;
  recoveryNonce: number;
  balances: Balance[];
  links: LinkRecord[];
}
```

`KeyState`: the keys in force and their generations (PROTOCOL 6.2 and 8.6).

Example `KeyState`:
```json
{ "accountPk": "<5248 hex>", "recoveryCommit": "<64 hex>", "accountGeneration": 0, "recoveryGeneration": 0 }
```

`Balance`: the balances of one asset. `main` is spendable by `transfer`. `trading` backs orders and is the only balance a `settle` changes. `reserved` is the part of `trading` that open orders reserve (PROTOCOL 10.8); it is node state and is not on the ledger. The amount free for a new order or a withdrawal is `trading` minus `reserved`.

Example `Balance`:
```json
{ "asset": "USD", "main": "9000", "trading": "989.998", "reserved": "15.003" }
```

`LinkRecord`: the live link of one legacy identity (PROTOCOL 9.5). `height` and `timeMs` are those of the block that included the `link`.

Example `LinkRecord`:
```json
{
  "legacyId": "solana:11111111111111111111111111111111",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "scheme": "solana_raw",
  "origin": "http://localhost:8787",
  "nonce": "000102030405060708090a0b0c0d0e0f",
  "issuedAtMs": 1796472000000,
  "expiresAtMs": 1796472600000,
  "legacySig": "<128 hex>",
  "height": 9,
  "timeMs": 1796472050000
}
```

`AccountRecord`: the node's view of one address in the pending state (PROTOCOL 8.9). It includes the effect of transactions that are admitted and not yet in a block. Those are not final.

| Field | Meaning |
|---|---|
| `keys` | `null` until the address is registered. |
| `nonce` | The nonce the next `composite` transaction of the account must carry. |
| `recoveryNonce` | The nonce the next `recovery` transaction must carry. |
| `balances` | One entry per asset whose `main` or `trading` is not zero, sorted by `asset`. |
| `links` | The live links the account holds, in the byte order of `NCE(legacy_id)`. |

An address the ledger has never seen has a record with `keys` `null`, both nonces 0 and two empty lists.

Example `AccountRecord`:
```json
{
  "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "keys": { "accountPk": "<5248 hex>", "recoveryCommit": "<64 hex>", "accountGeneration": 0, "recoveryGeneration": 0 },
  "nonce": 2,
  "recoveryNonce": 0,
  "balances": [
    { "asset": "NIS", "main": "1000", "trading": "10", "reserved": "0" },
    { "asset": "USD", "main": "9000", "trading": "989.998", "reserved": "15.003" }
  ],
  "links": []
}
```

### 2.7 Blocks

```ts
interface BlockHeader {
  version: 1;
  chainId: Hash32;
  height: number;
  prev: Hash32;
  txRoot: Hash32;
  txCount: number;
  stateRoot: Hash32;
  timeMs: number;
}

interface SignedBlock {
  header: BlockHeader;
  txs: SignedTx[];
  sequencerSig: Hex;
}

interface BlockSummary {
  hash: Hash32;
  header: BlockHeader;
}

interface Block {
  hash: Hash32;
  block: SignedBlock;
  txids: Hash32[];
}

type TxStatus =
  | { type: "pending" }
  | { type: "included"; height: number; index: number };

interface TxRecord {
  txid: Hash32;
  tx: SignedTx;
  status: TxStatus;
  timeMs: number;
}

interface TxAccepted {
  txid: Hash32;
  status: TxStatus;
}
```

`BlockHeader`: the header of PROTOCOL 8.8. `prev` is 64 zero digits in the genesis block.

Example `BlockHeader`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "height": 12,
  "prev": "<64 hex>",
  "txRoot": "<64 hex>",
  "txCount": 1,
  "stateRoot": "<64 hex>",
  "timeMs": 1796472063000
}
```

`SignedBlock`: a block as the ledger defines it. `sequencerSig` is an account signature (9382 hex digits) over `NCE(header)`.

Example `SignedBlock`:
```json
{
  "header": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "height": 12,
    "prev": "<64 hex>",
    "txRoot": "<64 hex>",
    "txCount": 1,
    "stateRoot": "<64 hex>",
    "timeMs": 1796472063000
  },
  "txs": [
    {
      "body": {
        "version": 1,
        "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
        "account": "tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj",
        "nonce": 9,
        "validUntilMs": 0,
        "payload": {
          "type": "settle",
          "market": "NIS-USD",
          "fills": [
            {
              "maker": "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2",
              "taker": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
              "takerSide": "buy",
              "price": "1.0002",
              "qty": "10",
              "makerOrder": "41",
              "takerOrder": "42"
            }
          ]
        }
      },
      "auth": { "type": "composite", "sig": "<9382 hex>" }
    }
  ],
  "sequencerSig": "<9382 hex>"
}
```

`BlockSummary`: a block without its transactions. `hash` is the block hash of `header`.

Example `BlockSummary`:
```json
{
  "hash": "<64 hex>",
  "header": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "height": 12,
    "prev": "<64 hex>",
    "txRoot": "<64 hex>",
    "txCount": 1,
    "stateRoot": "<64 hex>",
    "timeMs": 1796472063000
  }
}
```

`Block`: a block with its transactions. `txids[i]` is the id of `block.txs[i]`.

Example `Block`:
```json
{
  "hash": "<64 hex>",
  "block": {
    "header": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "height": 11,
      "prev": "<64 hex>",
      "txRoot": "<64 hex>",
      "txCount": 1,
      "stateRoot": "<64 hex>",
      "timeMs": 1796472061000
    },
    "txs": [
      {
        "body": {
          "version": 1,
          "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
          "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
          "nonce": 1,
          "validUntilMs": 1796472660000,
          "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
        },
        "auth": { "type": "composite", "sig": "<9382 hex>" }
      }
    ],
    "sequencerSig": "<9382 hex>"
  },
  "txids": ["<64 hex>"]
}
```

`TxStatus`: `pending` means admitted to the pending block. It is not final: the transaction is lost if the node stops before it seals the block (PROTOCOL 8.9). `included` means the block at `height` is durable and holds the transaction at position `index`, counted from 0.

Example `TxStatus`:
```json
{ "type": "included", "height": 11, "index": 0 }
```

`TxRecord`: a transaction the node knows, with its status. `timeMs` is the `timeMs` of the block that carries it; for a pending transaction it is the time already fixed for the pending block.

Example `TxRecord`:
```json
{
  "txid": "<64 hex>",
  "tx": {
    "body": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "nonce": 1,
      "validUntilMs": 1796472660000,
      "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
    },
    "auth": { "type": "composite", "sig": "<9382 hex>" }
  },
  "status": { "type": "included", "height": 11, "index": 0 },
  "timeMs": 1796472061000
}
```

`TxAccepted`: the reply to a submitted transaction. `status` is always `pending` in this reply.

Example `TxAccepted`:
```json
{ "txid": "<64 hex>", "status": { "type": "pending" } }
```

### 2.8 Sessions and orders

These are the JSON forms of PROTOCOL 10, and the request bodies built from them.

```ts
interface Budget {
  asset: AssetId;
  limit: Amount;
  perOrderMax: Amount;
}

interface SessionGrant {
  version: 1;
  chainId: Hash32;
  account: Address;
  sessionPk: Hex;
  notBeforeMs: number;
  expiresAtMs: number;
  salt: Hex;
  markets: MarketId[];
  budgets: Budget[];
}

interface SignedGrant {
  grant: SessionGrant;
  sig: Hex;
}

interface SessionOpen {
  version: 1;
  chainId: Hash32;
  grantId: Hash32;
  issuedAtMs: number;
}

interface SessionOpenRequest {
  grant: SignedGrant;
  open: SessionOpen;
  openSig: Hex;
}

interface GrantRevoke {
  version: 1;
  chainId: Hash32;
  account: Address;
  grantId: Hash32 | null;
  issuedAtMs: number;
}

interface SignedGrantRevoke {
  revoke: GrantRevoke;
  sig: Hex;
}

interface OrderIntent {
  version: 1;
  chainId: Hash32;
  account: Address;
  grantId: Hash32;
  market: MarketId;
  side: Side;
  price: Price;
  qty: Qty;
  tif: Tif;
  postOnly: boolean;
  clientId: Hex;
  expiresAtMs: number;
}

interface SignedOrder {
  intent: OrderIntent;
  sig: Hex;
}

interface CancelIntent {
  version: 1;
  chainId: Hash32;
  grantId: Hash32;
  orderId: OrderId;
  issuedAtMs: number;
}

interface SignedCancel {
  cancel: CancelIntent;
  sig: Hex;
}

interface BudgetUsage {
  asset: AssetId;
  charged: Amount;
  open: Amount;
}

type Decision =
  | { type: "allow"; spendAsset: AssetId; spend: Amount }
  | { type: "refuse"; reason: Reason };
```

Who signs what

| Object | Signature field | Signed by | ctx (PROTOCOL 3.2) | Hex digits |
|---|---|---|---|---|
| `SessionGrant` | `SignedGrant.sig` | account key | `niscoa/grant/v1` | 9382 |
| `SessionOpen` | `SessionOpenRequest.openSig` | session key | `niscoa/session-open/v1` | 6746 |
| `GrantRevoke` | `SignedGrantRevoke.sig` | account key | `niscoa/grant-revoke/v1` | 9382 |
| `OrderIntent` | `SignedOrder.sig` | session key | `niscoa/order/v1` | 6746 |
| `CancelIntent` | `SignedCancel.sig` | session key | `niscoa/cancel/v1` | 6746 |

`Budget`: the largest cumulative amount of `asset` that orders under a grant may spend (`limit`), and the largest amount one order may spend (`perOrderMax`). A buy spends the quote asset, a sell the base asset.

Example `Budget`:
```json
{ "asset": "USD", "limit": "5000", "perOrderMax": "500" }
```

`SessionGrant`: the allow-list an account key gives to one session key (PROTOCOL 10.1). `markets` is sorted and not empty. `budgets` is sorted by `asset` and not empty. `expiresAtMs` is at most 86 400 000 ms after `notBeforeMs`. `sessionPk` is 3968 hex digits and `salt` 32.

Example `SessionGrant`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "sessionPk": "<3968 hex>",
  "notBeforeMs": 1796472060000,
  "expiresAtMs": 1796475660000,
  "salt": "000102030405060708090a0b0c0d0e0f",
  "markets": ["NIS-USD"],
  "budgets": [
    { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
    { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
  ]
}
```

`SignedGrant`: a grant and the account key's signature. Its id is `grantId = SHA3-256("NISCOA-GRANT-V1" || NCE(grant))`.

Example `SignedGrant`:
```json
{
  "grant": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "sessionPk": "<3968 hex>",
    "notBeforeMs": 1796472060000,
    "expiresAtMs": 1796475660000,
    "salt": "000102030405060708090a0b0c0d0e0f",
    "markets": ["NIS-USD"],
    "budgets": [
      { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
      { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
    ]
  },
  "sig": "<9382 hex>"
}
```

`SessionOpen`: proof that the opener holds the session key (PROTOCOL 10.2).

Example `SessionOpen`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "grantId": "<64 hex>",
  "issuedAtMs": 1796472060000
}
```

`SessionOpenRequest`: the body that opens a session.

Example `SessionOpenRequest`:
```json
{
  "grant": {
    "grant": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "sessionPk": "<3968 hex>",
      "notBeforeMs": 1796472060000,
      "expiresAtMs": 1796475660000,
      "salt": "000102030405060708090a0b0c0d0e0f",
      "markets": ["NIS-USD"],
      "budgets": [
        { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
        { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
      ]
    },
    "sig": "<9382 hex>"
  },
  "open": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "grantId": "<64 hex>",
    "issuedAtMs": 1796472060000
  },
  "openSig": "<6746 hex>"
}
```

`GrantRevoke`: revocation by the account key (PROTOCOL 10.4). `grantId` `null` revokes every grant of the account.

Example `GrantRevoke`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "grantId": null,
  "issuedAtMs": 1796472900000
}
```

`SignedGrantRevoke`: the body that revokes.

Example `SignedGrantRevoke`:
```json
{
  "revoke": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "grantId": "<64 hex>",
    "issuedAtMs": 1796472900000
  },
  "sig": "<9382 hex>"
}
```

`OrderIntent`: one limit order (PROTOCOL 10.5). `clientId` is 16 random bytes, unique within the grant; it makes a retry safe. `expiresAtMs` is the lifetime of the order and is at most the grant's `expiresAtMs`. `tif` is `"gtc"` or `"ioc"`. A market order is a limit order with `"ioc"` at a price that crosses the book.

Example `OrderIntent`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "grantId": "<64 hex>",
  "market": "NIS-USD",
  "side": "buy",
  "price": "1.0002",
  "qty": "25",
  "tif": "gtc",
  "postOnly": false,
  "clientId": "000102030405060708090a0b0c0d0e0f",
  "expiresAtMs": 1796472660000
}
```

`SignedOrder`: the body that places an order.

Example `SignedOrder`:
```json
{
  "intent": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "grantId": "<64 hex>",
    "market": "NIS-USD",
    "side": "buy",
    "price": "1.0002",
    "qty": "25",
    "tif": "gtc",
    "postOnly": false,
    "clientId": "000102030405060708090a0b0c0d0e0f",
    "expiresAtMs": 1796472660000
  },
  "sig": "<6746 hex>"
}
```

`CancelIntent`: cancels one order (PROTOCOL 10.9). Any open session of an account can cancel any open order of that account.

Example `CancelIntent`:
```json
{
  "version": 1,
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "grantId": "<64 hex>",
  "orderId": "42",
  "issuedAtMs": 1796472120000
}
```

`SignedCancel`: the body that cancels.

Example `SignedCancel`:
```json
{
  "cancel": {
    "version": 1,
    "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
    "grantId": "<64 hex>",
    "orderId": "42",
    "issuedAtMs": 1796472120000
  },
  "sig": "<6746 hex>"
}
```

`BudgetUsage`: the counters of one budget (PROTOCOL 10.8 and 10.11). `charged` is the spend of everything filled, valued at each order's limit price, plus the spend of what is still open. `open` is the part of `charged` that belongs to open orders. What is left of the budget is `limit` minus `charged`.

Example `BudgetUsage`:
```json
{ "asset": "USD", "charged": "25.005", "open": "15.003" }
```

`Decision`: the result of the local order preview in the wallet (section 5.3). `allow` carries the asset and amount the order would spend. `refuse` carries the reason of the first failing step.

Example `Decision`:
```json
{ "type": "allow", "spendAsset": "USD", "spend": "25.005" }
```

Example `Decision`:
```json
{ "type": "refuse", "reason": "per_order_limit" }
```

### 2.9 Node records

These types exist only in the node's interface. They are not signed and not hashed.

```ts
interface Health {
  status: "ok";
  version: string;
  networkName: string;
  chainId: Hash32;
  headHeight: number;
  serverTimeMs: number;
}

interface MarketInfo {
  market: MarketId;
  base: AssetId;
  quote: AssetId;
  priceTick: Price;
  qtyStep: Qty;
  minQty: Qty;
  liquidity: "bot" | "users";
}

interface SessionInfo {
  grantId: Hash32;
  account: Address;
  markets: MarketId[];
  budgets: Budget[];
  notBeforeMs: number;
  expiresAtMs: number;
}

interface GrantStatus extends SessionInfo {
  revoked: boolean;
}

interface SessionState extends GrantStatus {
  usage: BudgetUsage[];
}

interface SessionOpened {
  session: SessionState;
  readToken: Hex;
}

interface RevokeResult {
  revoked: Hash32[];
  cancelledOrders: OrderId[];
}

interface OrderState {
  orderId: OrderId;
  account: Address;
  grantId: Hash32;
  clientId: Hex;
  market: MarketId;
  side: Side;
  price: Price;
  qty: Qty;
  filled: Qty;
  remaining: Qty;
  tif: Tif;
  postOnly: boolean;
  status: OrderStatus;
  cancelReason: CancelReason | null;
  createdAtMs: number;
  updatedAtMs: number;
  expiresAtMs: number;
}

interface AccountFill {
  market: MarketId;
  orderId: OrderId;
  side: Side;
  liquidity: Liquidity;
  price: Price;
  qty: Qty;
  quote: Amount;
  makerOrder: OrderId;
  takerOrder: OrderId;
  timeMs: number;
  settled: boolean;
  height: number | null;
  txid: Hash32 | null;
}

interface OrderPlaced {
  order: OrderState;
  fills: AccountFill[];
}

interface OrderCancelled {
  order: OrderState;
}

interface FaucetRequest {
  address: Address;
}

interface FaucetTx {
  asset: AssetId;
  amount: Amount;
  txid: Hash32;
}

interface FaucetResult {
  txs: FaucetTx[];
}

interface BlockPage {
  blocks: BlockSummary[];
  nextPageToken: string | null;
}

interface TxPage {
  txs: TxRecord[];
  nextPageToken: string | null;
}

interface SessionList {
  sessions: GrantStatus[];
}

interface MarketList {
  markets: MarketInfo[];
}

interface TradePage {
  trades: Trade[];
  nextPageToken: string | null;
}

interface CandleList {
  market: MarketId;
  timeframe: Timeframe;
  candles: Candle[];
}

interface OrderPage {
  orders: OrderState[];
  nextPageToken: string | null;
}

interface FillPage {
  fills: AccountFill[];
  nextPageToken: string | null;
}
```

`Health`: the node is up. `version` is the software version. `headHeight` is the height of the last durable block.

Example `Health`:
```json
{
  "status": "ok",
  "version": "0.1.0",
  "networkName": "niscoa-devnet",
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "headHeight": 12,
  "serverTimeMs": 1796472064000
}
```

`MarketInfo`: one devnet market: its `MarketSpec`, its two assets, and where its liquidity comes from. `"bot"` means the node's bot quotes and trades in the market, so the book and the tape are simulated activity and an interface MUST say so. `"users"` means the node runs no bot.

Example `MarketInfo`:
```json
{
  "market": "NIS-USD",
  "base": "NIS",
  "quote": "USD",
  "priceTick": "0.0001",
  "qtyStep": "0.01",
  "minQty": "0.01",
  "liquidity": "bot"
}
```

`SessionInfo`: the public content of a grant with its id. It carries no key and no token.

Example `SessionInfo`:
```json
{
  "grantId": "<64 hex>",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "markets": ["NIS-USD"],
  "budgets": [
    { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
    { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
  ],
  "notBeforeMs": 1796472060000,
  "expiresAtMs": 1796475660000
}
```

`GrantStatus`: a grant that was opened on the node, with its revoked flag.

Example `GrantStatus`:
```json
{
  "grantId": "<64 hex>",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "markets": ["NIS-USD"],
  "budgets": [
    { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
    { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
  ],
  "notBeforeMs": 1796472060000,
  "expiresAtMs": 1796475660000,
  "revoked": false
}
```

`SessionState`: a grant with its budget counters. `usage` has one entry per budget, in the order of `budgets`.

Example `SessionState`:
```json
{
  "grantId": "<64 hex>",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "markets": ["NIS-USD"],
  "budgets": [
    { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
    { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
  ],
  "notBeforeMs": 1796472060000,
  "expiresAtMs": 1796475660000,
  "revoked": false,
  "usage": [
    { "asset": "NIS", "charged": "0", "open": "0" },
    { "asset": "USD", "charged": "25.005", "open": "15.003" }
  ]
}
```

`SessionOpened`: the reply to opening a session. `readToken` is 64 hex digits (section 1.4).

Example `SessionOpened`:
```json
{
  "session": {
    "grantId": "<64 hex>",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "markets": ["NIS-USD"],
    "budgets": [
      { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
      { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
    ],
    "notBeforeMs": 1796472060000,
    "expiresAtMs": 1796475660000,
    "revoked": false,
    "usage": [
      { "asset": "NIS", "charged": "0", "open": "0" },
      { "asset": "USD", "charged": "0", "open": "0" }
    ]
  },
  "readToken": "<64 hex>"
}
```

`RevokeResult`: the reply to a revocation. `revoked` lists the grants the request covers that are now revoked, in ascending order of their bytes. `cancelledOrders` lists the orders this request cancelled, ascending.

Example `RevokeResult`:
```json
{ "revoked": ["<64 hex>"], "cancelledOrders": ["42"] }
```

`OrderState`: one devnet order as the node sees it.

| Field | Meaning |
|---|---|
| `orderId` | Assigned by the node when it accepts the order. Starts at 1, increases, and is never reused on a chain. |
| `account`, `grantId`, `clientId`, `market`, `side`, `price`, `qty`, `tif`, `postOnly`, `expiresAtMs` | Copied from the `OrderIntent`. |
| `filled` | Quantity matched so far, settled or not. |
| `remaining` | `qty` minus `filled`. While the order is open it rests in the book. When the order is cancelled it is the quantity that was cancelled. |
| `status` | `open`, `filled` (`remaining` is `"0"`) or `cancelled`. |
| `cancelReason` | Set when `status` is `cancelled`, otherwise `null`. |
| `createdAtMs` | The node's clock when it accepted the order. |
| `updatedAtMs` | The node's clock at the last change of this record. |

Example `OrderState`:
```json
{
  "orderId": "42",
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "grantId": "<64 hex>",
  "clientId": "000102030405060708090a0b0c0d0e0f",
  "market": "NIS-USD",
  "side": "buy",
  "price": "1.0002",
  "qty": "25",
  "filled": "10",
  "remaining": "15",
  "tif": "gtc",
  "postOnly": false,
  "status": "open",
  "cancelReason": null,
  "createdAtMs": 1796472063000,
  "updatedAtMs": 1796472063000,
  "expiresAtMs": 1796472660000
}
```

`AccountFill`: one fill as one of its two accounts sees it.

| Field | Meaning |
|---|---|
| `orderId`, `side` | The order of this account that was filled, and its side. |
| `liquidity` | `maker` when this account's order was resting, `taker` when it was incoming. |
| `price`, `qty` | The maker's price and the matched quantity. |
| `quote` | `price * qty / 10^8` in raw units: the amount of the quote asset that changes hands. |
| `makerOrder`, `takerOrder` | The two orders. The pair is unique on a chain and is the key of a fill. |
| `timeMs` | The `timeMs` of the block that carries the fill's `settle`. It is fixed when the fill is matched. |
| `settled` | `false` from the match until the block is durable. An unsettled fill is provisional and is lost if the node stops (PROTOCOL 10.7). |
| `height`, `txid` | The block and the `settle` transaction, once `settled` is `true`; `null` before. |

Example `AccountFill`:
```json
{
  "market": "NIS-USD",
  "orderId": "42",
  "side": "buy",
  "liquidity": "taker",
  "price": "1.0002",
  "qty": "10",
  "quote": "10.002",
  "makerOrder": "41",
  "takerOrder": "42",
  "timeMs": 1796472063000,
  "settled": true,
  "height": 12,
  "txid": "<64 hex>"
}
```

`OrderPlaced`: the reply to an accepted order: its state after matching, and the fills it produced on arrival, in match order. Those fills have `settled` `false`.

Example `OrderPlaced`:
```json
{
  "order": {
    "orderId": "42",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "grantId": "<64 hex>",
    "clientId": "000102030405060708090a0b0c0d0e0f",
    "market": "NIS-USD",
    "side": "buy",
    "price": "1.0002",
    "qty": "25",
    "filled": "10",
    "remaining": "15",
    "tif": "gtc",
    "postOnly": false,
    "status": "open",
    "cancelReason": null,
    "createdAtMs": 1796472063000,
    "updatedAtMs": 1796472063000,
    "expiresAtMs": 1796472660000
  },
  "fills": [
    {
      "market": "NIS-USD",
      "orderId": "42",
      "side": "buy",
      "liquidity": "taker",
      "price": "1.0002",
      "qty": "10",
      "quote": "10.002",
      "makerOrder": "41",
      "takerOrder": "42",
      "timeMs": 1796472063000,
      "settled": false,
      "height": null,
      "txid": null
    }
  ]
}
```

`OrderCancelled`: the reply to a cancel: the order after the cancel.

Example `OrderCancelled`:
```json
{
  "order": {
    "orderId": "42",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "grantId": "<64 hex>",
    "clientId": "000102030405060708090a0b0c0d0e0f",
    "market": "NIS-USD",
    "side": "buy",
    "price": "1.0002",
    "qty": "25",
    "filled": "10",
    "remaining": "15",
    "tif": "gtc",
    "postOnly": false,
    "status": "cancelled",
    "cancelReason": "requested",
    "createdAtMs": 1796472063000,
    "updatedAtMs": 1796472120500,
    "expiresAtMs": 1796472660000
  }
}
```

`FaucetRequest`: the address to fund.

Example `FaucetRequest`:
```json
{ "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha" }
```

`FaucetTx`: one `faucet` transaction the node built for the request.

Example `FaucetTx`:
```json
{ "asset": "NIS", "amount": "1000", "txid": "<64 hex>" }
```

`FaucetResult`: the reply of the faucet: one entry per asset whose faucet amount is not zero, sorted by `asset`. The transactions are pending.

Example `FaucetResult`:
```json
{
  "txs": [
    { "asset": "NIS", "amount": "1000", "txid": "<64 hex>" },
    { "asset": "USD", "amount": "10000", "txid": "<64 hex>" }
  ]
}
```

The list types `BlockPage`, `TxPage`, `SessionList`, `MarketList`, `TradePage`, `CandleList`, `OrderPage` and `FillPage` wrap the items of one route. Their examples are in section 3 with the route that returns them.

## 3. REST routes

### 3.1 Route list and common rules

| Route | Section | Authorisation | Request | Response |
|---|---|---|---|---|
| `GET /v1/health` | 3.2 | none | | `Health` |
| `GET /v1/chain/genesis` | 3.2 | none | | `NetworkInfo` |
| `GET /v1/chain/params` | 3.2 | none | | `ChainParams` |
| `GET /v1/chain/head` | 3.2 | none | | `BlockSummary` |
| `GET /v1/chain/blocks` | 3.2 | none | query `pageSize`, `pageToken` | `BlockPage` |
| `GET /v1/chain/blocks/{height}` | 3.2 | none | | `Block` |
| `GET /v1/chain/txs/{txid}` | 3.2 | none | | `TxRecord` |
| `POST /v1/txs` | 3.3 | signature inside | body `SignedTx` | `TxAccepted` |
| `GET /v1/accounts/{address}` | 3.4 | none | | `AccountRecord` |
| `GET /v1/accounts/{address}/txs` | 3.4 | none | query `pageSize`, `pageToken` | `TxPage` |
| `GET /v1/accounts/{address}/sessions` | 3.4 | none | | `SessionList` |
| `POST /v1/faucet` | 3.4 | none; limited | body `FaucetRequest` | `FaucetResult` |
| `GET /v1/links/{legacyId}` | 3.4 | none | | `LinkRecord` |
| `POST /v1/sessions` | 3.5 | signatures inside | body `SessionOpenRequest` | `SessionOpened` |
| `POST /v1/sessions/revoke` | 3.5 | signature inside | body `SignedGrantRevoke` | `RevokeResult` |
| `GET /v1/sessions/{grantId}` | 3.5 | read token | | `SessionState` |
| `POST /v1/orders` | 3.6 | signature inside | body `SignedOrder` | `OrderPlaced` |
| `POST /v1/orders/cancel` | 3.6 | signature inside | body `SignedCancel` | `OrderCancelled` |
| `GET /v1/orders` | 3.6 | read token | query `market`, `status`, `pageSize`, `pageToken` | `OrderPage` |
| `GET /v1/orders/{orderId}` | 3.6 | read token | | `OrderState` |
| `GET /v1/fills` | 3.6 | read token | query `market`, `pageSize`, `pageToken` | `FillPage` |
| `GET /v1/markets` | 3.7 | none | | `MarketList` |
| `GET /v1/markets/{market}/book` | 3.7 | none | query `depth` | `BookSnapshotEvent` |
| `GET /v1/markets/{market}/trades` | 3.7 | none | query `pageSize`, `pageToken` | `TradePage` |
| `GET /v1/markets/{market}/candles` | 3.7 | none | query `timeframe`, `before`, `pageSize` | `CandleList` |
| `GET /v1/ws` | 4 | none; private topics need the read token | WebSocket upgrade | frames of section 4 |

These are all the routes. The node has no other route under `/v1`.

Rules for every route

1. Every route can answer `malformed`, `unavailable` and `internal`. Every `POST` route can also answer `rate_limited`, and `unauthorized` when the request carries an `Authorization` header. The line "Errors" of a route lists what the route adds, in the order the node checks.
2. A `POST` request is checked in this order: the rate limit; the `Authorization` header; the length of the body and its decoding as the documented type (`malformed`); then the checks of the route.
3. A request to a route marked "read token" is checked in this order: the token (`unauthorized`); then the parameters.
4. The node answers a `POST` only after the change it reports is stored: in the pending block for a transaction, on disk for a session, an order, a cancel and a revocation.
5. Chain reads (`head`, `blocks`, `blocks/{height}`) show durable blocks only. Account reads show the pending state (PROTOCOL 8.9). A read never waits for a block.
6. A read shows the node's state after its last command or timer pass (ARCHITECTURE 3.8). An order or a grant that reached its `expiresAtMs` since then can still show as open until the next command or timer pass. The node runs a timer pass at least every 50 ms. The read token itself is checked at the time of the read (section 1.4).

When the outcome of a `POST` is unknown (no response, HTTP 500 or HTTP 503), the client follows the paragraph "Unknown outcome" of that route.

Each route below has a table and one example. In an example, a body that equals an example of section 2 is named instead of repeated.

### 3.2 Node and chain

#### GET /v1/health

| Item | Value |
|---|---|
| Authorisation | none |
| Request | no parameters |
| Response | `Health` |
| Errors | none beyond rule 1 |

```text
GET /v1/health
```

Response, HTTP 200, `Health`:
```json
{
  "status": "ok",
  "version": "0.1.0",
  "networkName": "niscoa-devnet",
  "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
  "headHeight": 12,
  "serverTimeMs": 1796472064000
}
```

#### GET /v1/chain/genesis

| Item | Value |
|---|---|
| Authorisation | none |
| Request | no parameters |
| Response | `NetworkInfo` |
| Errors | none beyond rule 1 |

A client calls this route first. It computes the chain id from `genesis` and compares it with `chainId` and with the chain id it saw last (PROTOCOL 8.10).

```text
GET /v1/chain/genesis
```

Response, HTTP 200: the example `NetworkInfo` of section 2.4.

#### GET /v1/chain/params

| Item | Value |
|---|---|
| Authorisation | none |
| Request | no parameters |
| Response | `ChainParams`, equal to `genesis.params` of `GET /v1/chain/genesis` |
| Errors | none beyond rule 1 |

```text
GET /v1/chain/params
```

Response, HTTP 200: the example `ChainParams` of section 2.4.

#### GET /v1/chain/head

| Item | Value |
|---|---|
| Authorisation | none |
| Request | no parameters |
| Response | `BlockSummary` of the last durable block. On a new chain it is the genesis block, height 0. |
| Errors | none beyond rule 1 |

```text
GET /v1/chain/head
```

Response, HTTP 200: the example `BlockSummary` of section 2.7.

#### GET /v1/chain/blocks

| Item | Value |
|---|---|
| Authorisation | none |
| Request | query `pageSize`, `pageToken` (section 1.5) |
| Response | `BlockPage`: durable blocks by descending height. The last page ends with the genesis block. |
| Errors | none beyond rule 1 |

```text
GET /v1/chain/blocks?pageSize=2
```

Response, HTTP 200, `BlockPage`:
```json
{
  "blocks": [
    {
      "hash": "<64 hex>",
      "header": {
        "version": 1,
        "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
        "height": 12,
        "prev": "<64 hex>",
        "txRoot": "<64 hex>",
        "txCount": 1,
        "stateRoot": "<64 hex>",
        "timeMs": 1796472063000
      }
    },
    {
      "hash": "<64 hex>",
      "header": {
        "version": 1,
        "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
        "height": 11,
        "prev": "<64 hex>",
        "txRoot": "<64 hex>",
        "txCount": 1,
        "stateRoot": "<64 hex>",
        "timeMs": 1796472061000
      }
    }
  ],
  "nextPageToken": "<opaque>"
}
```

#### GET /v1/chain/blocks/{height}

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `height`: an integer in decimal digits, under the number rules of section 1.2 |
| Response | `Block` |
| Errors | `not_found`: the height is above the head |

```text
GET /v1/chain/blocks/11
```

Response, HTTP 200: the example `Block` of section 2.7.

#### GET /v1/chain/txs/{txid}

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `txid`: 64 hex digits |
| Response | `TxRecord` |
| Errors | `not_found`: the node does not know the id |

A transaction that was pending when the node stopped is unknown afterwards. The client submits it again (PROTOCOL 8.9, step 11).

```text
GET /v1/chain/txs/<64 hex>
```

Response, HTTP 200: the example `TxRecord` of section 2.7.

### 3.3 Transactions

#### POST /v1/txs

| Item | Value |
|---|---|
| Authorisation | signature inside |
| Request | body `SignedTx` |
| Response | `TxAccepted`, with `status` `pending` |
| Errors | every reason whose row in section 1.8 names `txs` |

Checks, in this order

1. A `faucet` or `settle` payload is refused with `sender_not_allowed`.
2. The checks of PROTOCOL 8.5, and of PROTOCOL 9.5 for `link` and `unlink`, against the pending state, with the reasons and the order given there. The first of them limits `NCE(SignedTx)` to 65 536 bytes (`malformed`). The time `T` is the time of the pending block. A transaction whose `validUntilMs` is not 0 and lies before the node's clock is also `expired`.
3. For `trading_withdraw`, after the ledger checks pass: the trading balance that remains is at least the account's reservation (`reserved_by_orders`, PROTOCOL 10.8).

Effects

- The transaction joins the pending block. `GET /v1/accounts/{address}` shows its effect at once. `GET /v1/chain/txs/{txid}` shows `pending`, and `included` after the block is sealed, at most `blockIntervalMs` later.
- "Accepted" is not final. A pending transaction is lost if the node stops before the block is durable.
- A refused transaction is recorded nowhere and consumes no nonce.
- The node does not queue. A transaction whose nonce is ahead of the pending nonce is refused with `bad_nonce`.
- When a `recovery_rotate` is admitted the node revokes every grant of the account at once and cancels its orders (PROTOCOL 10.10).

Unknown outcome. Send the same `SignedTx` again. `bad_nonce` (or `already_registered` for a `register`) then means that a transaction with this nonce was admitted. `GET /v1/accounts/{address}/txs` shows which one.

```text
POST /v1/txs
Content-Type: application/json
```

Request body: the example `SignedTx` of section 2.5.

Response, HTTP 200, `TxAccepted`:
```json
{ "txid": "<64 hex>", "status": { "type": "pending" } }
```

Response when the nonce is wrong, HTTP 422, `ErrorBody`:
```json
{ "errorType": "bad_nonce", "errorMessage": "expected nonce 2, got 3" }
```

### 3.4 Accounts, faucet and links

#### GET /v1/accounts/{address}

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `address`: an `Address` |
| Response | `AccountRecord` in the pending state |
| Errors | none beyond rule 1 |

This route never answers `not_found`. An address the ledger has not seen gives a record with `keys` `null`, both nonces 0 and empty lists.

```text
GET /v1/accounts/tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha
```

Response, HTTP 200: the example `AccountRecord` of section 2.6.

#### GET /v1/accounts/{address}/txs

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `address`; query `pageSize`, `pageToken` (section 1.5) |
| Response | `TxPage` |
| Errors | none beyond rule 1 |

- The list holds every transaction whose `body.account` is the address, and every `transfer` and `faucet` transaction whose `to` is the address.
- Order: pending transactions first, the last admitted first. Then included transactions by descending height and, within a block, by descending index.
- A `settle` transaction is listed for its sender, the sequencer, only. An account reads its fills from `GET /v1/fills`.

```text
GET /v1/accounts/tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha/txs?pageSize=2
```

Response, HTTP 200, `TxPage`:
```json
{
  "txs": [
    {
      "txid": "<64 hex>",
      "tx": {
        "body": {
          "version": 1,
          "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
          "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
          "nonce": 1,
          "validUntilMs": 1796472660000,
          "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
        },
        "auth": { "type": "composite", "sig": "<9382 hex>" }
      },
      "status": { "type": "included", "height": 11, "index": 0 },
      "timeMs": 1796472061000
    },
    {
      "txid": "<64 hex>",
      "tx": {
        "body": {
          "version": 1,
          "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
          "account": "tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj",
          "nonce": 8,
          "validUntilMs": 0,
          "payload": {
            "type": "faucet",
            "to": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
            "asset": "USD",
            "amount": "10000"
          }
        },
        "auth": { "type": "composite", "sig": "<9382 hex>" }
      },
      "status": { "type": "included", "height": 10, "index": 1 },
      "timeMs": 1796472059000
    }
  ],
  "nextPageToken": "<opaque>"
}
```

#### GET /v1/accounts/{address}/sessions

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `address` |
| Response | `SessionList` |
| Errors | none beyond rule 1 |

- The list holds every grant of the account that was opened on this node and has not reached its `expiresAtMs`. Revoked grants are included, with `revoked` `true`.
- Order: descending `notBeforeMs`, then ascending `grantId`. The list is not paged.
- The response never holds a read token, a key or a budget counter.

```text
GET /v1/accounts/tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha/sessions
```

Response, HTTP 200, `SessionList`:
```json
{
  "sessions": [
    {
      "grantId": "<64 hex>",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "markets": ["NIS-USD"],
      "budgets": [
        { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
        { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
      ],
      "notBeforeMs": 1796472060000,
      "expiresAtMs": 1796475660000,
      "revoked": false
    }
  ]
}
```

#### POST /v1/faucet

| Item | Value |
|---|---|
| Authorisation | none; limited (section 1.6) |
| Request | body `FaucetRequest` |
| Response | `FaucetResult` |
| Errors | `invalid_recipient`, `faucet_limited`, `overflow` |

Checks, in this order

1. `address` is not the sequencer (`invalid_recipient`).
2. The address was not served within the last `--faucet-cooldown-ms`, and the client IP address was served fewer than 20 times in the last hour (`faucet_limited`).

Effects

- The node builds one `faucet` transaction for each asset whose `faucetAmount` is not zero, in the order of `ChainParams.assets`, signs them with the sequencer key and admits them to the pending block.
- The address does not have to be registered.
- A refused request does not count toward a limit.
- The transactions are pending like any other. The main balance in `GET /v1/accounts/{address}` shows them at once.

Unknown outcome. Read `GET /v1/accounts/{address}/txs`. A repeat that is refused with `faucet_limited` means that the address was served.

```text
POST /v1/faucet
Content-Type: application/json
```

Request body, `FaucetRequest`:
```json
{ "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha" }
```

Response, HTTP 200, `FaucetResult`:
```json
{
  "txs": [
    { "asset": "NIS", "amount": "1000", "txid": "<64 hex>" },
    { "asset": "USD", "amount": "10000", "txid": "<64 hex>" }
  ]
}
```

Response to a repeat within the cooldown, HTTP 429 with `Retry-After: 42`, `ErrorBody`:
```json
{ "errorType": "faucet_limited", "errorMessage": "this address was funded less than 60 s ago" }
```

#### GET /v1/links/{legacyId}

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `legacyId`: a `LegacyId` |
| Response | `LinkRecord`: the live link of the identity |
| Errors | `not_found`: the identity has no live link |

- A client MUST send the normalised text of PROTOCOL 9.2. The characters of a normalised identity need no percent-encoding.
- The node converts the parameter to a legacy identity with the user-text rules of PROTOCOL 9.2 before the lookup, so it also accepts the other forms listed there, such as an EVM address in EIP-55 mixed case. Text that does not convert is refused with `malformed`. The answer carries the normalised text in `legacyId`.

```text
GET /v1/links/solana:11111111111111111111111111111111
```

Response, HTTP 200: the example `LinkRecord` of section 2.6.

### 3.5 Sessions

#### POST /v1/sessions

| Item | Value |
|---|---|
| Authorisation | signatures inside: the account key signs the grant, the session key signs the open |
| Request | body `SessionOpenRequest` |
| Response | `SessionOpened` |
| Errors | `unsupported_version`, `wrong_chain`, `unknown_market`, `unknown_asset`, `invalid_key`, `grant_mismatch`, `not_registered`, `invalid_signature`, `stale_request`, `grant_not_yet_valid`, `grant_expired`, `grant_revoked`, `session_key_reused` |

- The node runs the 14 steps of PROTOCOL 10.2 in order. `malformed` also covers the field rules of the grant: `expiresAtMs` above `notBeforeMs` by at most 86 400 000, `markets` and `budgets` not empty and sorted, `limit` above zero, `perOrderMax` above zero and at most `limit`.
- Opening is idempotent. Opening a grant that is open returns the same `readToken` and the current counters, and resets nothing.
- A grant that is revoked or expired can never be opened again.
- `readToken` is returned by this route only. The client keeps it in memory.

Unknown outcome. Send the same body again while `open.issuedAtMs` is within 60 000 ms of the node's clock. After that the wallet drops the session and creates a new one.

```text
POST /v1/sessions
Content-Type: application/json
```

Request body: the example `SessionOpenRequest` of section 2.8.

Response, HTTP 200: the example `SessionOpened` of section 2.9.

#### POST /v1/sessions/revoke

| Item | Value |
|---|---|
| Authorisation | signature inside: the account key |
| Request | body `SignedGrantRevoke` |
| Response | `RevokeResult` |
| Errors | `unsupported_version`, `wrong_chain`, `not_registered`, `invalid_signature`, `stale_request`, `unknown_grant` |

- The node runs the 6 steps of PROTOCOL 10.4 in order, with the check for a repeat after step 5.
- With a `grantId` that grant is revoked. With `grantId` `null` every open grant of the account is revoked and the account's revocation floor is raised to `issuedAtMs`.
- The resting orders of a revoked grant are cancelled with the reason `grant_revoked`. Its read token stops working.
- `revoked` is the `grantId` of the request, or, when that is `null`, the id of every grant of the account that was opened on this node and has not expired. `cancelledOrders` holds the orders this request cancelled.
- A repeat is a request whose `GrantRevoke` equals one the node accepted and still keeps: it keeps each until `now_ms` is greater than its `issuedAtMs` plus 60 000 (PROTOCOL 10.4). A repeat changes nothing, not even for grants opened since the first request. It answers HTTP 200 with the `revoked` of the first answer and an empty `cancelledOrders`.
- Revoking a grant that is already revoked has no further effect.

Unknown outcome. Send the same body again. When `issuedAtMs` is too old (`stale_request`), sign a new `GrantRevoke`.

```text
POST /v1/sessions/revoke
Content-Type: application/json
```

Request body: the example `SignedGrantRevoke` of section 2.8.

Response, HTTP 200, `RevokeResult`:
```json
{ "revoked": ["<64 hex>"], "cancelledOrders": ["42"] }
```

#### GET /v1/sessions/{grantId}

| Item | Value |
|---|---|
| Authorisation | read token of this grant |
| Request | path `grantId`: 64 hex digits |
| Response | `SessionState` |
| Errors | `unauthorized`: no token, a token that no longer works, or the token of another grant |

A wallet reads `usage` here before it previews an order (section 5.3).

```text
GET /v1/sessions/<64 hex>
Authorization: Bearer <64 hex>
```

Response, HTTP 200: the example `SessionState` of section 2.9.

#### No route closes a session

There is no request by which a session key ends its own session (PROTOCOL 10.4). A client ends a session in one of two ways:

- it cancels the session's open orders with `POST /v1/orders/cancel` and drops the session key; the grant then expires by itself;
- it revokes the grant with `POST /v1/sessions/revoke`, which needs the account key.

### 3.6 Orders and fills

#### POST /v1/orders

| Item | Value |
|---|---|
| Authorisation | signature inside: the session key |
| Request | body `SignedOrder` |
| Response | `OrderPlaced` |
| Errors | `unsupported_version`, `wrong_chain`, `unknown_grant`, `grant_revoked`, `grant_expired`, `invalid_signature`, `account_mismatch`, `intent_expired`, `expiry_beyond_grant`, `duplicate_client_id`, `market_not_allowed`, `invalid_price`, `invalid_qty`, `invalid_order`, `no_budget`, `per_order_limit`, `budget_exhausted`, `insufficient_balance`, `post_only_would_cross` |

- The node runs the 19 steps of PROTOCOL 10.6 in order. The first failure refuses the order.
- An accepted order gets its `orderId` and is matched at once (PROTOCOL 10.7). HTTP 200 means accepted. `order.status` then says what happened:

| `status` | `cancelReason` | Meaning |
|---|---|---|
| `open` | `null` | the remainder rests in the book |
| `filled` | `null` | filled completely on arrival |
| `cancelled` | `ioc_remainder` | an `ioc` order; the unfilled remainder was cancelled |
| `cancelled` | `self_trade` | the next resting order belonged to the same account; the remainder was cancelled |

- `fills` holds the fills of this order on arrival, with `settled` `false`. They settle with the next block.
- An intent that reached step 10 has used its `clientId`, also when a later step refuses it. To try again the wallet signs a new intent with a new `clientId`.

Unknown outcome. Send the same `SignedOrder` again. `duplicate_client_id` then means the node saw the first request. `GET /v1/orders` shows the order when it was accepted; when no order has this `clientId`, the first request was refused.

```text
POST /v1/orders
Content-Type: application/json
```

Request body: the example `SignedOrder` of section 2.8.

Response, HTTP 200: the example `OrderPlaced` of section 2.9.

Response when the budget is too small, HTTP 422, `ErrorBody`:
```json
{ "errorType": "per_order_limit", "errorMessage": "the order spends 600 USD, the grant allows 500 per order" }
```

#### POST /v1/orders/cancel

| Item | Value |
|---|---|
| Authorisation | signature inside: the session key |
| Request | body `SignedCancel` |
| Response | `OrderCancelled` |
| Errors | `unsupported_version`, `wrong_chain`, `unknown_grant`, `grant_revoked`, `grant_expired`, `invalid_signature`, `stale_request`, `order_not_found`, `order_not_open` |

- The node runs the 9 steps of PROTOCOL 10.9 in order.
- Any open session of an account can cancel any open order of that account, whichever grant placed it.
- The response holds the order with `status` `cancelled` and `cancelReason` `requested`. Quantity that was filled before the cancel stays filled.
- After a node restart no order is open. A cancel for an order from before the restart answers `order_not_found`.

Unknown outcome. Send the same body again. `order_not_open` then means the order is closed. `GET /v1/orders/{orderId}` shows how.

```text
POST /v1/orders/cancel
Content-Type: application/json
```

Request body: the example `SignedCancel` of section 2.8.

Response, HTTP 200: the example `OrderCancelled` of section 2.9.

#### GET /v1/orders

| Item | Value |
|---|---|
| Authorisation | read token |
| Request | query `market`, `status`, `pageSize`, `pageToken` |
| Response | `OrderPage` |
| Errors | `unauthorized` |

| Parameter | Type | Rule |
|---|---|---|
| `market` | `MarketId` | optional; only orders of this market |
| `status` | `OrderStatus` | optional; only orders with this status |
| `pageSize`, `pageToken` | | section 1.5 |

- The list holds the orders of the token's account, placed under any of its grants, by descending `orderId`.
- A filter value that parses and matches nothing gives an empty list.
- Order records are kept in memory. The list holds the orders the node accepted since it started. After a restart it is empty.

```text
GET /v1/orders?market=NIS-USD&status=open
Authorization: Bearer <64 hex>
```

Response, HTTP 200, `OrderPage`:
```json
{
  "orders": [
    {
      "orderId": "42",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "grantId": "<64 hex>",
      "clientId": "000102030405060708090a0b0c0d0e0f",
      "market": "NIS-USD",
      "side": "buy",
      "price": "1.0002",
      "qty": "25",
      "filled": "10",
      "remaining": "15",
      "tif": "gtc",
      "postOnly": false,
      "status": "open",
      "cancelReason": null,
      "createdAtMs": 1796472063000,
      "updatedAtMs": 1796472063000,
      "expiresAtMs": 1796472660000
    }
  ],
  "nextPageToken": null
}
```

#### GET /v1/orders/{orderId}

| Item | Value |
|---|---|
| Authorisation | read token |
| Request | path `orderId`: an `OrderId` |
| Response | `OrderState` |
| Errors | `unauthorized`; `not_found`: the node holds no order with this id for the token's account |

```text
GET /v1/orders/42
Authorization: Bearer <64 hex>
```

Response, HTTP 200: the example `OrderState` of section 2.9.

#### GET /v1/fills

| Item | Value |
|---|---|
| Authorisation | read token |
| Request | query `market`, `pageSize`, `pageToken` |
| Response | `FillPage` |
| Errors | `unauthorized` |

| Parameter | Type | Rule |
|---|---|---|
| `market` | `MarketId` | optional; only fills of this market |
| `pageSize`, `pageToken` | | section 1.5 |

- The list holds every fill in which the token's account was maker or taker, newest first: unsettled fills, then settled fills by descending height and, within a block, in reverse match order.
- Settled fills are read from the `settle` transactions of the chain. They are the same before and after a restart. Unsettled fills are lost when the node stops.

```text
GET /v1/fills?market=NIS-USD
Authorization: Bearer <64 hex>
```

Response, HTTP 200, `FillPage`:
```json
{
  "fills": [
    {
      "market": "NIS-USD",
      "orderId": "42",
      "side": "buy",
      "liquidity": "taker",
      "price": "1.0002",
      "qty": "10",
      "quote": "10.002",
      "makerOrder": "41",
      "takerOrder": "42",
      "timeMs": 1796472063000,
      "settled": true,
      "height": 12,
      "txid": "<64 hex>"
    }
  ],
  "nextPageToken": null
}
```

### 3.7 Market data

These routes serve devnet markets only. The node holds no data of another venue.

#### GET /v1/markets

| Item | Value |
|---|---|
| Authorisation | none |
| Request | no parameters |
| Response | `MarketList`: every market of `ChainParams.markets`, sorted by `market` |
| Errors | none beyond rule 1 |

```text
GET /v1/markets
```

Response, HTTP 200, `MarketList`:
```json
{
  "markets": [
    {
      "market": "NIS-USD",
      "base": "NIS",
      "quote": "USD",
      "priceTick": "0.0001",
      "qtyStep": "0.01",
      "minQty": "0.01",
      "liquidity": "bot"
    }
  ]
}
```

#### GET /v1/markets/{market}/book

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `market`: a `MarketId`; query `depth` |
| Response | `BookSnapshotEvent` |
| Errors | `not_found`: the market is not a devnet market |

| Parameter | Type | Rule |
|---|---|---|
| `depth` | integer | optional; 1 to 4 294 967 295; the largest number of orders per side |

- Without `depth` the response holds the whole book and its `depth` is `null`. With `depth` it holds at most that many orders of each side, taken from the best price, and its `depth` repeats the parameter.
- `orders` lists the bids first, by descending price, then the asks, by ascending price. Orders of one side and price are in queue order, earliest first.
- `meta` is the devnet `BookMeta` of section 2.3.

```text
GET /v1/markets/NIS-USD/book
```

Response, HTTP 200: the first example `MarketEvent` of section 2.3.

#### GET /v1/markets/{market}/trades

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `market`; query `pageSize`, `pageToken` (section 1.5) |
| Response | `TradePage`: the trades of the market by descending `id` |
| Errors | `not_found`: the market is not a devnet market |

Trades are read from the `settle` transactions of durable blocks. The list is the same before and after a restart.

```text
GET /v1/markets/NIS-USD/trades?pageSize=2
```

Response, HTTP 200, `TradePage`:
```json
{
  "trades": [
    { "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" },
    { "id": "6", "timeMs": 1796472031000, "price": "1.0001", "qty": "0.5", "takerSide": "sell" }
  ],
  "nextPageToken": "<opaque>"
}
```

#### GET /v1/markets/{market}/candles

| Item | Value |
|---|---|
| Authorisation | none |
| Request | path `market`; query `timeframe`, `before`, `pageSize` |
| Response | `CandleList` |
| Errors | `not_found`: the market is not a devnet market |

| Parameter | Type | Rule |
|---|---|---|
| `timeframe` | `Timeframe` | required |
| `before` | integer | optional; a time in milliseconds; only candles whose `openTimeMs` is below it |
| `pageSize` | integer | optional; 1 to 1 000; default 240 |

- The response holds the `pageSize` most recent candles that pass `before`, by ascending `openTimeMs`.
- This route has no page token. To read further back, send the `openTimeMs` of the first candle of the response as `before`. An empty `candles` means that no older candle exists.
- The last candle of a response without `before` is the current one and can still change.

```text
GET /v1/markets/NIS-USD/candles?timeframe=1m&pageSize=2
```

Response, HTTP 200, `CandleList`:
```json
{
  "market": "NIS-USD",
  "timeframe": "1m",
  "candles": [
    {
      "openTimeMs": 1796472000000,
      "timeframe": "1m",
      "open": "1.0001",
      "high": "1.0001",
      "low": "1.0001",
      "close": "1.0001",
      "volume": "0.5"
    },
    {
      "openTimeMs": 1796472060000,
      "timeframe": "1m",
      "open": "1.0002",
      "high": "1.0002",
      "low": "1.0002",
      "close": "1.0002",
      "volume": "10"
    }
  ]
}
```

## 4. WebSocket

### 4.1 Connection

| Item | Rule |
|---|---|
| URL | `ws://<node>/v1/ws`, or `wss://` when the node is reached over TLS |
| Handshake | `GET /v1/ws` with a WebSocket upgrade (RFC 6455). No subprotocol and no query parameter. |
| Frames | Text frames. Each frame holds one JSON object under the rules of section 1.2. |
| State | Subscriptions and authentication belong to one connection and end with it. |
| Read token | Sent in an `auth` frame after the connection is open. It MUST NOT be put in the URL. The node ignores an `Authorization` header on the handshake. |

The node sends data only for topics the connection subscribed to. A new connection has no subscription.

### 4.2 Client frames

```ts
type Topic =
  | { topic: "book"; market: MarketId }
  | { topic: "trades"; market: MarketId }
  | { topic: "ticker"; market: MarketId }
  | { topic: "candles"; market: MarketId; timeframe: Timeframe }
  | { topic: "blocks" }
  | { topic: "account"; address: Address }
  | { topic: "orders" }
  | { topic: "fills" };

type ClientFrame =
  | ({ type: "subscribe"; id?: number | null } & Topic)
  | ({ type: "unsubscribe"; id?: number | null } & Topic)
  | { type: "auth"; id?: number | null; token: Hex }
  | { type: "ping"; id?: number | null };
```

| Frame | Does | Direct reply |
|---|---|---|
| `subscribe` | starts one topic | `subscribed`, then the snapshot of the topic; or `error` |
| `unsubscribe` | ends one topic | `unsubscribed`; or `error` |
| `auth` | presents a read token | `authenticated`; or `error` |
| `ping` | shows that the client is alive | `pong` |

- `Topic` names a topic and its key. Two subscriptions are the same when every field of their `Topic` is equal.
- `id` is chosen by the client. It is a JSON number (section 1.2) or `null`, and MAY be omitted. The node copies it into the direct reply, as `null` when it was omitted, and gives it no other meaning.
- Every client frame gets exactly one direct reply.
- A frame that is not a JSON object of one of the four types, or that has a field which does not parse, gets an `error` with `malformed`. Its `id` is the frame's `id` when that could be read, otherwise `null`.

Subscribing

- `subscribe` for a market that is not a devnet market gets `error` with `not_found`.
- `subscribe` for `orders` or `fills` on a connection that is not authenticated gets `error` with `unauthorized`.
- On an authenticated connection the node checks the token again for every `subscribe` to `orders` or `fills`, as for a private REST read (section 1.4). When the token's grant is revoked, or its `expiresAtMs` is at most the node's clock, the `subscribe` gets `error` with `unauthorized` and the node sends no snapshot. This holds even before the node has processed that expiry.
- `subscribe` for a subscription that is already active is not an error. The node sends `subscribed` and the snapshot again.
- `unsubscribe` for a subscription that is not active is not an error. The node sends `unsubscribed`.
- After the `unsubscribed` frame the node sends no further frame of that subscription.

Authentication

- `auth` with a token that works gets `authenticated`. From then on the connection reads for the account of the token's grant. The private topics show the orders and fills of that account under all its grants, as the REST routes of section 3.6 do.
- `auth` with any other token gets `error` with `unauthorized`. The state of the connection does not change.
- `auth` MAY be sent again. The new token replaces the old one. When the two tokens belong to different accounts, the node first ends the private subscriptions with one `unsubscribed` frame each, with `id` `null`.
- When the grant of the token expires or is revoked, the node sends in this order: the `order` frames of the orders that this event cancelled, if `orders` is subscribed; one `error` with `unauthorized` and `id` `null`; one `unsubscribed` with `id` `null` for each private subscription. The connection stays open and is no longer authenticated. Public subscriptions continue.

Example `ClientFrame`:
```json
{ "type": "subscribe", "id": 1, "topic": "book", "market": "NIS-USD" }
```

Example `ClientFrame`:
```json
{ "type": "subscribe", "id": 2, "topic": "candles", "market": "NIS-USD", "timeframe": "1m" }
```

Example `ClientFrame`:
```json
{ "type": "unsubscribe", "id": 3, "topic": "account", "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha" }
```

Example `ClientFrame`:
```json
{ "type": "auth", "id": 4, "token": "<64 hex>" }
```

Example `ClientFrame`:
```json
{ "type": "ping", "id": null }
```

### 4.3 Topics

| Topic | Key | Needs `auth` | Snapshot after `subscribed` | Then |
|---|---|---|---|---|
| `book` | `market` | no | `book_snapshot` with the whole book, then `status` with state `live` | `book_batch` |
| `trades` | `market` | no | `trade_snapshot`: the last 200 trades at most, oldest first | `trade` |
| `ticker` | `market` | no | `ticker` | `ticker` |
| `candles` | `market`, `timeframe` | no | `candle_snapshot`: the last 240 candles at most, oldest first | `candle` |
| `blocks` | none | no | `block` with the current head | `block` for each new head |
| `account` | `address` | no | `account` | `balance`, `account`, `tx` |
| `orders` | none; the account of the token | yes | `orders_snapshot` | `order` |
| `fills` | none; the account of the token | yes | `fills_snapshot` | `fill` |

A client needs no REST call to start a topic: the snapshot arrives right after `subscribed`, and every later frame of the topic is a change to that snapshot.

Market topics (`book`, `trades`, `ticker`, `candles`)

- The frames are `MarketEvent` objects exactly as `niscoa_types::md` writes them, with the key `seq` of section 4.5 added. The producer rules of section 2.3 apply.
- `book`. The snapshot has `depth` `null`. Its `orders` are in the order of `GET /v1/markets/{market}/book`. A `book_batch` holds the changes of at most 50 ms, in the order they happened: `remove` for an order that left the book, `set` for a new order and for an order whose quantity changed. `meta` is the devnet `BookMeta` of section 2.3: the `seq` of each batch is one above the `seq` of the batch or snapshot before it. The node's book is always current, so the node sends no `status` other than the `live` after a snapshot.
- `trades`. A trade is published when the block that carries its `settle` transaction is durable. A match shows in the `book` topic at once and in the `trades` topic at most `blockIntervalMs` later. A `trade` frame is therefore never taken back.
- `ticker`. `bid` and `ask` are the best prices of the book. The other fields follow the table of section 2.3 over published trades. The node sends a frame when a value changed, and at most one frame per market in any 1 000 ms. A frame carries the values at the time it is sent.
- `candles`. The node sends a `candle` frame for each candle of the subscribed timeframe that a published trade changed or opened. All eight timeframes are available.

`blocks`

- One `block` frame for each block that became durable, in ascending height, with no height left out.

`account`

- The snapshot is the `AccountRecord` of `GET /v1/accounts/{address}`. Any address can be subscribed, registered or not.
- `balance` is sent when `main`, `trading` or `reserved` of one asset changed. It carries the new values of that asset. A frame whose `main` and `trading` are both `"0"` means that the entry left `balances`.
- `account` is sent again, with the whole record, when `keys`, `nonce`, `recoveryNonce` or `links` changed.
- `tx` is sent when a transaction that `GET /v1/accounts/{address}/txs` lists for the address is admitted, with `status` `pending`, and again when its block is durable, with `status` `included`.
- All three show the pending state. For one admitted transaction the node sends the `balance` frames first, in the order of `balances`, then `account`, then `tx`.

`orders`

- The snapshot holds the open orders of the account by ascending `orderId`.
- An `order` frame carries the whole `OrderState` after a change. The changes that one request or one timer event makes to one order are sent as one frame. An order that is accepted and filled at once appears in one frame with `status` `filled`.

`fills`

- The snapshot holds the fills of the account that are not settled, in match order.
- A `fill` frame is sent twice for each fill: when it is matched, with `settled` `false`; and when its block is durable, with `settled` `true`, `height` and `txid`. The pair `makerOrder`, `takerOrder` identifies the fill in both.
- A fill that was sent with `settled` `false` and is not followed by its second frame before the connection ends is not final. After a reconnection the client reads `GET /v1/fills`.

### 4.4 Server frames

Every server frame is a JSON object with a `type` and a `seq`.

```ts
type WsMarketFrame = MarketEvent & { seq: U64 };

type WsSubscribed = { type: "subscribed"; seq: U64; id: number | null } & Topic;

type WsUnsubscribed = { type: "unsubscribed"; seq: U64; id: number | null } & Topic;

interface WsAuthenticated {
  type: "authenticated";
  seq: U64;
  id: number | null;
  account: Address;
  grantId: Hash32;
  expiresAtMs: number;
}

interface WsPong {
  type: "pong";
  seq: U64;
  id: number | null;
  serverTimeMs: number;
}

interface WsError {
  type: "error";
  seq: U64;
  id: number | null;
  errorType: ErrorType;
  errorMessage: string;
}

interface WsBlock {
  type: "block";
  seq: U64;
  block: BlockSummary;
}

interface WsAccount {
  type: "account";
  seq: U64;
  account: AccountRecord;
}

interface WsBalance {
  type: "balance";
  seq: U64;
  address: Address;
  balance: Balance;
}

interface WsTx {
  type: "tx";
  seq: U64;
  address: Address;
  record: TxRecord;
}

interface WsOrdersSnapshot {
  type: "orders_snapshot";
  seq: U64;
  orders: OrderState[];
}

interface WsOrder {
  type: "order";
  seq: U64;
  order: OrderState;
}

interface WsFillsSnapshot {
  type: "fills_snapshot";
  seq: U64;
  fills: AccountFill[];
}

interface WsFill {
  type: "fill";
  seq: U64;
  fill: AccountFill;
}

type ServerFrame =
  | WsMarketFrame
  | WsSubscribed
  | WsUnsubscribed
  | WsAuthenticated
  | WsPong
  | WsError
  | WsBlock
  | WsAccount
  | WsBalance
  | WsTx
  | WsOrdersSnapshot
  | WsOrder
  | WsFillsSnapshot
  | WsFill;
```

| `type` | Topic | Meaning |
|---|---|---|
| `book_snapshot`, `book_batch`, `status` | `book` | section 2.3 |
| `trade_snapshot`, `trade` | `trades` | section 2.3 |
| `ticker` | `ticker` | section 2.3 |
| `candle_snapshot`, `candle` | `candles` | section 2.3 |
| `subscribed` | any | The subscription named by the frame's `Topic` fields is active. Its snapshot follows. |
| `unsubscribed` | any | The subscription named by the frame's `Topic` fields has ended. |
| `authenticated` | none | The token works. `account`, `grantId` and `expiresAtMs` are those of its grant. |
| `pong` | none | The reply to `ping`, with the node's clock. |
| `error` | none | A client frame was refused, or the connection lost its authentication. `errorType` is one of `malformed`, `not_found`, `unauthorized`, `rate_limited`, `unavailable` and `internal`. |
| `block` | `blocks` | A durable block, without its transactions. |
| `account` | `account` | The whole record of the address. |
| `balance` | `account` | The balances of one asset of the address. |
| `tx` | `account` | A transaction of the address and its status. |
| `orders_snapshot` | `orders` | The open orders of the account. |
| `order` | `orders` | One order after a change. |
| `fills_snapshot` | `fills` | The unsettled fills of the account. |
| `fill` | `fills` | One fill, unsettled or settled. |

- A client finds the subscription of a market frame by its `type` and `market`, and for candle frames by `timeframe` (`candle.timeframe` in a `candle` frame). It finds the subscription of an `account`, `balance` or `tx` frame by the address (`account.address` in an `account` frame).
- A connection that is subscribed to several topics of one market gets each frame once.
- A client MUST ignore a frame whose `type` it does not know.

Example `ServerFrame`:
```json
{ "type": "subscribed", "seq": "1", "id": 1, "topic": "book", "market": "NIS-USD" }
```

Example `ServerFrame`:
```json
{
  "type": "book_snapshot",
  "seq": "2",
  "market": "NIS-USD",
  "meta": { "seq": "0", "venueTimeMs": 1796472001000, "recvTimeMs": null, "verified": null },
  "depth": null,
  "orders": [
    { "id": "40", "side": "buy", "price": "0.9998", "qty": "12.5" },
    { "id": "41", "side": "sell", "price": "1.0002", "qty": "10" }
  ]
}
```

Example `ServerFrame`:
```json
{ "type": "status", "seq": "3", "market": "NIS-USD", "state": "live", "reason": null }
```

Example `ServerFrame`:
```json
{
  "type": "book_batch",
  "seq": "4",
  "market": "NIS-USD",
  "meta": { "seq": "1", "venueTimeMs": 1796472063050, "recvTimeMs": null, "verified": null },
  "deltas": [
    { "type": "remove", "id": "41", "side": "sell" },
    { "type": "set", "id": "42", "side": "buy", "price": "1.0002", "qty": "15" }
  ]
}
```

Example `ServerFrame`:
```json
{
  "type": "trade",
  "seq": "5",
  "market": "NIS-USD",
  "trade": { "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" }
}
```

Example `ServerFrame`:
```json
{ "type": "unsubscribed", "seq": "6", "id": 3, "topic": "account", "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha" }
```

Example `ServerFrame`:
```json
{
  "type": "authenticated",
  "seq": "7",
  "id": 4,
  "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "grantId": "<64 hex>",
  "expiresAtMs": 1796475660000
}
```

Example `ServerFrame`:
```json
{ "type": "pong", "seq": "8", "id": null, "serverTimeMs": 1796472090000 }
```

Example `ServerFrame`:
```json
{ "type": "error", "seq": "9", "id": 5, "errorType": "unauthorized", "errorMessage": "the orders topic needs a read token" }
```

Example `ServerFrame`:
```json
{
  "type": "block",
  "seq": "10",
  "block": {
    "hash": "<64 hex>",
    "header": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "height": 12,
      "prev": "<64 hex>",
      "txRoot": "<64 hex>",
      "txCount": 1,
      "stateRoot": "<64 hex>",
      "timeMs": 1796472063000
    }
  }
}
```

Example `ServerFrame`:
```json
{
  "type": "account",
  "seq": "11",
  "account": {
    "address": "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459",
    "keys": null,
    "nonce": 0,
    "recoveryNonce": 0,
    "balances": [{ "asset": "NIS", "main": "12.5", "trading": "0", "reserved": "0" }],
    "links": []
  }
}
```

Example `ServerFrame`:
```json
{
  "type": "balance",
  "seq": "12",
  "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "balance": { "asset": "USD", "main": "9000", "trading": "989.998", "reserved": "15.003" }
}
```

Example `ServerFrame`:
```json
{
  "type": "tx",
  "seq": "13",
  "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "record": {
    "txid": "<64 hex>",
    "tx": {
      "body": {
        "version": 1,
        "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
        "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
        "nonce": 1,
        "validUntilMs": 1796472660000,
        "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
      },
      "auth": { "type": "composite", "sig": "<9382 hex>" }
    },
    "status": { "type": "pending" },
    "timeMs": 1796472061000
  }
}
```

Example `ServerFrame`:
```json
{ "type": "orders_snapshot", "seq": "14", "orders": [] }
```

Example `ServerFrame`:
```json
{
  "type": "order",
  "seq": "15",
  "order": {
    "orderId": "42",
    "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
    "grantId": "<64 hex>",
    "clientId": "000102030405060708090a0b0c0d0e0f",
    "market": "NIS-USD",
    "side": "buy",
    "price": "1.0002",
    "qty": "25",
    "filled": "10",
    "remaining": "15",
    "tif": "gtc",
    "postOnly": false,
    "status": "open",
    "cancelReason": null,
    "createdAtMs": 1796472063000,
    "updatedAtMs": 1796472063000,
    "expiresAtMs": 1796472660000
  }
}
```

Example `ServerFrame`:
```json
{ "type": "fills_snapshot", "seq": "16", "fills": [] }
```

Example `ServerFrame`:
```json
{
  "type": "fill",
  "seq": "17",
  "fill": {
    "market": "NIS-USD",
    "orderId": "42",
    "side": "buy",
    "liquidity": "taker",
    "price": "1.0002",
    "qty": "10",
    "quote": "10.002",
    "makerOrder": "41",
    "takerOrder": "42",
    "timeMs": 1796472063000,
    "settled": false,
    "height": null,
    "txid": null
  }
}
```

### 4.5 Sequence numbers and gaps

- `seq` counts the server frames of one connection. The first frame has `seq` `"1"`. Each later frame has the `seq` of the frame before it plus one. Every frame counts, replies and errors included.
- `seq` is a decimal string of digits (section 1.2). It is not `BookMeta.seq`, which sits inside `meta` and numbers the `book_batch` events of one market (section 2.3).
- A client MUST check every frame. When a `seq` is not the previous one plus one, the client has lost data. It MUST close the connection, open a new one and subscribe again. Every topic then starts with a new snapshot.
- The node never sends a frame again and has no request for missed frames.
- The node MUST NOT drop a frame and go on. When it cannot deliver in order it closes the connection (section 4.7).
- After a reconnection a client replaces what it held for each topic with the new snapshot. For `fills` it also reads `GET /v1/fills`, because the snapshot holds unsettled fills only.

### 4.6 Heartbeat

- A client MUST send a frame at least every 30 000 ms. When it has nothing else to send it sends `ping`.
- The node closes a connection from which no client frame arrived for 60 000 ms.
- The node answers every `ping` with `pong`. A client that gets no `pong` within 10 000 ms MAY treat the connection as lost and reconnect.
- WebSocket control frames (RFC 6455 ping and pong) are answered as the RFC requires. They do not count as client frames for the 60 000 ms rule.
- `pong.serverTimeMs` lets a client estimate the offset of its clock. Signed requests carry `issuedAtMs` within 60 000 ms of the node's clock.

### 4.7 Limits and closing

| Limit | Value | When it is exceeded |
|---|---|---|
| active subscriptions of one connection | 64 | the `subscribe` gets `error` with `rate_limited` |
| size of one client frame | 4 096 bytes | the node closes the connection with code 1009 |
| client frames of one connection | 20 per second, burst of 40 | the frame is not processed; it gets `error` with `rate_limited` |
| frames waiting to be sent to one connection | chosen by the node | the node closes the connection with code 4001 |

Close codes the node uses

| Code | Meaning |
|---|---|
| 1001 | The node is stopping. |
| 1003 | The client sent a binary frame. |
| 1009 | The client sent a frame above the size limit. |
| 4001 | The connection could not keep up with its subscriptions. |
| 4002 | No client frame arrived for 60 000 ms. |

- After any close a client MAY reconnect. It MUST wait at least 1 000 ms between two connection attempts.
- A new connection starts with no subscription and no authentication. The client subscribes and sends `auth` again.
- When the node restarts, every connection ends. Section 3.6 says what else a restart changes for orders and fills.

## 5. The wasm package

### 5.1 Rules

`niscoa-wasm` is one WebAssembly package with two groups of exports. The web application loads it twice.

| Group | Instance | Holds | Sections |
|---|---|---|---|
| wallet | in the wallet worker | phrase entropy, account keys, recovery keys, session keys | 5.2 to 5.4 |
| terminal | on the page | feed session, books, paper account, view model; never a key | 5.5 and 5.6 |

- The page MUST NOT call a wallet export. It reaches the wallet through the messages of section 5.4. The worker MUST NOT call a terminal export.
- Values cross the boundary as plain JavaScript objects with exactly the JSON shapes of this document. An absent optional value is `null`. Order ids, trade ids and sequence numbers are strings.
- A time or a duration is a JavaScript number. An export refuses a number that is negative, fractional or above 2^53 - 1 with `invalid_request`.
- An argument that does not have its documented shape is refused with `invalid_request`. The exceptions are a keystore (`invalid_keystore`) and a phrase (`invalid_phrase`).
- An export that fails throws a plain object of type `ErrorBody` (section 1.8). It is not an `Error` instance. Section 5.7 lists the error types.
- No export takes or returns a key. No export signs bytes chosen by the caller. The phrase leaves the wallet through `revealPhrase` only.
- No export does I/O. The caller owns every socket and every timer and passes the current time as `nowMs`.

### 5.2 Wallet types

```ts
interface KeystoreFile {
  v: 1;
  address: Address;
  createdAtMs: number;
  keystoreHex: Hex;
}

interface KeyCheck {
  matches: boolean;
  accountGeneration: number;
  recoveryGeneration: number;
}

interface TxParams {
  nonce: number;
  nowMs: number;
  ttlMs: number;
}

interface GrantRequest {
  markets: MarketId[];
  budgets: Budget[];
  ttlMs: number;
}

interface OrderRequest {
  market: MarketId;
  side: Side;
  price: Price;
  qty: Qty;
  tif: Tif;
  postOnly: boolean;
  ttlMs: number;
}

interface LinkDraft {
  scheme: LegacyScheme;
  legacyId: LegacyId;
  origin: string;
  nonce: Hex;
  issuedAtMs: number;
  expiresAtMs: number;
  statement: string;
}

interface DemoLink {
  tx: SignedTx;
  legacyId: LegacyId;
  statement: string;
  label: string;
}
```

`KeystoreFile`: the encrypted wallet as it is stored in the browser and as the CLI writes it to a file. `keystoreHex` is the 121 bytes of PROTOCOL 6.4 as 242 hex digits. `address` is the generation-0 address in the clear, so that a locked wallet can show it. `createdAtMs` is the time the file was written. The object holds no plaintext secret.

Example `KeystoreFile`:
```json
{
  "v": 1,
  "address": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
  "createdAtMs": 1796472000000,
  "keystoreHex": "<242 hex>"
}
```

`KeyCheck`: the result of comparing the wallet's keys with an account record (PROTOCOL 6.2). The generations are those of the record, 0 and 0 for an unregistered account. `matches` `false` means that this phrase does not control the account at its current generation.

Example `KeyCheck`:
```json
{ "matches": true, "accountGeneration": 0, "recoveryGeneration": 0 }
```

`TxParams`: what the wallet needs to build a `TxBody`. `nonce` is the account nonce, or the recovery nonce for `signRecoveryRotate`. The wallet sets `validUntilMs` to `nowMs + ttlMs`. `ttlMs` is from 1 to 600 000.

Example `TxParams`:
```json
{ "nonce": 2, "nowMs": 1796472060000, "ttlMs": 600000 }
```

`GrantRequest`: the allow-list of a new session. The wallet sorts `markets` and `budgets`, sets `notBeforeMs` to `nowMs` and `expiresAtMs` to `nowMs + ttlMs`. `ttlMs` is from 1 to 86 400 000. Both lists are not empty and hold no duplicate.

Example `GrantRequest`:
```json
{
  "markets": ["NIS-USD"],
  "budgets": [
    { "asset": "NIS", "limit": "1000", "perOrderMax": "100" },
    { "asset": "USD", "limit": "5000", "perOrderMax": "500" }
  ],
  "ttlMs": 3600000
}
```

`OrderRequest`: an order before it is signed. The wallet adds the chain id, the account, the grant id and a random `clientId`, and sets `expiresAtMs` to the smaller of `nowMs + ttlMs` and the grant's `expiresAtMs`. `ttlMs` is at least 1.

Example `OrderRequest`:
```json
{ "market": "NIS-USD", "side": "buy", "price": "1.0002", "qty": "25", "tif": "gtc", "postOnly": false, "ttlMs": 600000 }
```

`LinkDraft`: the fields of a link without the legacy signature, and the statement to sign. `statement` is the text of PROTOCOL 9.3, rendered for the wallet's address and the current chain. Lines are joined by a line feed. The legacy wallet signs exactly these bytes.

Example `LinkDraft`:
```json
{
  "scheme": "solana_raw",
  "legacyId": "solana:11111111111111111111111111111111",
  "origin": "http://localhost:8787",
  "nonce": "000102030405060708090a0b0c0d0e0f",
  "issuedAtMs": 1796472000000,
  "expiresAtMs": 1796472600000,
  "statement": "Niscoa wallet link v1\nOrigin: http://localhost:8787\nLegacy account: solana:11111111111111111111111111111111\nNiscoa address: tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha\nNiscoa network: niscoa-devnet\nNiscoa chain id: 0000000000000000000000000000000000000000000000000000000000000000\nNonce: 000102030405060708090a0b0c0d0e0f\nIssued: 2026-12-05T12:00:00Z\nExpires: 2026-12-05T12:10:00Z\nSigning lets the Niscoa address above claim this account on Niscoa and reveals this account's public key. Sign only if you created that address."
}
```

`DemoLink`: a signed `link` transaction made with a throwaway legacy key, for trying the flow without a wallet. `label` is always the text `demo wallet: generated here, holds nothing`. An interface MUST show it.

Example `DemoLink`:
```json
{
  "tx": {
    "body": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "nonce": 2,
      "validUntilMs": 1796472660000,
      "payload": {
        "type": "link",
        "scheme": "eip191",
        "legacyId": "eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
        "origin": "http://localhost:8787",
        "nonce": "000102030405060708090a0b0c0d0e0f",
        "issuedAtMs": 1796472060000,
        "expiresAtMs": 1796472660000,
        "legacySig": "<130 hex>"
      }
    },
    "auth": { "type": "composite", "sig": "<9382 hex>" }
  },
  "legacyId": "eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
  "statement": "<statement>",
  "label": "demo wallet: generated here, holds nothing"
}
```

### 5.3 Wallet exports

```ts
declare class Wallet {
  static create(password: string, nowMs: number): Wallet;
  static restore(phrase: string, password: string, accountIndex: number, nowMs: number): Wallet;
  static unlock(keystore: KeystoreFile, password: string): Wallet;

  address(): Address;
  keystore(): KeystoreFile;
  revealPhrase(password: string): string;

  setNetwork(info: NetworkInfo): Hash32;
  setAccountRecord(record: AccountRecord | null): KeyCheck;

  signRegister(tx: TxParams): SignedTx;
  signTransfer(tx: TxParams, to: Address, asset: AssetId, amount: Amount, memo: string): SignedTx;
  signTradingDeposit(tx: TxParams, asset: AssetId, amount: Amount): SignedTx;
  signTradingWithdraw(tx: TxParams, asset: AssetId, amount: Amount): SignedTx;
  signRecoveryRotate(tx: TxParams): SignedTx;

  linkDraft(scheme: LegacyScheme, legacyId: LegacyId, origin: string, nowMs: number, validityMs: number): LinkDraft;
  signLink(tx: TxParams, draft: LinkDraft, signature: string): SignedTx;
  demoLink(tx: TxParams, scheme: LegacyScheme, origin: string, nowMs: number): DemoLink;
  signUnlink(tx: TxParams, legacyId: LegacyId): SignedTx;

  newSession(request: GrantRequest, nowMs: number): SessionOpenRequest;
  sessions(): SessionInfo[];
  previewOrder(grantId: Hash32, order: OrderRequest, usage: BudgetUsage[], nowMs: number): Decision;
  signOrder(grantId: Hash32, order: OrderRequest, nowMs: number): SignedOrder;
  signCancel(grantId: Hash32, orderId: OrderId, nowMs: number): SignedCancel;
  signGrantRevoke(grantId: Hash32 | null, nowMs: number): SignedGrantRevoke;
  dropSession(grantId: Hash32): void;

  lock(): void;
}

declare function legacyIdFromText(text: string): LegacyId;
declare function chainIdOf(genesis: GenesisConfig): Hash32;
```

State of a `Wallet`

| State | Set by | Cleared by |
|---|---|---|
| network | `setNetwork` | never; a later `setNetwork` replaces it |
| account record | `setAccountRecord`, when it returns a result: the record it was given, or `null` | `setNetwork` with another chain id; a later `setAccountRecord` that returns a result replaces it |
| key check | `setAccountRecord`, when it returns `matches` `true` | `setNetwork` with another chain id; `setAccountRecord` with `matches` `false` |
| sessions | `newSession` | `dropSession`; `setNetwork` with another chain id; `lock` |

Preconditions. The column "Needs" of the table below uses these words.

| Word | Meaning | Error when it does not hold |
|---|---|---|
| network | `setNetwork` succeeded | `invalid_request` |
| key check | `setAccountRecord` returned `matches` `true` for the current chain | `key_mismatch` |
| unregistered | the account record state holds `null` or a record with `keys` `null`: the last `setAccountRecord` for the current chain was given one of these | `key_mismatch` when no `setAccountRecord` returned for the current chain; `already_registered` when the record has keys |
| session | the wallet holds a session with this `grantId` | `unknown_session` |

| Export | Needs | Does |
|---|---|---|
| `Wallet.create` | | Draws 32 fresh bytes, makes a 24-word phrase from them and uses account index 0. Seals the keystore with the browser parameters of PROTOCOL 6.4 and `createdAtMs = nowMs`. The phrase is not returned; `revealPhrase` shows it. |
| `Wallet.restore` | | Takes 24 English BIP-39 words with a valid checksum. White space and letter case are normalised. Any other text is `invalid_phrase`. The phrase of another wallet passes this check too, so the page that calls `restore` shows the notice of PROTOCOL 6.1. `accountIndex` is from 0 to 4 294 967 295. Seals a new keystore. |
| `Wallet.unlock` | | Opens a keystore with the browser reader limits of PROTOCOL 6.4. A file whose `address` is not the address of the keys it holds is `invalid_keystore`. |
| `address` | | Returns the generation-0 address. |
| `keystore` | | Returns the `KeystoreFile` to store. |
| `revealPhrase` | | Opens the keystore again with `password` and returns the 24 words in lower case, separated by single spaces. A wrong password is `wrong_password`. |
| `setNetwork` | | Checks `info.genesis` against every rule of PROTOCOL 8.1 and 8.2, computes the chain id and compares it with `info.chainId`. A difference is `wrong_chain`. Returns the chain id. When it differs from the chain id of the network set before, the sessions are dropped and the account record and the key check are cleared. |
| `setAccountRecord` | network | Derives the keys at the generations of the record and compares them with `record.keys` (PROTOCOL 6.2). `null`, or a record with `keys` `null`, means unregistered: the wallet uses generations 0 and 0 and the result has `matches` `true`. A record of another address is `invalid_request`. A mismatch is not an error: the result has `matches` `false`. |
| `signRegister` | network, unregistered | Signs a `register` with the generation-0 key and commitment. |
| `signTransfer` | network, key check | Signs a `transfer`. |
| `signTradingDeposit` | network, key check | Signs a `trading_deposit`. |
| `signTradingWithdraw` | network, key check | Signs a `trading_withdraw`. |
| `signRecoveryRotate` | network, key check | Derives the next generation of the account key and of the recovery key, and signs a `recovery_rotate` with the recovery key in force. `newRecoveryCommit` is always present. `tx.nonce` is the recovery nonce. A recovery signature takes much longer than the other signatures; ARCHITECTURE 3.9 gives about 1 s. Before the page calls this export it MUST tell the user that the rotation holds on this chain only and that an account whose key leaked has to move to a new phrase (PROTOCOL 8.10). |
| `linkDraft` | network | Makes a draft for the legacy identity: `issuedAtMs` is `nowMs` rounded down to a whole second, `expiresAtMs` is `issuedAtMs + validityMs`, `nonce` is 16 fresh bytes. `validityMs` is a multiple of 1 000 from 1 000 to 86 400 000. `legacyId` is the normalised text. |
| `signLink` | network, key check | Renders the statement again from the fields of `draft`; `draft.statement` is not trusted. Decodes `signature` (below), normalises it and checks it under PROTOCOL 9.4. A signature that fails is `invalid_legacy_signature`. Then signs the `link`. |
| `demoLink` | network, key check | Creates a throwaway legacy key for `scheme`, makes a draft that is valid for 600 000 ms, signs the statement with the throwaway key, signs the `link` and drops the throwaway key. |
| `signUnlink` | network, key check | Signs an `unlink`. |
| `newSession` | network, key check | Creates a session key, builds and signs the grant, and signs a `SessionOpen` with `issuedAtMs = nowMs`. The session key stays in the wallet. The session exists in the wallet whether or not the node accepts the request. |
| `sessions` | | Returns the sessions the wallet holds, in the order they were created. The wallet does not remove an expired session by itself. |
| `previewOrder` | network, session | Builds the intent as `signOrder` would and runs steps 2, 5, 7, 8, 9 and 11 to 17 of PROTOCOL 10.6 in that order against the grant, the chain parameters, `usage` and `nowMs`. `usage` is `SessionState.usage` from the node; an asset it does not list counts as not charged. Signs nothing. |
| `signOrder` | network, session | Signs an `OrderIntent` with the session key. It does not run the preview. |
| `signCancel` | network, session | Signs a `CancelIntent` with `issuedAtMs = nowMs`. |
| `signGrantRevoke` | network, key check | Signs a `GrantRevoke` with the account key and `issuedAtMs = nowMs`. `null` revokes every grant. It does not drop a session. |
| `dropSession` | | Erases the session key of that grant. A `grantId` the wallet does not hold is not an error. |
| `lock` | | Erases every key and the entropy. Every later call on the object fails with `invalid_request`. |
| `legacyIdFromText` | | Converts an address a user typed to the normalised text of PROTOCOL 9.2. Text that is not a supported legacy address is `invalid_request`; the message says when the address is of a kind that cannot be linked. |
| `chainIdOf` | | Checks a `GenesisConfig` as `setNetwork` does and returns its chain id. No key is involved. |

Rules

- A `sign*` export for a transaction refuses a `ttlMs` outside 1 to 600 000 with `invalid_request`.
- A value that the canonical encoding cannot hold is refused with `malformed`: a memo above 256 UTF-8 bytes, a price that is not positive, a quantity of zero, `"fok"`.
- The wallet does not check balances, nonces or any other ledger state. The node does.
- After a `recovery_rotate` is included, the page reads the account record again and calls `setAccountRecord`. Until then the wallet signs with the key that was replaced, and the node refuses those signatures with `invalid_signature`.
- Every signature is verified by the wallet before it is returned. A signature that does not verify is not returned; the error is `internal`.

Text form of a legacy signature (`signLink`)

| Scheme | `signature` |
|---|---|
| `eip191` | 130 hex digits, with or without the prefix `0x`, in either letter case: `r`, `s`, `v`. The wallet turns `v` 0 or 1 into 27 or 28 and a high `s` into the low `s` (PROTOCOL 9.4). |
| `bip322_simple` | The base64 text a Bitcoin signer returns, with or without the BIP-322 variant prefix `smp` (PROTOCOL 9.4). |
| `solana_raw` | The 64 signature bytes in base58 with the Bitcoin alphabet. |

Text that does not decode is `invalid_request`.

### 5.4 Wallet worker protocol

The page and the wallet worker exchange messages with `postMessage`. Every message is one plain object.

```ts
interface WalletMethods {
  create: { params: [password: string, nowMs: number]; result: null };
  restore: { params: [phrase: string, password: string, accountIndex: number, nowMs: number]; result: null };
  unlock: { params: [keystore: KeystoreFile, password: string]; result: null };
  address: { params: []; result: Address };
  keystore: { params: []; result: KeystoreFile };
  revealPhrase: { params: [password: string]; result: string };
  setNetwork: { params: [info: NetworkInfo]; result: Hash32 };
  setAccountRecord: { params: [record: AccountRecord | null]; result: KeyCheck };
  signRegister: { params: [tx: TxParams]; result: SignedTx };
  signTransfer: { params: [tx: TxParams, to: Address, asset: AssetId, amount: Amount, memo: string]; result: SignedTx };
  signTradingDeposit: { params: [tx: TxParams, asset: AssetId, amount: Amount]; result: SignedTx };
  signTradingWithdraw: { params: [tx: TxParams, asset: AssetId, amount: Amount]; result: SignedTx };
  signRecoveryRotate: { params: [tx: TxParams]; result: SignedTx };
  linkDraft: {
    params: [scheme: LegacyScheme, legacyId: LegacyId, origin: string, nowMs: number, validityMs: number];
    result: LinkDraft;
  };
  signLink: { params: [tx: TxParams, draft: LinkDraft, signature: string]; result: SignedTx };
  demoLink: { params: [tx: TxParams, scheme: LegacyScheme, origin: string, nowMs: number]; result: DemoLink };
  signUnlink: { params: [tx: TxParams, legacyId: LegacyId]; result: SignedTx };
  newSession: { params: [request: GrantRequest, nowMs: number]; result: SessionOpenRequest };
  sessions: { params: []; result: SessionInfo[] };
  previewOrder: {
    params: [grantId: Hash32, order: OrderRequest, usage: BudgetUsage[], nowMs: number];
    result: Decision;
  };
  signOrder: { params: [grantId: Hash32, order: OrderRequest, nowMs: number]; result: SignedOrder };
  signCancel: { params: [grantId: Hash32, orderId: OrderId, nowMs: number]; result: SignedCancel };
  signGrantRevoke: { params: [grantId: Hash32 | null, nowMs: number]; result: SignedGrantRevoke };
  dropSession: { params: [grantId: Hash32]; result: null };
  lock: { params: []; result: null };
  legacyIdFromText: { params: [text: string]; result: LegacyId };
  chainIdOf: { params: [genesis: GenesisConfig]; result: Hash32 };
}

type WalletMethod = keyof WalletMethods;

type WalletRequest = {
  [M in WalletMethod]: { id: number; method: M; params: WalletMethods[M]["params"] };
}[WalletMethod];

type WalletResponse =
  | { id: number; ok: true; result: WalletMethods[WalletMethod]["result"] }
  | { id: number; ok: false; error: ErrorBody };
```

| Direction | Message | Rule |
|---|---|---|
| page to worker | `WalletRequest` | `id` is a number the page chooses, unique among its open requests. `method` is the name of a wallet export without `Wallet.`. `params` is its argument list, in order. |
| worker to page | `WalletResponse` | Exactly one for each request, with the same `id`. With `ok` `true`, `result` is what the export returned, or `null` for an export that returns a `Wallet` or nothing. With `ok` `false`, `error` is what the export threw. |

Rules

1. `WalletMethods` lists every request. Each entry is the export of section 5.3 with the same name, with the same arguments and the same rules.
2. The worker handles one request at a time, in the order of arrival. A slow request (an unlock, a recovery signature) delays the requests behind it and does not block the page.
3. The worker holds at most one `Wallet`. `create`, `restore` and `unlock` replace it and erase the one before. `lock` erases it. After `lock` the page terminates the worker.
4. A method that needs a `Wallet` fails with `invalid_request` while the worker holds none. `create`, `restore`, `unlock`, `legacyIdFromText` and `chainIdOf` need none.
5. An unknown `method`, or `params` that is not an array of the right length, is answered with `invalid_request`. A message without a numeric `id` is ignored.
6. A request that arrives while the worker is still loading the package waits. When the package cannot be loaded, every request is answered with `internal`.
7. The worker sends no message that is not a `WalletResponse`. It opens no network connection: the page talks to the node and hands the results in.
8. A page reload ends the worker. Every session key is gone and trading needs a new grant. Session keys are never exported.

Secret material in messages. This table is complete.

| Secret | Direction | Message |
|---|---|---|
| the password | page to worker | `params` of `create`, `restore`, `unlock` and `revealPhrase` |
| a phrase that is being restored | page to worker | `params` of `restore` |
| the phrase, to display | worker to page | `result` of `revealPhrase`, and of no other method |

- No other message holds a secret. `keystore` returns the encrypted file. `newSession` returns a public key and signatures. No message holds an account key, a recovery key, a session key or the entropy.
- The page shows the phrase of a new account by calling `revealPhrase` after `create`.
- Passwords and phrases are JavaScript strings and cannot be erased. The page keeps no reference to them after the call, and never writes a phrase to storage, to the clipboard or to a log.

Example `WalletRequest`:
```json
{ "id": 7, "method": "signTradingDeposit", "params": [{ "nonce": 1, "nowMs": 1796472060000, "ttlMs": 600000 }, "USD", "1000"] }
```

Example `WalletResponse`:
```json
{
  "id": 7,
  "ok": true,
  "result": {
    "body": {
      "version": 1,
      "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
      "account": "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
      "nonce": 1,
      "validUntilMs": 1796472660000,
      "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
    },
    "auth": { "type": "composite", "sig": "<9382 hex>" }
  }
}
```

Example `WalletResponse`:
```json
{ "id": 8, "ok": false, "error": { "errorType": "key_mismatch", "errorMessage": "this phrase does not control the account at its current generation" } }
```

### 5.5 Terminal types

Paper account types (`niscoa-paper`)

```ts
interface PaperConfig {
  quote: AssetId;
  startingCash: Amount;
  makerFeeBps: number;
  takerFeeBps: number;
}

interface PaperOrderRequest {
  market: MarketId;
  side: Side;
  kind: OrderKind;
  qty: Qty;
  tif: Tif;
  postOnly: boolean;
}

interface QueuePosition {
  ordersAhead: number;
  qtyAhead: Amount;
}

interface PaperOrder {
  id: OrderId;
  request: PaperOrderRequest;
  price: Price | null;
  filled: Qty;
  remaining: Qty;
  status: OrderStatus;
  estimated: boolean;
  queue: QueuePosition | null;
  createdAtMs: number;
}

interface PaperFill {
  orderId: OrderId;
  market: MarketId;
  side: Side;
  price: Price;
  qty: Qty;
  fee: Amount;
  liquidity: Liquidity;
  tradeThrough: boolean;
  estimated: boolean;
  timeMs: number;
}

type PaperCancelReason = "requested" | "ioc_remainder" | "insufficient_visible_depth" | "market_closed" | "restored";

type PaperEvent =
  | { type: "accepted"; order: PaperOrder }
  | { type: "filled"; fill: PaperFill; order: PaperOrder }
  | { type: "cancelled"; order: PaperOrder; reason: PaperCancelReason }
  | { type: "estimated_changed"; orderId: OrderId; estimated: boolean };

interface Position {
  market: MarketId;
  qty: Qty;
  avgCost: Price;
  realizedPnl: Notional;
  fees: Amount;
}

interface PaperStats {
  ordersPlaced: number;
  fills: number;
  volumeQuote: Amount;
  feesPaid: Amount;
  realizedPnl: Notional;
  closingFills: number;
  winningFills: number;
  maxDrawdown: Amount;
}

interface EquityPoint {
  timeMs: number;
  equity: Amount;
}

interface JournalEntry {
  seq: U64;
  timeMs: number;
  event: PaperEvent;
}

interface PaperSnapshot {
  version: 1;
  config: PaperConfig;
  cash: Amount;
  positions: Position[];
  orders: PaperOrder[];
  nextOrderId: OrderId;
  journal: JournalEntry[];
  journalDropped: number;
  equityCurve: EquityPoint[];
  equityCurveDropped: number;
  stats: PaperStats;
}
```

Everything in a paper account is simulated. An interface MUST label every paper order, fill, position and profit figure as simulated.

`PaperConfig`: the settings of a paper account. The fees are in hundredths of a percent of the quote amount of a fill. They are settings, not the fee schedule of a venue. The defaults are quote `USD`, starting cash 100 000, maker 10, taker 20. `makerFeeBps` and `takerFeeBps` are at most 10 000, the whole quote amount of a fill, and a larger value is refused when it is read. A new account takes a `startingCash` above `i128::MAX` raw units as `i128::MAX` raw units, and `restorePaper` refuses a snapshot with such a value (ARCHITECTURE 3.7).

Example `PaperConfig`:
```json
{ "quote": "USD", "startingCash": "100000", "makerFeeBps": 10, "takerFeeBps": 20 }
```

`PaperOrderRequest`: a paper order as the user places it. A market order has `kind` `"market"` and is treated as `ioc`.

Example `PaperOrderRequest`:
```json
{ "market": "BTC-USD", "side": "buy", "kind": { "limit": "43782.5" }, "qty": "0.01", "tif": "gtc", "postOnly": false }
```

`QueuePosition`: what the model counts ahead of a resting paper order at its price: the number of venue orders and their total quantity.

Example `QueuePosition`:
```json
{ "ordersAhead": 3, "qtyAhead": "1.25" }
```

`PaperOrder`: one paper order.

| Field | Meaning |
|---|---|
| `id` | Counts from 1 within the account. Never reused, across a restore included. |
| `request` | The request as it was placed. |
| `price` | The limit price after rounding to the venue's precision, toward the passive side. `null` for a market order. |
| `filled`, `remaining` | They add up to `request.qty`. |
| `status` | `open`, `filled` or `cancelled`. |
| `estimated` | `true` while the order rests outside the part of the book the feed delivers. Its queue is then not tracked and only a trade through its price fills it. Also `true` while an order placed when the market was not `live` waits for a usable book. Nothing fills such an order until it joins the book (ARCHITECTURE 3.7, fill rule 10). |
| `queue` | The queue position while the order is open and `estimated` is `false`. Otherwise `null`. |
| `createdAtMs` | The `nowMs` of the call that placed it. |

Example `PaperOrder`:
```json
{
  "id": "3",
  "request": { "market": "BTC-USD", "side": "buy", "kind": { "limit": "43782.5" }, "qty": "0.01", "tif": "gtc", "postOnly": false },
  "price": "43782",
  "filled": "0",
  "remaining": "0.01",
  "status": "open",
  "estimated": false,
  "queue": { "ordersAhead": 3, "qtyAhead": "1.25" },
  "createdAtMs": 1796472100000
}
```

`PaperFill`: one simulated fill. `fee` is in the quote asset. `tradeThrough` is `true` when a trade beyond the order's price filled it. `estimated` is the order's `estimated` flag at the time of the fill. `timeMs` is the `nowMs` of the call that produced it.

Example `PaperFill`:
```json
{
  "orderId": "3",
  "market": "BTC-USD",
  "side": "buy",
  "price": "43782",
  "qty": "0.01",
  "fee": "0.43782",
  "liquidity": "maker",
  "tradeThrough": false,
  "estimated": false,
  "timeMs": 1796472130000
}
```

`PaperCancelReason`: why a paper order was cancelled.

| Value | Meaning |
|---|---|
| `requested` | the user cancelled it |
| `ioc_remainder` | the unfilled remainder of an `ioc` limit order |
| `insufficient_visible_depth` | the part of a market order that the visible book could not fill |
| `market_closed` | the market's `FeedState` became `closed` |
| `restored` | the order was open in a snapshot that was restored |

Example `PaperCancelReason`:
```json
"ioc_remainder"
```

`PaperEvent`: something that happened to a paper order. `accepted` carries the new order. `filled` carries the fill and the order after it. `cancelled` carries the order after the cancel and the reason. `estimated_changed` says that the order entered or left the visible part of the book, or stopped waiting for a usable book.

Example `PaperEvent`:
```json
{
  "type": "accepted",
  "order": {
    "id": "3",
    "request": { "market": "BTC-USD", "side": "buy", "kind": { "limit": "43782.5" }, "qty": "0.01", "tif": "gtc", "postOnly": false },
    "price": "43782",
    "filled": "0",
    "remaining": "0.01",
    "status": "open",
    "estimated": false,
    "queue": { "ordersAhead": 3, "qtyAhead": "1.25" },
    "createdAtMs": 1796472100000
  }
}
```

Example `PaperEvent`:
```json
{
  "type": "filled",
  "fill": {
    "orderId": "3",
    "market": "BTC-USD",
    "side": "buy",
    "price": "43782",
    "qty": "0.01",
    "fee": "0.43782",
    "liquidity": "maker",
    "tradeThrough": false,
    "estimated": false,
    "timeMs": 1796472130000
  },
  "order": {
    "id": "3",
    "request": { "market": "BTC-USD", "side": "buy", "kind": { "limit": "43782.5" }, "qty": "0.01", "tif": "gtc", "postOnly": false },
    "price": "43782",
    "filled": "0.01",
    "remaining": "0",
    "status": "filled",
    "estimated": false,
    "queue": null,
    "createdAtMs": 1796472100000
  }
}
```

Example `PaperEvent`:
```json
{
  "type": "cancelled",
  "order": {
    "id": "4",
    "request": { "market": "BTC-USD", "side": "sell", "kind": "market", "qty": "0.01", "tif": "ioc", "postOnly": false },
    "price": null,
    "filled": "0.004",
    "remaining": "0.006",
    "status": "cancelled",
    "estimated": false,
    "queue": null,
    "createdAtMs": 1796472200000
  },
  "reason": "insufficient_visible_depth"
}
```

Example `PaperEvent`:
```json
{ "type": "estimated_changed", "orderId": "3", "estimated": true }
```

`Position`: the holding of one market. Positions are long only. `avgCost` is the average price paid, buy fees included, rounded up. It is `"0"` when `qty` is `"0"`. `realizedPnl` is the profit of the sells so far, after all fees: the buy fees are in `avgCost`, and each sell also subtracts its own fee. `fees` is the total of fees paid in the market. ARCHITECTURE 3.7 gives the rounding of each amount. A position stays listed after its quantity returns to zero.

Example `Position`:
```json
{ "market": "BTC-USD", "qty": "0.01", "avgCost": "43825.782", "realizedPnl": "0", "fees": "0.43782" }
```

`PaperStats`: totals of the account. A closing fill is a sell fill. It is winning when its realised profit, which is after all fees, is positive. `maxDrawdown` is the largest fall of equity from an earlier peak, over the points of the equity curve. A new account's curve starts with one point at its creation time with the starting cash (ARCHITECTURE 3.7). Every count stops at 2^53 - 1. `volumeQuote` and `feesPaid` stop at `i128::MAX` raw units. In the example the drawdown is the fall from that first point, `"100000"`, to the point of the example `EquityPoint`, `"99999.56218"`, with a mark of 43782.

Example `PaperStats`:
```json
{
  "ordersPlaced": 1,
  "fills": 1,
  "volumeQuote": "437.82",
  "feesPaid": "0.43782",
  "realizedPnl": "0",
  "closingFills": 0,
  "winningFills": 0,
  "maxDrawdown": "0.43782"
}
```

`EquityPoint`: the equity of the account at one time. Equity is cash plus the marked value of every position: `mark * qty` rounded down, and `avgCost * qty` rounded down for a position whose market has no mark (ARCHITECTURE 3.7).

Example `EquityPoint`:
```json
{ "timeMs": 1796472130000, "equity": "99999.56218" }
```

`JournalEntry`: one event of the account with its time. `seq` starts at 1 and rises by one with each entry, up to 2^63 - 1. `restorePaper` refuses a higher one. Past it the account still returns every event but journals none, so no `seq` appears twice.

Example `JournalEntry`:
```json
{ "seq": "5", "timeMs": 1796472300000, "event": { "type": "estimated_changed", "orderId": "3", "estimated": true } }
```

`PaperSnapshot`: the whole paper account. It is the format the browser stores and the format of export and import. `restorePaper` refuses with `invalid_request` a snapshot that the account could not have written, for example `feesPaid` above `volumeQuote`, a position's `fees` above `feesPaid`, `ordersPlaced` at or above `nextOrderId`, `closingFills` above `fills`, or `winningFills` above `closingFills`. ARCHITECTURE 3.7 lists every check.

| Field | Meaning |
|---|---|
| `version` | 1. A reader refuses another value with `unsupported_version`. |
| `config` | The settings of the account. |
| `cash` | Cash in the quote asset, reservations of open orders included. |
| `positions` | In the order of `market`. |
| `orders` | The open orders, by ascending `id`. A restore cancels them with the reason `restored`. |
| `nextOrderId` | The id the next order gets. |
| `journal` | The last entries, oldest first. At most 10 000: a longer list is refused while it is read. |
| `journalDropped` | How many older entries were dropped. It stops at 2^53 - 1. From then on the first entry of `journal` has a seq of `journalDropped + 1` or later. |
| `equityCurve` | The last points, oldest first. At most 10 000: a longer list is refused while it is read. |
| `equityCurveDropped` | How many older points were dropped. It stops at 2^53 - 1. |
| `stats` | The totals. The snapshot holds no drawdown peak. After a restore `maxDrawdown` measures new falls from the highest point of the kept `equityCurve` and of later points only (ARCHITECTURE 3.7). |

Example `PaperSnapshot`:
```json
{
  "version": 1,
  "config": { "quote": "USD", "startingCash": "100000", "makerFeeBps": 10, "takerFeeBps": 20 },
  "cash": "100000",
  "positions": [],
  "orders": [],
  "nextOrderId": "1",
  "journal": [],
  "journalDropped": 0,
  "equityCurve": [{ "timeMs": 1796472000000, "equity": "100000" }],
  "equityCurveDropped": 0,
  "stats": {
    "ordersPlaced": 0,
    "fills": 0,
    "volumeQuote": "0",
    "feesPaid": "0",
    "realizedPnl": "0",
    "closingFills": 0,
    "winningFills": 0,
    "maxDrawdown": "0"
  }
}
```

Terminal types (`niscoa-wasm`)

```ts
interface TerminalConfig {
  venue: "paper" | "devnet";
  bookLen: number;
  paper: PaperConfig | null;
}

interface BitfinexMarket {
  market: MarketId;
  symbol: string;
  base: AssetId;
  quote: AssetId;
  minQty: Qty;
  priceSigDigits: number;
}

interface TerminalOutput {
  send: string[];
  events: PaperEvent[];
}

interface PaperPlaceResult {
  orderId: OrderId | null;
  reason: PaperRefusal | null;
  events: PaperEvent[];
}

interface OwnOrder {
  orderId: OrderId;
  remaining: Qty;
}

interface ViewVersions {
  status: number;
  book: number;
  trades: number;
  candles: number;
  ticker: number;
  watchlist: number;
  paper: number;
}

interface ViewOptions {
  market: MarketId;
  timeframe: Timeframe;
  depthLevels: number;
  group: Price | null;
  tapeLimit: number;
  since: ViewVersions | null;
}

interface StatusPane {
  state: FeedState;
  reason: string | null;
  verified: boolean | null;
}

interface BookLevel {
  price: Price;
  qty: Amount;
  cumulative: Amount;
  orders: number;
  ownQty: Amount;
}

interface BookPane {
  bids: BookLevel[];
  asks: BookLevel[];
  bestBid: Price | null;
  bestAsk: Price | null;
  spread: Price | null;
}

interface TradesPane {
  reset: boolean;
  trades: Trade[];
}

interface CandlesPane {
  reset: boolean;
  timeframe: Timeframe;
  candles: Candle[];
}

interface TickerPane {
  ticker: Ticker | null;
}

interface WatchlistRow {
  market: MarketId;
  ticker: Ticker;
}

interface WatchlistPane {
  rows: WatchlistRow[];
}

interface PaperPosition extends Position {
  markPrice: Price | null;
  unrealizedPnl: Notional | null;
}

interface PaperPane {
  cash: Amount;
  reservedCash: Amount;
  equity: Amount;
  positions: PaperPosition[];
  orders: PaperOrder[];
}

interface TerminalView {
  versions: ViewVersions;
  status: StatusPane | null;
  book: BookPane | null;
  trades: TradesPane | null;
  candles: CandlesPane | null;
  ticker: TickerPane | null;
  watchlist: WatchlistPane | null;
  paper: PaperPane | null;
}
```

`TerminalConfig`: the settings of one `Terminal`. On the paper venue `bookLen` is the number of orders per side of a Bitfinex book subscription, one of 1, 25, 100 and 250, and `paper` is the configuration of the paper account. On the devnet venue `bookLen` is not used and `paper` is `null`.

Example `TerminalConfig`:
```json
{ "venue": "paper", "bookLen": 250, "paper": { "quote": "USD", "startingCash": "100000", "makerFeeBps": 10, "takerFeeBps": 20 } }
```

`BitfinexMarket`: one entry of `web/src/lib/markets.bitfinex.json` (ARCHITECTURE 5.7). `symbol` is the venue's symbol and is never computed from `market`. `priceSigDigits` is the number of significant digits of a price on the venue.

Example `BitfinexMarket`:
```json
{ "market": "BTC-USD", "symbol": "tBTCUSD", "base": "BTC", "quote": "USD", "minQty": "0.00004", "priceSigDigits": 5 }
```

`TerminalOutput`: what a call asks the page to do. `send` holds text frames to write to the Bitfinex socket, in order. `events` holds the paper events the call produced, in order. Both are empty on the devnet venue.

Example `TerminalOutput`:
```json
{ "send": ["{\"event\":\"subscribe\",\"channel\":\"ticker\",\"symbol\":\"tBTCUSD\"}"], "events": [] }
```

`PaperPlaceResult`: the result of `placePaper`. `events` holds every event the call caused, in order. Before its own checks the paper account records the market's feed state, which cancels the market's open orders when it is `closed`. When it is `live`, the account then joins the orders that waited for a usable book, and they may fill (ARCHITECTURE 3.7, fill rule 10). So `events` can start with events of other orders. An accepted order has its `orderId`, `reason` `null`, and then the events of its arrival. A refused order has `orderId` `null` and the `reason`, and `events` holds any events the call caused for other orders before the refusal.

Example `PaperPlaceResult`:
```json
{ "orderId": null, "reason": "insufficient_cash", "events": [] }
```

`OwnOrder`: one open devnet order of the user, for marking it in the book view.

Example `OwnOrder`:
```json
{ "orderId": "42", "remaining": "15" }
```

`ViewVersions`: one counter per pane. A counter rises when the content of its pane changes. The values have no other meaning.

Example `ViewVersions`:
```json
{ "status": 2, "book": 118, "trades": 9, "candles": 9, "ticker": 4, "watchlist": 0, "paper": 0 }
```

`ViewOptions`: what one call of `view` asks for.

| Field | Rule |
|---|---|
| `market`, `timeframe` | The market and timeframe last given to `setActive`. Other values are `invalid_request`. |
| `depthLevels` | Levels per side of the book pane, 1 to 1 000. |
| `group` | A price step that is above zero, or `null`. With a step, bid prices are rounded down and ask prices up to a multiple of it, and levels with the same rounded price are merged. |
| `tapeLimit` | The largest number of trades in the trades pane, 1 to 1 000. |
| `since` | The `versions` of the previous `view` result, or `null` for everything. The caller MUST pass `null` after it changed `depthLevels`, `group` or `tapeLimit`. |

Example `ViewOptions`:
```json
{ "market": "NIS-USD", "timeframe": "1m", "depthLevels": 20, "group": null, "tapeLimit": 100, "since": null }
```

`TerminalView`: the view model of one frame. `versions` holds the current counters. A pane is `null` when its counter equals the one in `since`. With `since` `null` every pane the venue has is present.

| Pane | Type | Content |
|---|---|---|
| `status` | `StatusPane` | The `FeedState` of the market and its `reason`. Before the first `status` event the state is `connecting`. `verified` is the `verified` value of the last book event: `true` after a matching checksum, `false` before one, `null` on the devnet. |
| `book` | `BookPane` | Up to `depthLevels` levels per side, best price first. Per level: the price, the total quantity, the cumulative quantity from the best level, the number of orders, and `ownQty`, the quantity of the user's own orders in the level. `bestBid` and `bestAsk` are the best prices without grouping, `spread` their difference; each is `null` when a side is empty. The pane has no per-order rows in v1 (ARCHITECTURE 3.9). |
| `trades` | `TradesPane` | With `reset` `false`: the trades added since `since`, oldest first, to append to the tape. With `reset` `true`: the last `tapeLimit` trades, oldest first, which replace the tape. `reset` is `true` when `since` is `null`, after a `trade_snapshot`, after `setActive`, and when more than `tapeLimit` trades were added. |
| `candles` | `CandlesPane` | With `reset` `false`: the candles that changed or opened since `since`, by ascending `openTimeMs`; each replaces the candle with the same `openTimeMs` or is new. With `reset` `true`: the whole series, which replaces the chart data. `reset` is `true` when `since` is `null`, after a `candle_snapshot` and after `setActive`. |
| `ticker` | `TickerPane` | The `Ticker` of the active market, or `null` when none arrived. |
| `watchlist` | `WatchlistPane` | One row for each market of `setWatchlist` that has a `Ticker`, in the order of that list. |
| `paper` | `PaperPane` | Cash, reserved cash, equity, the positions with mark price and unrealised profit, and the open orders by ascending `id`. Always `null` on the devnet venue. |

- `ownQty` comes from the paper account on the paper venue and from `setOwnOrders` on the devnet venue.
- `PaperPosition.markPrice` is the middle of the best bid and best ask of the last book the account saw in that market, rounded down, when both exist. Otherwise it is the price of the last trade the account saw, and otherwise `null` (ARCHITECTURE 3.7). A ticker does not set it. `unrealizedPnl` is `(markPrice - avgCost) * qty` rounded toward negative infinity, and `null` when `markPrice` is.
- `view` does no work when nothing changed: it returns the same `versions` and every pane `null`.

Example `TerminalView`:
```json
{
  "versions": { "status": 2, "book": 119, "trades": 10, "candles": 10, "ticker": 4, "watchlist": 0, "paper": 0 },
  "status": null,
  "book": {
    "bids": [
      { "price": "1.0002", "qty": "15", "cumulative": "15", "orders": 1, "ownQty": "15" },
      { "price": "0.9998", "qty": "12.5", "cumulative": "27.5", "orders": 1, "ownQty": "0" }
    ],
    "asks": [],
    "bestBid": "1.0002",
    "bestAsk": null,
    "spread": null
  },
  "trades": {
    "reset": false,
    "trades": [{ "id": "7", "timeMs": 1796472063000, "price": "1.0002", "qty": "10", "takerSide": "buy" }]
  },
  "candles": {
    "reset": false,
    "timeframe": "1m",
    "candles": [
      {
        "openTimeMs": 1796472060000,
        "timeframe": "1m",
        "open": "1.0002",
        "high": "1.0002",
        "low": "1.0002",
        "close": "1.0002",
        "volume": "10"
      }
    ]
  },
  "ticker": null,
  "watchlist": null,
  "paper": null
}
```

Example `StatusPane`:
```json
{ "state": "live", "reason": null, "verified": true }
```

Example `TickerPane`:
```json
{ "ticker": null }
```

Example `WatchlistPane`:
```json
{
  "rows": [
    {
      "market": "BTC-USD",
      "ticker": {
        "bid": "43801",
        "ask": "43826",
        "last": "43801",
        "volume24h": "8546.80672249",
        "high24h": "47515",
        "low24h": "41310",
        "change24h": "-3714",
        "change24hBps": -782
      }
    }
  ]
}
```

Example `PaperPane`:
```json
{
  "cash": "99561.74218",
  "reservedCash": "0",
  "equity": "99999.42218",
  "positions": [
    {
      "market": "BTC-USD",
      "qty": "0.01",
      "avgCost": "43825.782",
      "realizedPnl": "0",
      "fees": "0.43782",
      "markPrice": "43768",
      "unrealizedPnl": "-0.57782"
    }
  ],
  "orders": []
}
```

### 5.6 Terminal exports

```ts
declare class Terminal {
  constructor(config: TerminalConfig);

  setMarkets(markets: BitfinexMarket[]): void;
  setActive(market: MarketId, timeframe: Timeframe, nowMs: number): TerminalOutput;
  setWatchlist(markets: MarketId[], nowMs: number): TerminalOutput;

  onOpen(nowMs: number): TerminalOutput;
  onFrame(text: string, nowMs: number): TerminalOutput;
  onClose(nowMs: number): TerminalOutput;
  reconnectDelayMs(): number | null;

  ingest(event: MarketEvent, nowMs: number): TerminalOutput;
  setOwnOrders(market: MarketId, orders: OwnOrder[]): void;

  tick(nowMs: number): TerminalOutput;

  placePaper(request: PaperOrderRequest, nowMs: number): PaperPlaceResult;
  cancelPaper(orderId: OrderId, nowMs: number): PaperEvent[];
  paperSnapshot(): PaperSnapshot;
  restorePaper(snapshot: PaperSnapshot, nowMs: number): PaperEvent[];
  resetPaper(config: PaperConfig, nowMs: number): void;

  view(options: ViewOptions): TerminalView;
}
```

The page creates one `Terminal` for each venue. A paper market and a devnet market with the same name never meet.

| Export | Venue | Does |
|---|---|---|
| `new Terminal` | both | Creates the engine. On the paper venue it starts a new paper account from `config.paper`. |
| `setMarkets` | paper | Replaces the list of markets the engine knows, with the entries of `markets.bitfinex.json`. |
| `setActive` | both | Sets the market and timeframe that `view` shows. Paper: the market has to be in the list of `setMarkets`, and another market is `invalid_request`. The result holds the frames that change the Bitfinex subscriptions. Devnet: the result is empty; the page changes its own subscriptions on the node (section 4). |
| `setWatchlist` | both | Sets the markets of the watchlist pane. Paper: subscribes their tickers while the subscription budget has room. Devnet: the result is empty. |
| `onOpen` | paper | The Bitfinex socket opened. |
| `onFrame` | paper | One text frame from the Bitfinex socket. The page drops a frame whose `text.length` is above 2 097 152 before it calls `onFrame` (ARCHITECTURE 5.6). Text that is not a known frame is ignored and never an error. A trade or a candle whose time is above 2^53 - 1 is dropped, and a frame timestamp above it is read as `null` in `BookMeta.venueTimeMs` (ARCHITECTURE 3.6, rule 6). |
| `onClose` | paper | The Bitfinex socket closed or failed. |
| `reconnectDelayMs` | both | Paper: a number means that the page closes the socket and opens a new one after that many milliseconds; `null` means no action. Devnet: always `null`. |
| `ingest` | devnet | One `MarketEvent` from the node. The page MAY pass a market frame of section 4.4 as it is; the key `seq` is ignored. |
| `setOwnOrders` | devnet | Replaces the user's open orders of one market. The book pane then reports them in `ownQty`. |
| `tick` | both | Runs the timers. The page calls it every 250 ms. |
| `placePaper` | paper | Places a paper order. A refusal is returned in `reason` and is not thrown. |
| `cancelPaper` | paper | Cancels a paper order and returns the events. Throws `unknown_order` or `order_not_open`. |
| `paperSnapshot` | paper | Returns the whole paper account. |
| `restorePaper` | paper | Replaces the paper account with a snapshot. Its open orders are cancelled with the reason `restored`; the result holds those events. A `version` other than 1 is `unsupported_version`. A snapshot that contradicts itself is `invalid_request`. |
| `resetPaper` | paper | Replaces the paper account with a new, empty one. |
| `view` | both | Returns the view model for one frame (section 5.5). |

Rules

- An export called on the venue it does not serve throws `invalid_request`.
- The `nowMs` that the page passes to one `Terminal` MUST NOT decrease from one call to the next. The page takes it from `performance.timeOrigin + performance.now()`, rounded down (ARCHITECTURE 3.6 and 5.6).
- After every call that returns a `TerminalOutput` the page writes `send` to the Bitfinex socket in order, handles `events`, and reads `reconnectDelayMs()`.
- The paper `Terminal` holds one Bitfinex connection with at most 25 subscriptions (ARCHITECTURE 3.9). `placePaper` in a market whose subscriptions would not fit is refused with `subscription_limit`.
- `placePaper` reports the first refusal in this order: `unknown_market`, then `subscription_limit`, then the checks of the paper account in the order of ARCHITECTURE 3.7: `quote_not_supported`, `unsupported_tif`, `post_only_needs_gtc`, `invalid_price`, `below_min_qty`, `market_not_live`, `post_only_would_cross`, `insufficient_position` for a sell or `insufficient_cash` for a buy, and `unknown_order`. A request that breaks both the subscription limit and a check of the paper account gets `subscription_limit`.
- Paper events reach the page in three ways: in `TerminalOutput.events` when market data or a timer caused them, in `PaperPlaceResult.events`, and in the results of `cancelPaper` and `restorePaper`. Each event is delivered once.
- Paper orders exist where the quote asset of the market equals `PaperConfig.quote`. `placePaper` in another market is refused with `quote_not_supported`.

### 5.7 Error types of the package

A wasm export throws an `ErrorBody`. The first three tables list the error types an export uses. The last table maps every Rust error to its error type.

Wallet error types (`WalletErrorType`)

| `errorType` | Meaning |
|---|---|
| `wrong_password` | The keystore did not open: the password is wrong or the file is damaged. The two cannot be told apart. |
| `invalid_phrase` | The text is not 24 English words with a valid checksum. |
| `invalid_keystore` | The object is not a `KeystoreFile`, its bytes are not a v1 keystore, its parameters are outside the browser reader limits, or its `address` does not belong to its keys. |
| `out_of_memory` | The memory for Argon2id could not be allocated. The instance stays usable. |
| `key_mismatch` | The key check of section 5.3 has not passed. |
| `unknown_session` | The wallet holds no session with this `grantId`. |
| `invalid_request` | An argument has the wrong shape or is out of range, a precondition other than the key check does not hold, or the call is not available on this venue or in this state. |
| `entropy_failed` | The random number generator of the browser failed. Nothing was created or signed. |

Other error types an export throws

| `errorType` | Thrown by |
|---|---|
| `malformed` | any export, for a value the canonical encoding cannot hold; `setNetwork` and `chainIdOf`, for a `GenesisConfig` that breaks a rule of PROTOCOL 8.1 or 8.2 other than the well-formed key |
| `invalid_key` | `setNetwork` and `chainIdOf`, for a `GenesisConfig` whose `sequencerAccountPk` is not well-formed (PROTOCOL 3.4) |
| `unsupported_version` | `setNetwork` and `chainIdOf`, for a `GenesisConfig` whose `version` is not 1; `restorePaper` |
| `wrong_chain` | `setNetwork`, when the computed chain id is not `info.chainId` |
| `already_registered` | `signRegister`, when the account record has keys |
| `link_scheme_mismatch` | `signLink`, when the scheme, the kind of legacy identity and the length of the signature are not a row of PROTOCOL 9.4 |
| `invalid_legacy_signature` | `signLink` |
| `internal` | any export, when a signature the wallet made does not verify. `internal` is a `NodeErrorType`; the package uses it for this case and for a package that cannot be loaded. |

`previewOrder` does not throw the reasons of PROTOCOL 10.6. It returns them in a `Decision`.

Paper refusals (`PaperRefusal`). `placePaper` returns them in `PaperPlaceResult.reason`. `cancelPaper` throws them.

| `errorType` | Meaning |
|---|---|
| `unknown_market` | The market is not in the list of `setMarkets`. |
| `quote_not_supported` | The quote asset of the market is not the quote asset of the account. |
| `unsupported_tif` | The time in force is `fok`. |
| `post_only_needs_gtc` | A post-only order with a time in force other than `gtc`. |
| `post_only_would_cross` | A post-only order whose price is at or beyond the best visible price of the other side, even when paper orders already took that liquidity (ARCHITECTURE 3.7, fill rule 3). |
| `below_min_qty` | The quantity is zero or below the market's `minQty`. |
| `invalid_price` | The limit price is not above zero, or it is a sell price whose rounding to the venue's precision would pass the largest price (ARCHITECTURE 3.7). |
| `insufficient_cash` | Cash minus reservations does not cover the order and its fee. |
| `insufficient_position` | A sell above the position minus the quantity of open sells. |
| `market_not_live` | A market order, a post-only order, or a limit order that would take liquidity, while the market's `FeedState` is not `live`. Any order while it is `closed`. A `gtc` limit order that would not take is accepted while the market is not `live` and waits for a usable book. An `ioc` one is cancelled with `ioc_remainder` (ARCHITECTURE 3.7, fill rule 10). |
| `unknown_order` | `cancelPaper`: no paper order has this id. `placePaper`: the order id counter has reached 2^53 - 1, so the account takes no further order. |
| `order_not_open` | `cancelPaper`: the order is already filled or cancelled. |
| `subscription_limit` | The order needs Bitfinex subscriptions beyond the limit of 25. It is checked after `unknown_market` and before every other check (section 5.6). |

How Rust errors become error types. The facade applies this table and nothing else.

| Rust error | `errorType` |
|---|---|
| `KeystoreError::WrongPasswordOrDamaged` | `wrong_password` |
| `KeystoreError::NotAKeystore`, `Unsupported`, `ParamsOutOfRange`, `BadLength` | `invalid_keystore` |
| `KeystoreError::OutOfMemory` | `out_of_memory` |
| `KeystoreError::EmptyPassword` | `invalid_request` |
| `KeystoreError::Entropy`, `CryptoError::Entropy` | `entropy_failed` |
| `WalletError::InvalidPhrase` | `invalid_phrase` |
| `WalletError::KeyMismatch` | `key_mismatch` |
| `WalletError::NotAllowed`, `WalletError::InvalidRequest` | `invalid_request` |
| `WalletError::Refused(reason)` | the reason, in its PROTOCOL spelling |
| `LinkError::UnsupportedAddress`, `InvalidIdentity`, `InvalidOrigin`, `InvalidTime`, `InvalidSignatureText` | `invalid_request` |
| `CryptoError::InvalidLength` | `invalid_request` |
| `CryptoError::AuthNotAllowed` | `auth_not_allowed` |
| `CryptoError::SelfCheckFailed` | `internal` |
| `NceError::UnsupportedVersion`, `GenesisError::UnsupportedVersion`, `PaperError::UnsupportedVersion` | `unsupported_version` |
| `GenesisError::InvalidKey` | `invalid_key` |
| every other `NceError` and `GenesisError` | `malformed` |
| `PaperError::Inconsistent` | `invalid_request` |
| `PaperReject::*` | the variant name in snake_case |
| `FeedError::SubscriptionLimit` | `subscription_limit` |
| a session lookup that finds nothing | `unknown_session` |
| a time that is negative, fractional or above 2^53 - 1; an argument of the wrong shape; a market that `setMarkets` did not list, given to `setActive` | `invalid_request` |

## 6. TypeScript types and their Rust types

Each row names the Rust type that serializes to the TypeScript type and the crate that owns it. The Rust field names are the TypeScript keys in snake_case (section 1.2).

The column "Defined" says where the Rust type comes from:

- "built": it exists in `crates/niscoa-types` today.
- "ARCHITECTURE": `docs/ARCHITECTURE.md` section 3 declares it.
- "here": no other document declares it. This document fixes its name, its fields and its crate. The Rust name equals the TypeScript name unless the row says otherwise.

### 6.1 Scalars and enums

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `Price` | `Price` | `niscoa-types` | built |
| `Qty` | `Qty` | `niscoa-types` | built |
| `Amount` | `Amount` | `niscoa-types` | built |
| `Notional` | `Notional` | `niscoa-types` | built |
| `OrderId` | `OrderId` | `niscoa-types` | built |
| `U64` | `u64`, written as decimal text as `niscoa_types::wire::u64_text` writes it | the crate of the field: `niscoa-types` (`Trade.id`, `BookMeta.seq`), `niscoa-paper` (`JournalEntry.seq`), `niscoa-node` (frame `seq`) | built for `niscoa-types`; here for the others |
| `Hex` | `[u8; N]`, `Vec<u8>`, and the six key and signature types `AccountPublicKey`, `AccountSignature`, `SessionPublicKey`, `SessionSignature`, `RecoveryPublicKey`, `RecoverySignature` | `niscoa-crypto` | ARCHITECTURE |
| `Hash32` | `Hash32`, and its aliases `ChainId`, `TxId`, `BlockHash`, `GrantId` | `niscoa-crypto` | ARCHITECTURE |
| `Address` | `Address` | `niscoa-crypto` | ARCHITECTURE |
| `AssetId` | `AssetId` | `niscoa-types` | built |
| `MarketId` | `MarketId` | `niscoa-types` | built |
| `LegacyId` | `proto::LegacyId` | `niscoa-crypto` | ARCHITECTURE |
| `Side` | `Side` (`Bid` is `"buy"`, `Ask` is `"sell"`) | `niscoa-types` | built |
| `Tif` | `Tif` | `niscoa-types` | built |
| `OrderKind` | `OrderKind` | `niscoa-types` | built |
| `Timeframe` | `Timeframe` | `niscoa-types` | built |
| `FeedState` | `md::FeedState` | `niscoa-types` | built |
| `NetworkKind` | `proto::NetworkKind` | `niscoa-crypto` | ARCHITECTURE |
| `LegacyScheme` | `proto::LegacyScheme` | `niscoa-crypto` | ARCHITECTURE |
| `Liquidity` | `Liquidity` in `PaperFill`; a second enum `Liquidity` with the same JSON in `AccountFill`, because `niscoa-node` MUST NOT depend on `niscoa-paper` | `niscoa-paper`; `niscoa-node` | ARCHITECTURE; here |
| `OrderStatus` | `PaperOrderStatus` in `PaperOrder`; `OrderStatus` in `OrderState` | `niscoa-paper`; `niscoa-node` | ARCHITECTURE; here |
| `CancelReason` | `CancelReason` | `niscoa-book` | ARCHITECTURE |
| `PaperCancelReason` | `PaperCancelReason` | `niscoa-paper` | ARCHITECTURE |

### 6.2 Market data

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `L3Order` | `md::L3Order` | `niscoa-types` | built |
| `L3Delta` | `md::L3Delta` | `niscoa-types` | built |
| `BookMeta` | `md::BookMeta` | `niscoa-types` | built |
| `Trade` | `md::Trade` | `niscoa-types` | built |
| `Ticker` | `md::Ticker` | `niscoa-types` | built |
| `Candle` | `md::Candle` | `niscoa-types` | built |
| `MarketEvent` | `md::MarketEvent` | `niscoa-types` | built |
| `BookSnapshotEvent`, `BookBatchEvent`, `TradeEvent`, `TradeSnapshotEvent`, `TickerEvent`, `CandleEvent`, `CandleSnapshotEvent`, `StatusEvent` | the variants `BookSnapshot`, `BookBatch`, `Trade`, `TradeSnapshot`, `Ticker`, `Candle`, `CandleSnapshot`, `Status` of `md::MarketEvent` | `niscoa-types` | built |

### 6.3 Protocol objects

All of these are in module `proto` of `niscoa-crypto`. Their byte form is NCE. Their JSON form is the one of this document.

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `AssetSpec` | `proto::AssetSpec` | `niscoa-crypto` | ARCHITECTURE |
| `MarketSpec` | `proto::MarketSpec` | `niscoa-crypto` | ARCHITECTURE |
| `ChainParams` | `proto::ChainParams` | `niscoa-crypto` | ARCHITECTURE |
| `GenesisConfig` | `proto::GenesisConfig` | `niscoa-crypto` | ARCHITECTURE |
| `Payload` | `proto::Payload` | `niscoa-crypto` | ARCHITECTURE |
| `RegisterPayload`, `TransferPayload`, `LinkPayload`, `RecoveryRotatePayload`, `UnlinkPayload`, `TradingDepositPayload`, `TradingWithdrawPayload`, `FaucetPayload`, `SettlePayload` | the variants of `proto::Payload` with their structs `Register`, `Transfer`, `Link`, `RecoveryRotate`, `Unlink`, `TradingDeposit`, `TradingWithdraw`, `Faucet`, `Settle` | `niscoa-crypto` | ARCHITECTURE |
| `Fill` | `proto::Fill` | `niscoa-crypto` | ARCHITECTURE |
| `TxBody` | `proto::TxBody` | `niscoa-crypto` | ARCHITECTURE |
| `TxAuth` | `proto::TxAuth` | `niscoa-crypto` | ARCHITECTURE |
| `SignedTx` | `proto::SignedTx` | `niscoa-crypto` | ARCHITECTURE |
| `KeyState` | `proto::KeyState` | `niscoa-crypto` | ARCHITECTURE |
| `LinkRecord` | `proto::LinkRecord` | `niscoa-crypto` | ARCHITECTURE |
| `BlockHeader` | `proto::BlockHeader` | `niscoa-crypto` | ARCHITECTURE |
| `SignedBlock` | `proto::SignedBlock` | `niscoa-crypto` | ARCHITECTURE |
| `Budget` | `proto::Budget` | `niscoa-crypto` | ARCHITECTURE |
| `SessionGrant` | `proto::SessionGrant` | `niscoa-crypto` | ARCHITECTURE |
| `SignedGrant` | `proto::SignedGrant` | `niscoa-crypto` | ARCHITECTURE |
| `SessionOpen` | `proto::SessionOpen` | `niscoa-crypto` | ARCHITECTURE |
| `GrantRevoke` | `proto::GrantRevoke` | `niscoa-crypto` | ARCHITECTURE |
| `OrderIntent` | `proto::OrderIntent` | `niscoa-crypto` | ARCHITECTURE |
| `SignedOrder` | `proto::SignedOrder` | `niscoa-crypto` | ARCHITECTURE |
| `CancelIntent` | `proto::CancelIntent` | `niscoa-crypto` | ARCHITECTURE |

`proto::Payload` writes the `type` tag and the fields of the variant's struct into one object. `proto::AccountState` and `proto::BalanceEntry` have no JSON form on a boundary: the node serves `AccountRecord` and `Balance` instead.

### 6.4 Client types shared by the node, the wasm package and the CLI

These types are produced on one side of a boundary and read on the other, so they sit in the lowest crate all three depend on.

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `BudgetUsage` | `BudgetUsage` | `niscoa-wallet` | ARCHITECTURE |
| `Decision` | `Decision` | `niscoa-wallet` | ARCHITECTURE |
| `GrantRequest` | `GrantRequest` | `niscoa-wallet` | ARCHITECTURE |
| `OrderRequest` | `OrderRequest` | `niscoa-wallet` | ARCHITECTURE |
| `NetworkInfo` | `NetworkInfo` | `niscoa-wallet` | ARCHITECTURE |
| `AccountRecord` | `AccountRecord` | `niscoa-wallet` | ARCHITECTURE |
| `Balance` | `Balance` | `niscoa-wallet` | ARCHITECTURE |
| `SessionInfo` | `SessionInfo` | `niscoa-wallet` | ARCHITECTURE |
| `SessionOpenRequest` | `SessionOpenRequest` | `niscoa-wallet` | ARCHITECTURE |
| `SignedGrantRevoke` | `SignedGrantRevoke` | `niscoa-wallet` | ARCHITECTURE |
| `SignedCancel` | `SignedCancel` | `niscoa-wallet` | ARCHITECTURE |
| `KeystoreFile` | `KeystoreFile` | `niscoa-wallet` | ARCHITECTURE |

### 6.5 Node records and frames

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `Health`, `MarketInfo` | same names | `niscoa-node` | here |
| `BlockSummary`, `Block` | same names | `niscoa-node` | here |
| `TxStatus`, `TxRecord`, `TxAccepted` | same names | `niscoa-node` | here |
| `GrantStatus`, `SessionState`, `SessionOpened`, `RevokeResult` | same names; `GrantStatus` and `SessionState` flatten the type they extend into one object | `niscoa-node` | here |
| `OrderState`, `AccountFill`, `OrderPlaced`, `OrderCancelled` | same names | `niscoa-node` | here |
| `FaucetRequest`, `FaucetTx`, `FaucetResult` | same names | `niscoa-node` | here |
| `BlockPage`, `TxPage`, `SessionList`, `MarketList`, `TradePage`, `CandleList`, `OrderPage`, `FillPage` | same names | `niscoa-node` | here |
| `Topic`, `ClientFrame` | same names | `niscoa-node` | here |
| `ServerFrame`, `WsMarketFrame`, `WsSubscribed`, `WsUnsubscribed`, `WsAuthenticated`, `WsPong`, `WsError`, `WsBlock`, `WsAccount`, `WsBalance`, `WsTx`, `WsOrdersSnapshot`, `WsOrder`, `WsFillsSnapshot`, `WsFill` | one enum `ServerFrame` with one variant per frame type; a market frame is a `md::MarketEvent` flattened beside `seq` | `niscoa-node` | here |

The CLI reads these records too. It takes the types of section 6.4 from `niscoa-wallet`. For the records of this section it declares its own readers with the same JSON, and its tests read the golden files of `niscoa-node` (`crates/niscoa-node/tests/golden/`).

### 6.6 Paper and terminal types

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `QueuePosition` | `QueuePosition` | `niscoa-book` | ARCHITECTURE |
| `PaperConfig` | `PaperConfig` | `niscoa-paper` | ARCHITECTURE |
| `PaperOrderRequest` | `PaperOrderRequest` | `niscoa-paper` | ARCHITECTURE |
| `PaperOrder` | `PaperOrder` | `niscoa-paper` | ARCHITECTURE |
| `PaperFill` | `PaperFill` | `niscoa-paper` | ARCHITECTURE |
| `PaperEvent` | `PaperEvent` | `niscoa-paper` | ARCHITECTURE |
| `Position` | `Position` | `niscoa-paper` | ARCHITECTURE |
| `PaperStats` | `PaperStats` | `niscoa-paper` | ARCHITECTURE |
| `EquityPoint` | `EquityPoint` | `niscoa-paper` | ARCHITECTURE |
| `JournalEntry` | `JournalEntry` | `niscoa-paper` | ARCHITECTURE |
| `PaperSnapshot` | `PaperSnapshot`; ARCHITECTURE names the type, this document fixes its fields | `niscoa-paper` | ARCHITECTURE; here |
| `KeyCheck`, `TxParams`, `DemoLink` | same names | `niscoa-wasm` | here |
| `LinkDraft` | `LinkDraft` of the facade: the fields of `niscoa_wallet::link::LinkDraft` and `statement` | `niscoa-wasm` | here |
| `TerminalConfig`, `TerminalOutput`, `PaperPlaceResult`, `OwnOrder` | same names | `niscoa-wasm` | here |
| `BitfinexMarket` | `BitfinexMarket`; the facade builds a `niscoa_paper::PaperMarket` and the feed subscriptions from it | `niscoa-wasm` | here |
| `ViewOptions`, `ViewVersions`, `TerminalView` | same names | `niscoa-wasm` | here |
| `StatusPane`, `BookPane`, `TradesPane`, `CandlesPane`, `TickerPane`, `WatchlistPane`, `WatchlistRow`, `PaperPane` | same names | `niscoa-wasm` | here |
| `BookLevel` | `BookLevel`: the fields of `niscoa_book::DepthLevel` and `own_qty` | `niscoa-wasm` | here |
| `PaperPosition` | `PaperPosition`: a `niscoa_paper::Position` flattened, with `mark_price` and `unrealized_pnl` | `niscoa-wasm` | here |
| `Wallet`, `Terminal`, `legacyIdFromText`, `chainIdOf` | the exports of the package | `niscoa-wasm` | ARCHITECTURE |

### 6.7 Errors

| TypeScript | Rust | Crate | Defined |
|---|---|---|---|
| `Reason` | `proto::Reason`, written with `as_str` | `niscoa-crypto` | ARCHITECTURE |
| `NodeErrorType` | `NodeErrorType` | `niscoa-node` | here |
| `WalletErrorType` | `WalletErrorType` | `niscoa-wasm` | here |
| `PaperRefusal` | `PaperReject`, and `subscription_limit` for `niscoa_feed::FeedError::SubscriptionLimit` | `niscoa-paper`; `niscoa-wasm` adds the last value | ARCHITECTURE |
| `ErrorType` | no single type: the union of the four above | | |
| `ErrorBody` | `ErrorBody` in the node (response body and `error` frame); the thrown object in the facade | `niscoa-node`; `niscoa-wasm` | here |

### 6.8 TypeScript only

| TypeScript | Where it lives |
|---|---|
| `WalletMethods`, `WalletMethod`, `WalletRequest`, `WalletResponse` | `web/src/lib/wallet/protocol.ts`. The wallet worker is TypeScript; no Rust type has this shape. |
