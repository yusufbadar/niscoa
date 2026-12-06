"""Second implementation for the vectors of the encoding slice (PROTOCOL 7, 8, 9.2, 10 and 13).

Run from anywhere with:  python3 -I crates/niscoa-crypto/tests/crosscheck/encoding.py [openssl]
Standard library only. The optional argument is the OpenSSL binary (default /opt/homebrew/bin/openssl,
version 3.5 or later for ML-DSA and SLH-DSA). It prints one line per check and exits non-zero on the
first failure.

What it checks, independently of the Rust code:
- A separate NCE encoder, written from the tables of PROTOCOL 7, 8, 9 and 10, encodes every case of
  the object vectors from its JSON form (API 1.2) and gets the stored bytes. It decodes the text
  forms itself: bech32m addresses (BIP-350 reference code, transcribed), bech32 segwit v0 for
  bip122 legacy ids, base58 for Solana, and decimal strings in whole units.
- nce/primitives: every case from its value with int.to_bytes.
- SHA3-256 (hashlib) of every id: chain_id, txid, block hash, grant_id.
- Sizes: Fill 99 bytes, BlockHeader 149 bytes, the offset of every GenesisConfig field.
- The KAT messages of the primitives slice equal the bytes of the matching objects.
- The origin grammar of PROTOCOL 9.3 (ruling 38), written apart from the Rust code: it accepts the
  edges of the grammar, and it refuses the origin text of every origin case of nce/reject.
- nce/signed-tx: OpenSSL verifies the ML-DSA-87 half (context = label) and the Ed25519 half over
  M', and the SLH-DSA-SHA2-256s signature with context string niscoa/recover/v1, under keys taken
  from the JSON. Tampered inputs are refused.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
VECTORS = os.path.join(HERE, "..", "vectors")
OPENSSL = sys.argv[1] if len(sys.argv) > 1 else "/opt/homebrew/bin/openssl"
TMP = tempfile.mkdtemp(prefix="niscoa-crosscheck-encoding-")


def load(name):
    with open(os.path.join(VECTORS, name.replace("/", ".") + ".json")) as f:
        return json.load(f)


def check(cond, what):
    if not cond:
        print("FAIL", what)
        sys.exit(1)
    print("ok  ", what)


class Refused(Exception):
    pass


def need(cond, why):
    if not cond:
        raise Refused(why)


# ---- integers -------------------------------------------------------------------------------------
def uint(n, width):
    need(isinstance(n, int) and 0 <= n < 1 << (8 * width), "integer range")
    return n.to_bytes(width, "big")


def u8(n):
    return uint(n, 1)


def u16(n):
    return uint(n, 2)


def u32(n):
    return uint(n, 4)


def u64(n):
    return uint(n, 8)


def u128(n):
    return uint(n, 16)


def json_number(n):
    """API 1.2: a JSON number from 0 to 2^53 - 1."""
    need(isinstance(n, int) and not isinstance(n, bool) and 0 <= n <= 2**53 - 1, "JSON number")
    return n


DECIMAL = re.compile(r"^(0|[1-9][0-9]*)(\.[0-9]{0,7}[1-9])?$")


def whole_units(text):
    """API 1.2 canonical decimal string in whole units, as a raw count of 10^-8."""
    need(DECIMAL.match(text) is not None, "canonical decimal " + text)
    whole, _, frac = text.partition(".")
    return int(whole) * 10**8 + int((frac + "00000000")[:8])


def digits(text):
    need(re.match(r"^(0|[1-9][0-9]*)$", text) is not None, "decimal digits")
    return int(text)


def hexbytes(text, n=None):
    need(re.match(r"^([0-9a-f]{2})*$", text) is not None, "lower-case hex")
    b = bytes.fromhex(text)
    need(n is None or len(b) == n, "hex length")
    return b


# ---- NCE building blocks (PROTOCOL 7.1) -------------------------------------------------------------
def nbytes(b, mx):
    need(len(b) <= mx, "bytes max")
    return u32(len(b)) + b


def nstring(text, mx):
    return nbytes(text.encode("utf-8"), mx)


def option(value, f):
    return b"\x00" if value is None else b"\x01" + f(value)


def nlist(items, f, mx, key=None):
    need(len(items) <= mx, "list max")
    if key is not None:
        keys = [key(i) for i in items]
        need(all(a < b for a, b in zip(keys, keys[1:])), "sorted")
    return u32(len(items)) + b"".join(f(i) for i in items)


# ---- domain types (PROTOCOL 7.2, 7.3) ---------------------------------------------------------------
ASSET = re.compile(r"^[A-Z0-9]{1,16}$")


def asset(text):
    need(ASSET.match(text) is not None, "AssetId")
    return u8(len(text)) + text.encode()


def market(text):
    base, sep, quote = text.partition("-")
    need(sep == "-" and ASSET.match(base) and ASSET.match(quote) and base != quote, "MarketId")
    return u8(len(text)) + text.encode()


def price(text):
    raw = whole_units(text)
    need(1 <= raw <= 2**63 - 1, "price range")
    return u64(raw)


def qty(text):
    raw = whole_units(text)
    need(raw >= 1, "quantity range")
    return u64(raw)


def amount(text):
    return u128(whole_units(text))


SIDE = {"buy": 1, "sell": 2}
TIF = {"gtc": 1, "ioc": 2}
NETWORK_KIND = {"testnet": 2}
SCHEME = {"eip191": 1, "bip322_simple": 2, "solana_raw": 4}


def tag(table, text):
    need(text in table, "enum value " + str(text))
    return u8(table[text])


# ---- bech32 and bech32m (BIP-173, BIP-350 reference code, transcribed) -------------------------------
CHARSET = "qpzry9x8gf2tvdw0s3jn54khce6mua7l"
BECH32_CONST = 1
BECH32M_CONST = 0x2BC830A3


def polymod(values):
    gen = [0x3B6A57B2, 0x26508E6D, 0x1EA119FA, 0x3D4233DD, 0x2A1462B3]
    chk = 1
    for v in values:
        b = chk >> 25
        chk = (chk & 0x1FFFFFF) << 5 ^ v
        for i in range(5):
            chk ^= gen[i] if ((b >> i) & 1) else 0
    return chk


def hrp_expand(hrp):
    return [ord(x) >> 5 for x in hrp] + [0] + [ord(x) & 31 for x in hrp]


def bech32_decode(text, const):
    need(text == text.lower(), "lower case")
    pos = text.rfind("1")
    need(pos >= 1 and pos + 7 <= len(text), "separator")
    hrp, data = text[:pos], [CHARSET.find(c) for c in text[pos + 1 :]]
    need(-1 not in data, "charset")
    need(polymod(hrp_expand(hrp) + data) == const, "checksum")
    return hrp, data[:-6]


def convertbits(data, frombits, tobits, pad):
    acc = bits = 0
    out = []
    maxv = (1 << tobits) - 1
    for v in data:
        acc = (acc << frombits) | v
        bits += frombits
        while bits >= tobits:
            bits -= tobits
            out.append((acc >> bits) & maxv)
    if pad:
        if bits:
            out.append((acc << (tobits - bits)) & maxv)
    else:
        need(bits < frombits and not ((acc << (tobits - bits)) & maxv), "padding")
    return bytes(out)


def address(text):
    """PROTOCOL 5: bech32m, hrp tnis, 64 characters, payload 33 bytes, suite 0x01."""
    need(len(text) == 64, "address length")
    hrp, data = bech32_decode(text, BECH32M_CONST)
    need(hrp == "tnis", "hrp")
    payload = convertbits(data, 5, 8, False)
    need(len(payload) == 33 and payload[0] == 1, "payload")
    return payload


# ---- base58 (Bitcoin alphabet) -------------------------------------------------------------------------
B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"


def b58decode(text):
    n = 0
    for c in text:
        need(c in B58, "base58 character")
        n = n * 58 + B58.index(c)
    body = n.to_bytes((n.bit_length() + 7) // 8, "big") if n else b""
    zeros = len(text) - len(text.lstrip("1"))
    return b"\x00" * zeros + body


def b58encode(b):
    n = int.from_bytes(b, "big")
    out = ""
    while n:
        n, r = divmod(n, 58)
        out = B58[r] + out
    return "1" * (len(b) - len(b.lstrip(b"\x00"))) + out


# ---- LegacyId (PROTOCOL 9.2): the normalised text only --------------------------------------------------
def legacy_id(text):
    if text.startswith("eip155:0x"):
        h = text[len("eip155:0x") :]
        need(re.match(r"^[0-9a-f]{40}$", h) is not None, "evm address")
        return b"\x01" + bytes.fromhex(h)
    if text.startswith("bip122:"):
        addr = text[len("bip122:") :]
        need(len(addr) == 42, "p2wpkh length")
        hrp, data = bech32_decode(addr, BECH32_CONST)
        need(hrp == "bc" and data[0] == 0, "mainnet segwit v0")
        program = convertbits(data[1:], 5, 8, False)
        need(len(program) == 20, "p2wpkh program")
        return b"\x02" + program
    if text.startswith("solana:"):
        t = text[len("solana:") :]
        pk = b58decode(t)
        need(len(pk) == 32 and b58encode(pk) == t, "solana key")
        return b"\x03" + pk
    raise Refused("legacy id prefix")


# The origin grammar of PROTOCOL 9.3, written from its text (ruling 38), not from the Rust code.
ORIGIN_NUMBER = re.compile(r"^(0|[1-9][0-9]*)$")
DNS_LABEL = re.compile(r"^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$")


def ipv4_octets(host):
    """Four numbers from 0 to 255 without leading zeros, or None."""
    parts = host.split(".")
    if len(parts) != 4 or not all(ORIGIN_NUMBER.match(p) and len(p) <= 3 and int(p) <= 255 for p in parts):
        return None
    return [int(p) for p in parts]


def is_dns_name(host):
    """At most 253 bytes, labels of 1 to 63 bytes of a-z 0-9 and -, no label starts or ends with -,
    and the last label starts with a letter."""
    labels = host.split(".")
    return (
        1 <= len(host) <= 253
        and all(DNS_LABEL.match(label) for label in labels)
        and "a" <= labels[-1][0] <= "z"
    )


def is_origin(text):
    if len(text.encode()) > 128 or not text.isascii():
        return False
    if text.startswith("https://"):
        secure, rest = True, text[len("https://") :]
    elif text.startswith("http://"):
        secure, rest = False, text[len("http://") :]
    else:
        return False
    host, colon, port = rest.partition(":")
    ipv4 = ipv4_octets(host)
    if ipv4 is None and not is_dns_name(host):
        return False
    if not secure and not (host == "localhost" or (ipv4 is not None and ipv4[0] == 127)):
        return False
    if colon:
        if not (ORIGIN_NUMBER.match(port) and len(port) <= 5 and 1 <= int(port) <= 65535):
            return False
        if int(port) == (443 if secure else 80):
            return False
    return True


def origin(text):
    need(is_origin(text), "origin")
    return nstring(text, 128)


NETWORK_NAME = re.compile(r"^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$")


def version(n):
    need(n == 1, "version")
    return u8(1)


# ---- objects (PROTOCOL 8, 9.5, 10) ------------------------------------------------------------------------
def genesis_fields(j):
    """The fields of GenesisConfig in order, with their bytes."""
    need(NETWORK_NAME.match(j["networkName"]) is not None, "network name")
    return [
        ("version", version(j["version"])),
        ("network_name", nstring(j["networkName"], 32)),
        ("network_kind", tag(NETWORK_KIND, j["networkKind"])),
        ("created_at_ms", u64(json_number(j["createdAtMs"]))),
        ("salt", hexbytes(j["salt"], 16)),
        ("sequencer", address(j["sequencer"])),
        ("sequencer_account_pk", hexbytes(j["sequencerAccountPk"], 2624)),
        ("sequencer_recovery_commit", hexbytes(j["sequencerRecoveryCommit"], 32)),
        ("params", params(j["params"])),
    ]


def params(j):
    need(j["blockIntervalMs"] >= 1 and len(j["assets"]) >= 1 and j.get("linkSunsetHeight") is None, "params ranges")
    return (
        u32(j["blockIntervalMs"])
        + nlist(j["assets"], lambda a: asset(a["asset"]) + amount(a["faucetAmount"]), 32, lambda a: a["asset"].encode())
        + nlist(
            j["markets"],
            lambda m: market(m["market"]) + u64(whole_units(m["priceTick"])) + u64(whole_units(m["qtyStep"])) + u64(whole_units(m["minQty"])),
            64,
            lambda m: m["market"].encode(),
        )
        + nlist(j["linkOrigins"], origin, 8, lambda o: o.encode())
        + option(None, u64)
    )


def fill(j):
    return (
        address(j["maker"])
        + address(j["taker"])
        + tag(SIDE, j["takerSide"])
        + price(j["price"])
        + qty(j["qty"])
        + u64(digits(j["makerOrder"]))
        + u64(digits(j["takerOrder"]))
    )


def payload(j):
    t = j["type"]
    if t == "register":
        return u8(1) + hexbytes(j["accountPk"], 2624) + hexbytes(j["recoveryCommit"], 32)
    if t == "transfer":
        return u8(3) + address(j["to"]) + asset(j["asset"]) + amount(j["amount"]) + nstring(j["memo"], 256)
    if t == "link":
        return (
            u8(5)
            + tag(SCHEME, j["scheme"])
            + legacy_id(j["legacyId"])
            + origin(j["origin"])
            + hexbytes(j["nonce"], 16)
            + u64(json_number(j["issuedAtMs"]))
            + u64(json_number(j["expiresAtMs"]))
            + nbytes(hexbytes(j["legacySig"]), 128)
        )
    if t == "recovery_rotate":
        return u8(8) + hexbytes(j["newAccountPk"], 2624) + option(j.get("newRecoveryCommit"), lambda h: hexbytes(h, 32))
    if t == "unlink":
        return u8(9) + legacy_id(j["legacyId"])
    if t == "trading_deposit":
        return u8(10) + asset(j["asset"]) + amount(j["amount"])
    if t == "trading_withdraw":
        return u8(11) + asset(j["asset"]) + amount(j["amount"])
    if t == "faucet":
        return u8(32) + address(j["to"]) + asset(j["asset"]) + amount(j["amount"])
    if t == "settle":
        return u8(33) + market(j["market"]) + nlist(j["fills"], fill, 500)
    raise Refused("payload type " + t)


def tx_body(j):
    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + address(j["account"])
        + u64(json_number(j["nonce"]))
        + u64(json_number(j["validUntilMs"]))
        + payload(j["payload"])
    )


def tx_auth(j):
    if j["type"] == "composite":
        return u8(1) + hexbytes(j["sig"], 4691)
    if j["type"] == "recovery":
        return u8(2) + hexbytes(j["recoveryPk"], 64) + hexbytes(j["sig"], 29792)
    raise Refused("auth type")


def signed_tx(j):
    out = tx_body(j["body"]) + tx_auth(j["auth"])
    need(len(out) <= 65536, "MAX_TX_BYTES")
    return out


def account_state(j):
    def keys(k):
        return hexbytes(k["accountPk"], 2624) + hexbytes(k["recoveryCommit"], 32) + u32(k["accountGeneration"]) + u32(k["recoveryGeneration"])

    def entry(b):
        need(not (whole_units(b["main"]) == 0 and whole_units(b["trading"]) == 0), "zero entry omitted")
        return asset(b["asset"]) + amount(b["main"]) + amount(b["trading"])

    return (
        address(j["address"])
        + option(j.get("keys"), keys)
        + u64(json_number(j["nonce"]))
        + u64(json_number(j["recoveryNonce"]))
        + nlist(j["balances"], entry, 32, lambda b: b["asset"].encode())
    )


def link_record(j):
    return (
        legacy_id(j["legacyId"])
        + address(j["account"])
        + tag(SCHEME, j["scheme"])
        + origin(j["origin"])
        + hexbytes(j["nonce"], 16)
        + u64(json_number(j["issuedAtMs"]))
        + u64(json_number(j["expiresAtMs"]))
        + nbytes(hexbytes(j["legacySig"]), 128)
        + u64(json_number(j["height"]))
        + u64(json_number(j["timeMs"]))
    )


def block_header(j):
    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + u64(json_number(j["height"]))
        + hexbytes(j["prev"], 32)
        + hexbytes(j["txRoot"], 32)
        + u32(j["txCount"])
        + hexbytes(j["stateRoot"], 32)
        + u64(json_number(j["timeMs"]))
    )


def session_grant(j):
    nb, ex = json_number(j["notBeforeMs"]), json_number(j["expiresAtMs"])
    need(nb < ex and ex - nb <= 86_400_000, "grant lifetime")
    need(len(j["markets"]) >= 1 and len(j["budgets"]) >= 1, "grant lists not empty")

    def budget(b):
        limit, per = whole_units(b["limit"]), whole_units(b["perOrderMax"])
        need(1 <= per <= limit, "budget range")
        return asset(b["asset"]) + u128(limit) + u128(per)

    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + address(j["account"])
        + hexbytes(j["sessionPk"], 1984)
        + u64(nb)
        + u64(ex)
        + hexbytes(j["salt"], 16)
        + nlist(j["markets"], market, 64, lambda m: m.encode())
        + nlist(j["budgets"], budget, 32, lambda b: b["asset"].encode())
    )


def session_open(j):
    return version(j["version"]) + hexbytes(j["chainId"], 32) + hexbytes(j["grantId"], 32) + u64(json_number(j["issuedAtMs"]))


def grant_revoke(j):
    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + address(j["account"])
        + option(j.get("grantId"), lambda h: hexbytes(h, 32))
        + u64(json_number(j["issuedAtMs"]))
    )


def order_intent(j):
    need(isinstance(j["postOnly"], bool), "bool")
    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + address(j["account"])
        + hexbytes(j["grantId"], 32)
        + market(j["market"])
        + tag(SIDE, j["side"])
        + price(j["price"])
        + qty(j["qty"])
        + tag(TIF, j["tif"])
        + u8(1 if j["postOnly"] else 0)
        + hexbytes(j["clientId"], 16)
        + u64(json_number(j["expiresAtMs"]))
    )


def cancel_intent(j):
    return (
        version(j["version"])
        + hexbytes(j["chainId"], 32)
        + hexbytes(j["grantId"], 32)
        + u64(digits(j["orderId"]))
        + u64(json_number(j["issuedAtMs"]))
    )


def sha3(tag_text, data):
    return hashlib.sha3_256(tag_text + data).hexdigest()


# ---- the checks ----------------------------------------------------------------------------------------
def check_refusals():
    """The encoder above refuses what NCE refuses, so a match below is not by accident."""
    refused = [
        (lambda: price("0"), "price 0"),
        (lambda: price("92233720368.54775808"), "price 2^63"),
        (lambda: qty("0"), "quantity 0"),
        (lambda: asset("nis"), "lower-case AssetId"),
        (lambda: market("NIS-NIS"), "MarketId with equal parts"),
        (lambda: tag(TIF, "fok"), "fok"),
        (lambda: origin("http://localhost:8787/"), "origin with a slash"),
        # Ruling 38: the default port, ports out of range, bad labels, a host that is not a dotted
        # quad and has a numeric last label, and http on a host that is not loopback.
        (lambda: origin("http://localhost:80"), "origin http://localhost:80"),
        (lambda: origin("https://example.com:443"), "origin https://example.com:443"),
        (lambda: origin("http://localhost:65536"), "origin http://localhost:65536"),
        (lambda: origin("https://example..com"), "origin https://example..com"),
        (lambda: origin("https://-a.example"), "origin https://-a.example"),
        (lambda: origin("https://example.com."), "origin https://example.com."),
        (lambda: origin("https://127.1"), "origin https://127.1"),
        (lambda: origin("https://example.123"), "origin https://example.123"),
        (lambda: origin("http://example.com"), "origin http://example.com"),
        (lambda: address("tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3hb"), "address with a bad checksum"),
        (lambda: legacy_id("solana:1111111111111111111111111111111"), "31-byte Solana key"),
        (lambda: legacy_id("bip122:bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs"), "segwit v2 address"),
        (lambda: whole_units("1.50"), "decimal with a trailing zero"),
        (lambda: nstring("m" * 257, 256), "memo of 257 bytes"),
    ]
    for f, what in refused:
        try:
            f()
        except Refused:
            print("ok  ", "the Python encoder refuses " + what)
            continue
        check(False, "the Python encoder refuses " + what)


def origin_text_in(nce):
    """The one string(128) in `nce` that looks like an origin: a u32 length, then that many printable
    ASCII bytes that hold "://" or "localhost", and nothing printable right after."""
    found = []
    for i in range(len(nce) - 4):
        n = int.from_bytes(nce[i : i + 4], "big")
        text = nce[i + 4 : i + 4 + n]
        after = nce[i + 4 + n : i + 5 + n]
        if 0 < n <= 256 and len(text) == n and all(0x21 <= b < 0x7F for b in text):
            if (b"://" in text or b"localhost" in text) and not (after and 0x21 <= after[0] < 0x7F):
                found.append(text.decode())
    need(len(found) == 1, "one origin in the bytes")
    return found[0]


def check_origins():
    """The grammar of PROTOCOL 9.3 at its edges, and the origin of every origin case of nce/reject."""
    longest = "https://" + "a" * 59 + "." + "b" * 60
    accepted = [
        "http://127.0.0.1:8787", "http://localhost:5173", "http://localhost", "http://localhost:443",
        "http://127.255.255.255", "https://niscoa.example:80", "https://a", "https://1.2.3.4",
        "https://0.0.0.0", "https://255.255.255.255:1", "https://x-1.y2.example", longest,
    ]
    check(len(longest) == 128, "origin: the longest test origin is 128 bytes")
    for text in accepted:
        check(is_origin(text), "origin grammar accepts " + text)
    for text in ["https://" + "a" * 59 + "." + "b" * 61, "https://1.2.3.04", "https://256.1.1.1",
                 "http://128.0.0.1", "http://localhost.example", "http://localhost:0", "https://a.-b"]:
        check(not is_origin(text), "origin grammar refuses " + text)
    n = 0
    for c in load("nce/reject")["cases"]:
        if "origin" not in c["case"] or c["error"] not in ("InvalidText", "TooLong") or "count" in c["case"]:
            continue
        nce = bytes.fromhex(c["nce"])
        if c["error"] == "TooLong":
            # The input ends with the u32 length, which is refused before any byte of the text.
            check(int.from_bytes(nce[-4:], "big") == 129, "nce/reject %s: a length of 129, above 128" % c["case"])
            check(not is_origin("https://" + "a" * 121), "  the Python grammar refuses 129 bytes")
        else:
            text = origin_text_in(nce)
            check(not is_origin(text), "nce/reject %s: the Python grammar refuses %r" % (c["case"], text[:40]))
        n += 1
    check(n == 19, "nce/reject: 19 origin cases")


def check_primitives():
    def enc(c):
        t, v = c["type"], c["value"]
        if t in ("u8", "u16", "u32", "u64", "u128"):
            return uint(int(v), {"u8": 1, "u16": 2, "u32": 4, "u64": 8, "u128": 16}[t])
        if t == "bool":
            return u8(1 if v else 0)
        if t == "[4]" or t == "hash":
            return bytes.fromhex(v)
        if t == "bytes(128)":
            return nbytes(bytes.fromhex(v), 128)
        if t == "string(256)":
            return nstring(v, 256)
        if t == "option<u64>":
            return option(v, lambda x: u64(int(x)))
        if t == "list<u64>(4)":
            return nlist([int(x) for x in v], u64, 4)
        if t == "struct AssetSpec":
            return asset(v["asset"]) + amount(v["faucetAmount"])
        if t == "enum Payload":
            return payload(v)
        if t == "Side":
            return tag(SIDE, v)
        if t == "Tif":
            return tag(TIF, v)
        if t == "NetworkKind":
            return tag(NETWORK_KIND, v)
        if t == "LegacyScheme":
            return tag(SCHEME, v)
        if t == "LegacyId":
            return legacy_id(v)
        if t == "Address":
            return address(v)
        if t == "AssetId":
            return asset(v)
        if t == "MarketId":
            return market(v)
        if t == "price":
            return price(v)
        if t == "quantity":
            return qty(v)
        if t == "amount":
            return amount(v)
        if t == "OrderId":
            return u64(digits(v))
        if t == "time":
            return u64(json_number(v))
        raise Refused("primitive type " + t)

    cases = load("nce/primitives")["cases"]
    for c in cases:
        check(enc(c).hex() == c["nce"], "nce/primitives: " + c["type"] + " " + json.dumps(c["value"])[:40])


def check_objects():
    g = load("nce/genesis-config")["cases"][0]
    fields = genesis_fields(g["json"])
    data = b"".join(b for _, b in fields)
    check(data.hex() == g["nce"], "nce/genesis-config: Python NCE from JSON")
    offset = 0
    for name, b in fields:
        print("     offset %5d  length %5d  %s" % (offset, len(b), name))
        offset += len(b)
    check(offset == len(data) == g["length"] == 1 + 4 + 13 + 1 + 8 + 16 + 33 + 2624 + 32 + len(fields[-1][1]), "nce/genesis-config: total length and field offsets")
    chain_id = sha3(b"NISCOA-CHAIN-V1", data)
    check(chain_id == load("chain-id/fixed-genesis")["cases"][0]["chain_id"], "chain-id/fixed-genesis: hashlib.sha3_256")

    account_kat = load("composite/account-kat")["cases"][0]["message"]
    recovery_kat = load("recovery/kat")["cases"][0]["message"]
    session_kat = load("composite/session-kat")["cases"][0]["message"]
    for c in load("nce/tx-body")["cases"]:
        b = tx_body(c["json"])
        check(b.hex() == c["nce"], "nce/tx-body " + c["payload"] + ": Python NCE from JSON")
        check(b[82] == c["tag"], "nce/tx-body " + c["payload"] + ": payload tag at byte 82")
        check(sha3(b"NISCOA-TX-V1", b) == c["txid"], "nce/tx-body " + c["payload"] + ": txid (hashlib)")
        if c["payload"] == "settle":
            for f in c["json"]["payload"]["fills"]:
                check(len(fill(f)) == 99, "nce/tx-body settle: Fill is 99 bytes")
        if c["payload"] == "transfer":
            check(c["nce"] == account_kat, "nce/tx-body transfer: equals the message of composite/account-kat")
        if c["payload"] == "recovery_rotate":
            check(c["nce"] == recovery_kat, "nce/tx-body recovery_rotate: equals the message of recovery/kat")

    for c in load("state/account-leaf")["cases"]:
        check((b"\x01" + account_state(c["json"])).hex() == c["leaf"], "state/account-leaf: " + c["case"])
    zero = load("state/account-leaf")["cases"][1]["json"]
    with_zero = dict(zero, balances=[{"asset": "BTC", "main": "0", "trading": "0"}] + zero["balances"])
    try:
        account_state(with_zero)
        check(False, "state/account-leaf: a zero entry is refused")
    except Refused:
        print("ok  ", "state/account-leaf: a zero entry is refused")
    c = load("state/link-leaf")["cases"][0]
    check((b"\x02" + link_record(c["json"])).hex() == c["leaf"], "state/link-leaf: Python NCE from JSON")
    check(c["json"]["legacyId"] == "bip122:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4", "state/link-leaf: the BIP-173 example address")

    c = load("nce/block-header")["cases"][0]
    b = block_header(c["json"])
    check(b.hex() == c["nce"] and len(b) == 149, "nce/block-header: Python NCE from JSON, 149 bytes")
    check(sha3(b"NISCOA-BLK-V1", b) == c["hash"], "nce/block-header: block hash (hashlib)")
    check(c["json"]["chainId"] == chain_id, "nce/block-header: chain id of the fixed genesis")

    c = load("nce/session-grant")["cases"][0]
    b = session_grant(c["json"])
    check(b.hex() == c["nce"], "nce/session-grant: Python NCE from JSON")
    grant_id = sha3(b"NISCOA-GRANT-V1", b)
    check(grant_id == c["grant_id"], "nce/session-grant: grant_id (hashlib)")
    check(c["json"]["sessionPk"] == load("composite/session-kat")["cases"][0]["public_key"], "nce/session-grant: the session KAT key")
    for name, f in (
        ("nce/session-open", session_open),
        ("nce/grant-revoke", grant_revoke),
        ("nce/order-intent", order_intent),
        ("nce/cancel-intent", cancel_intent),
    ):
        for c in load(name)["cases"]:
            check(f(c["json"]).hex() == c["nce"], name + " " + c["case"] + ": Python NCE from JSON")
    check(load("nce/session-open")["cases"][0]["json"]["grantId"] == grant_id, "nce/session-open: grant_id of nce/session-grant")
    check(load("nce/cancel-intent")["cases"][0]["nce"] == session_kat, "nce/cancel-intent: equals the message of composite/session-kat")


# ---- OpenSSL --------------------------------------------------------------------------------------------
def path(name):
    return os.path.join(TMP, name)


def write(name, data):
    with open(path(name), "wb") as f:
        f.write(data)
    return path(name)


def der_len(n):
    if n < 0x80:
        return bytes([n])
    b = n.to_bytes((n.bit_length() + 7) // 8, "big")
    return bytes([0x80 | len(b)]) + b


def spki(oid, key):
    """SubjectPublicKeyInfo built by hand: SEQUENCE { SEQUENCE { OID }, BIT STRING { 00 || key } }."""
    alg = b"\x30" + der_len(len(oid) + 2) + b"\x06" + bytes([len(oid)]) + oid
    bits = b"\x03" + der_len(len(key) + 1) + b"\x00" + key
    body = alg + bits
    return b"\x30" + der_len(len(body)) + body


OID_ML_DSA_87 = bytes.fromhex("608648016503040313")  # 2.16.840.1.101.3.4.3.19
OID_SLH_DSA_SHA2_256S = bytes.fromhex("608648016503040318")  # 2.16.840.1.101.3.4.3.24
OID_ED25519 = bytes.fromhex("2b6570")  # 1.3.101.112


def verify(oid, key, msg, sig, context):
    k = write("key.der", spki(oid, key))
    m = write("msg.bin", msg)
    s = write("sig.bin", sig)
    args = [OPENSSL, "pkeyutl", "-verify", "-pubin", "-inkey", k, "-keyform", "DER", "-rawin", "-in", m, "-sigfile", s]
    if context is not None:
        args += ["-pkeyopt", "context-string:" + context]
    return subprocess.run(args, capture_output=True).returncode == 0


def m_prime(label, ctx, msg):
    return b"CompositeAlgorithmSignatures2025" + label + bytes([len(ctx)]) + ctx + hashlib.sha512(msg).digest()


def check_signed_tx():
    cases = load("nce/signed-tx")["cases"]
    for c in cases:
        b = signed_tx(c["json"])
        check(b.hex() == c["nce"], "nce/signed-tx " + c["auth"] + ": Python NCE from JSON")
        body = tx_body(c["json"]["body"])
        check(sha3(b"NISCOA-TX-V1", body) == c["txid"], "nce/signed-tx " + c["auth"] + ": txid (hashlib)")
    composite, recovery = cases[0], cases[1]

    label = b"NISCOA-V1-MLDSA87-Ed25519-SHA512"
    body = tx_body(composite["json"]["body"])
    sig = hexbytes(composite["json"]["auth"]["sig"], 4691)
    pk = hexbytes(load("composite/account-kat")["cases"][0]["public_key"], 2624)
    mp = m_prime(label, b"niscoa/tx/v1", body)
    check(verify(OID_ML_DSA_87, pk[:2592], mp, sig[:4627], label.decode()), "nce/signed-tx composite: OpenSSL ML-DSA-87 verify, context = label")
    check(verify(OID_ED25519, pk[2592:], mp, sig[4627:], None), "nce/signed-tx composite: OpenSSL Ed25519 verify over M'")
    other = m_prime(label, b"niscoa/block/v1", body)
    check(not verify(OID_ML_DSA_87, pk[:2592], other, sig[:4627], label.decode()), "nce/signed-tx composite: OpenSSL refuses the ML-DSA half under ctx niscoa/block/v1")
    check(not verify(OID_ED25519, pk[2592:], other, sig[4627:], None), "nce/signed-tx composite: OpenSSL refuses the Ed25519 half under ctx niscoa/block/v1")

    body = tx_body(recovery["json"]["body"])
    rpk = hexbytes(recovery["json"]["auth"]["recoveryPk"], 64)
    rsig = hexbytes(recovery["json"]["auth"]["sig"], 29792)
    check(rpk.hex() == load("recovery/kat")["cases"][0]["public_key"], "nce/signed-tx recovery: the recovery KAT key")
    check(verify(OID_SLH_DSA_SHA2_256S, rpk, body, rsig, "niscoa/recover/v1"), "nce/signed-tx recovery: OpenSSL SLH-DSA-SHA2-256s verify, context niscoa/recover/v1")
    check(not verify(OID_SLH_DSA_SHA2_256S, rpk, body[:-1] + b"\x45", rsig, "niscoa/recover/v1"), "nce/signed-tx recovery: OpenSSL refuses a changed body")


def main():
    v = subprocess.run([OPENSSL, "version"], capture_output=True).stdout.decode().strip()
    print("     " + v + ", Python " + sys.version.split()[0])
    check_refusals()
    check_origins()
    check_primitives()
    check_objects()
    check_signed_tx()
    print("all encoding checks passed")


if __name__ == "__main__":
    main()
