"""Second-implementation checks for the vectors of the primitives slice (PROTOCOL 13).

Run from anywhere with:  python3 -I crates/niscoa-crypto/tests/crosscheck/primitives.py [openssl]
Standard library only. The optional argument is the OpenSSL binary (default /opt/homebrew/bin/openssl,
version 3.5 or later for ML-DSA and SLH-DSA). It prints one line per check and exits non-zero on the
first failure.

What it checks, independently of the Rust code:
- bech32m and bech32: a transcription of the BIP-350 reference checksum code builds every address
  text of address/zero-payload and address/reject from its description.
- SHA-512 and SHA3-256 with hashlib: M' layouts and recovery_commit.
- OpenSSL: ML-DSA key generation from the seed, ML-DSA verification with the label as context
  string, Ed25519 signing from the seed (byte-identical), SLH-DSA key generation from the 96-byte
  seed and verification with context string niscoa/recover/v1, and rejection of tampered halves.
- Field arithmetic for the "not on the curve" Ed25519 encoding of key/well-formed.
- A transcription of RFC 8032 5.1.3 decoding and edwards25519 point arithmetic: the order L check
  and the cofactorless equation give every result of ed25519/strict and of ed25519/edge-cases (from
  the upstream bytes in tests/data). An RFC 8032 verifier without the order check accepts the
  identity-R cases of ed25519/strict and composite/reject. With a transcription of the t1 layout of
  FIPS 204 Algorithm 23 they give every result of key/well-formed.
- composite/reject: OpenSSL accepts the ML-DSA half of each valid signature outside the closed list
  under its own label and ctx, the ML-DSA-65 half of the session case under the composite/session-kat
  key included.
"""
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
VECTORS = os.path.join(HERE, "..", "vectors")
OPENSSL = sys.argv[1] if len(sys.argv) > 1 else "/opt/homebrew/bin/openssl"
TMP = tempfile.mkdtemp(prefix="niscoa-crosscheck-")


def load(name):
    with open(os.path.join(VECTORS, name.replace("/", ".") + ".json")) as f:
        return json.load(f)


def ok(what):
    print("ok  ", what)


def check(cond, what):
    if not cond:
        print("FAIL", what)
        sys.exit(1)
    ok(what)


# ---- BIP-350 reference code, transcribed ------------------------------------------------------------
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


def create_checksum(hrp, data, const):
    values = hrp_expand(hrp) + data
    pm = polymod(values + [0, 0, 0, 0, 0, 0]) ^ const
    return [(pm >> 5 * (5 - i)) & 31 for i in range(6)]


def verify_checksum(hrp, data):
    c = polymod(hrp_expand(hrp) + data)
    return {BECH32_CONST: "bech32", BECH32M_CONST: "bech32m"}.get(c)


def convertbits(data, frombits, tobits, pad=True):
    acc = 0
    bits = 0
    ret = []
    maxv = (1 << tobits) - 1
    for value in data:
        acc = (acc << frombits) | value
        bits += frombits
        while bits >= tobits:
            bits -= tobits
            ret.append((acc >> bits) & maxv)
    if pad and bits:
        ret.append((acc << (tobits - bits)) & maxv)
    return ret


def encode(hrp, data5, const):
    return hrp + "1" + "".join(CHARSET[d] for d in data5 + create_checksum(hrp, data5, const))


def encode_bytes(hrp, payload, const=BECH32M_CONST):
    return encode(hrp, convertbits(payload, 8, 5), const)


def checksum_kind(text):
    if text.lower() != text and text.upper() != text:
        return None
    text = text.lower()
    pos = text.rfind("1")
    if pos < 1 or pos + 7 > len(text):
        return None
    hrp, data = text[:pos], text[pos + 1 :]
    if any(c not in CHARSET for c in data):
        return None
    return verify_checksum(hrp, [CHARSET.find(c) for c in data])


def check_addresses():
    zero = bytes([1]) + bytes(32)
    z = load("address/zero-payload")["cases"][0]
    zero_text = encode_bytes("tnis", zero)
    check(bytes.fromhex(z["payload"]) == zero and z["address"] == zero_text, "address/zero-payload: " + zero_text)
    check(len(zero_text) == 64, "address/zero-payload: 64 characters")

    def changed(text, i, ch):
        return text[:i] + ch + text[i + 1 :]

    data5 = convertbits(zero, 8, 5)
    padded = data5[:-1] + [data5[-1] | 1]
    built = {
        "upper case": zero_text.upper(),
        "mixed case: one upper-case data character": changed(zero_text, 10, "Q"),
        "mixed case: upper-case hrp": "TNIS" + zero_text[4:],
        "original bech32 checksum (constant 1)": encode_bytes("tnis", zero, BECH32_CONST),
        "one changed data character": changed(zero_text, 20, "p"),
        "one changed checksum character": changed(zero_text, 63, "q"),
        "no separator": zero_text.replace("1", "", 1),
        "empty": "",
        "wrong hrp: tnix": encode_bytes("tnix", zero),
        "nis hrp (63 characters)": encode_bytes("nis", zero),
        "wrong length: 32-byte payload": encode_bytes("tnis", bytes([1]) + bytes(31)),
        "wrong length: 34-byte payload": encode_bytes("tnis", bytes([1]) + bytes(33)),
        "wrong length: a trailing character": zero_text + "q",
        "non-zero padding bit": encode("tnis", padded, BECH32M_CONST),
        "unknown suite id 0x02": encode_bytes("tnis", bytes([2]) + bytes(32)),
        "unknown suite id 0x00": encode_bytes("tnis", bytes(33)),
    }
    expected_kind = {
        "NotLowerCase": None,
        "NotBech32m": None,
        "WrongHrp": "bech32m",
        "WrongLength": None,
        "NonZeroPadding": "bech32m",
        "UnknownSuite": "bech32m",
    }
    cases = load("address/reject")["cases"]
    check(len(cases) == len(built), "address/reject: case count")
    for c in cases:
        text = built[c["case"]]
        check(c["text"] == text, "address/reject: " + c["case"])
        kind = checksum_kind(text)
        if c["error"] == "NotBech32m":
            check(kind != "bech32m", "  not valid bech32m (" + str(kind) + ")")
        elif c["case"].startswith("wrong length") and len(text) <= 64:
            check(kind == "bech32m", "  valid bech32m, wrong length")
        elif expected_kind[c["error"]] is not None:
            check(kind == "bech32m", "  valid bech32m")
    check(built["original bech32 checksum (constant 1)"].endswith("h8uajl"), "bech32 constant gives ...h8uajl")


# ---- OpenSSL helpers --------------------------------------------------------------------------------
def path(name):
    return os.path.join(TMP, name)


def write(name, data):
    with open(path(name), "wb") as f:
        f.write(data)
    return path(name)


def openssl(*args, check_rc=True):
    r = subprocess.run([OPENSSL, *args], capture_output=True)
    if check_rc and r.returncode != 0:
        print(r.stderr.decode(errors="replace"))
        print("FAIL openssl", " ".join(args))
        sys.exit(1)
    return r


def keygen_from_seed(alg, seed_hex, name):
    """Private key PEM and public key DER generated by OpenSSL from a seed."""
    openssl("genpkey", "-algorithm", alg, "-pkeyopt", "hexseed:" + seed_hex, "-out", path(name + ".pem"))
    openssl("pkey", "-in", path(name + ".pem"), "-pubout", "-outform", "DER", "-out", path(name + ".pub.der"))
    with open(path(name + ".pub.der"), "rb") as f:
        return f.read()


def verify(pub_der_path, msg, sig, context):
    m = write("msg.bin", msg)
    s = write("sig.bin", sig)
    args = ["pkeyutl", "-verify", "-pubin", "-inkey", pub_der_path, "-keyform", "DER", "-rawin", "-in", m, "-sigfile", s]
    if context is not None:
        args += ["-pkeyopt", "context-string:" + context]
    return openssl(*args, check_rc=False).returncode == 0


def ed25519_sign(seed, msg):
    der = bytes.fromhex("302e020100300506032b657004220420") + seed
    k = write("ed.der", der)
    m = write("msg.bin", msg)
    openssl("pkeyutl", "-sign", "-inkey", k, "-keyform", "DER", "-rawin", "-in", m, "-out", path("edsig.bin"))
    with open(path("edsig.bin"), "rb") as f:
        return f.read()


def m_prime(label, ctx, msg):
    return b"CompositeAlgorithmSignatures2025" + label + bytes([len(ctx)]) + ctx + hashlib.sha512(msg).digest()


SETS = {
    "ML-DSA-44": (1312, 2420),
    "ML-DSA-65": (1952, 3309),
    "ML-DSA-87": (2592, 4627),
}


def check_composite(name, alg, seed_hex, label, ctx, msg, pk, mp, sig, ed_seed, tag):
    ml_pk_len, ml_sig_len = SETS[alg]
    check(mp == m_prime(label, ctx, msg), tag + ": M' = prefix || label || len || ctx || SHA-512(M) (hashlib)")
    der = keygen_from_seed(alg, seed_hex, "ml")
    check(der.endswith(pk[:ml_pk_len]) and len(der) - ml_pk_len in (22, 21, 24), tag + ": OpenSSL " + alg + " key from seed")
    check(verify(path("ml.pub.der"), mp, sig[:ml_sig_len], label.decode()), tag + ": OpenSSL " + alg + " verify, context = label")
    check(not verify(path("ml.pub.der"), mp + b"x", sig[:ml_sig_len], label.decode()), tag + ": OpenSSL refuses another M'")
    check(ed25519_sign(ed_seed, mp) == sig[ml_sig_len:], tag + ": OpenSSL Ed25519 half byte-identical")


def check_kats():
    for name, alg in (("composite/account-kat", "ML-DSA-87"), ("composite/session-kat", "ML-DSA-65")):
        c = load(name)["cases"][0]
        label = c["label"].encode()
        check(len(label) == 32, name + ": label is 32 bytes")
        check_composite(
            name,
            alg,
            c["xi"],
            label,
            c["ctx"].encode(),
            bytes.fromhex(c["message"]),
            bytes.fromhex(c["public_key"]),
            bytes.fromhex(c["m_prime"]),
            bytes.fromhex(c["signature"]),
            bytes.fromhex(c["ed_seed"]),
            name,
        )
    check(len(bytes.fromhex(load("composite/account-kat")["cases"][0]["m_prime"])) == 141, "account-kat: M' is 141 bytes")


def check_rfc10073():
    for name, alg in (("composite/rfc10073-mldsa65-ed25519", "ML-DSA-65"), ("composite/rfc10073-mldsa44-ed25519", "ML-DSA-44")):
        for c in load(name)["cases"]:
            sk = bytes.fromhex(c["secret_key"])
            check_composite(
                name,
                alg,
                sk[:32].hex(),
                c["label"].encode(),
                bytes.fromhex(c["ctx"]),
                bytes.fromhex(c["message"]),
                bytes.fromhex(c["public_key"]),
                bytes.fromhex(c["m_prime"]),
                bytes.fromhex(c["signature"]),
                sk[32:],
                name + " " + c["field"],
            )
    # The vector bytes are the base64 of the copied appendix.
    with open(os.path.join(HERE, "..", "data", "rfc10073", "appendix-e-ed25519.json")) as f:
        appendix = json.load(f)
    t = [x for x in appendix["tests"] if x["tcId"] == "id-MLDSA65-Ed25519-SHA512"][0]
    c = load("composite/rfc10073-mldsa65-ed25519")["cases"]
    check(base64.b64decode(t["pk"]).hex() == c[0]["public_key"], "rfc10073-mldsa65: pk is the appendix base64")
    check(base64.b64decode(t["sWithContext"]).hex() == c[1]["signature"], "rfc10073-mldsa65: sWithContext is the appendix base64")


def apply(base, op):
    out = bytearray(base)
    if "truncate_to" in op:
        del out[op["truncate_to"] :]
    if "append" in op:
        out += bytes.fromhex(op["append"])
    if "xor" in op:
        out[op["xor"]["index"]] ^= op["xor"]["mask"]
    if "replace_from" in op:
        b = bytes.fromhex(op["replace_from"]["hex"])
        i = op["replace_from"]["index"]
        out[i : i + len(b)] = b
    return bytes(out)


def check_composite_reject_session(c, msg):
    """The session case: a valid signature by the composite/session-kat key under the session label
    and a ctx that is not a session row. Only the closed list of PROTOCOL 3.2 refuses it."""
    sk = load("composite/session-kat")["cases"][0]
    spk = bytes.fromhex(sk["public_key"])
    check(c["label"] == sk["label"] and c["ctx"] not in SESSION_ROWS, "composite/reject: session label, ctx outside the session rows")
    check(apply(bytes(2624), c["public_key"]) == spk, "composite/reject: the session case carries the composite/session-kat key")
    s = apply(bytes(4691), c["signature"])
    check(len(s) == 3373, "composite/reject: the session case carries a 3373-byte signature")
    keygen_from_seed("ML-DSA-65", sk["xi"], "sess")
    own = m_prime(c["label"].encode(), c["ctx"].encode(), msg)
    check(verify(path("sess.pub.der"), own, s[:3309], c["label"]), "composite/reject: OpenSSL accepts the ML-DSA-65 half under its own label and ctx: " + c["case"])
    check(ed_verify_strict(spk[-32:], own, s[3309:]), "composite/reject: the Ed25519 half verifies under its own label and ctx: " + c["case"])


SESSION_ROWS = ("niscoa/session-open/v1", "niscoa/order/v1", "niscoa/cancel/v1")


def check_composite_reject():
    k = load("composite/account-kat")["cases"][0]
    keygen_from_seed("ML-DSA-87", k["xi"], "acct")
    mp = bytes.fromhex(k["m_prime"])
    sig = bytes.fromhex(k["signature"])
    pk = bytes.fromhex(k["public_key"])
    n = 0
    valid = 0
    session = 0
    identity_r = 0
    for c in load("composite/reject")["cases"]:
        op = c["signature"]
        if c["set"] == "MlDsa65":
            check_composite_reject_session(c, bytes.fromhex(k["message"]))
            session += 1
            continue
        check(c["set"] == "MlDsa87", "composite/reject: set " + c["set"])
        if "replace_from" in op and op["replace_from"]["index"] == 4627 and op["replace_from"]["hex"][:64] == "01" + "00" * 31:
            s = apply(sig, op)
            check(ed_verify_rfc8032(pk[-32:], mp, s[4627:]), "composite/reject: an RFC 8032 verifier accepts the Ed25519 half: " + c["case"])
            check(not ed_verify_strict(pk[-32:], mp, s[4627:]), "composite/reject: PROTOCOL 3.3 refuses it: " + c["case"])
            identity_r += 1
            continue
        touches = ("xor" in op and op["xor"]["index"] < 4627) or ("replace_from" in op and op["replace_from"]["index"] == 0)
        if not touches:
            continue
        s = apply(sig, op)
        check(not verify(path("acct.pub.der"), mp, s[:4627], k["label"]), "composite/reject: OpenSSL refuses " + c["case"])
        n += 1
        if c["label"] != k["label"] and len(op.get("replace_from", {}).get("hex", "")) == 2 * 4691:
            own = m_prime(c["label"].encode(), c["ctx"].encode(), bytes.fromhex(k["message"]))
            check(verify(path("acct.pub.der"), own, s[:4627], c["label"]), "composite/reject: OpenSSL accepts the ML-DSA half under its own label: " + c["case"])
            pk = bytes.fromhex(k["public_key"])
            check(ed_verify_strict(pk[-32:], own, s[4627:]), "composite/reject: the Ed25519 half verifies under its own label: " + c["case"])
            valid += 1
    check(n == 5, "composite/reject: five ML-DSA cases")
    check(valid == 2, "composite/reject: two valid signatures under a label outside the list")
    check(session == 1, "composite/reject: one valid session signature under a ctx outside the session rows")
    check(identity_r == 1, "composite/reject: one Ed25519 half with R the identity")


def check_recovery():
    c = load("recovery/kat")["cases"][0]
    pk = bytes.fromhex(c["public_key"])
    check(hashlib.sha3_256(b"NISCOA-REC-V1" + pk).hexdigest() == c["recovery_commit"], "recovery/kat: recovery_commit (hashlib)")
    der = keygen_from_seed("SLH-DSA-SHA2-256s", c["seed"], "slh")
    check(der.endswith(pk) and len(der) == 64 + 18, "recovery/kat: OpenSSL SLH-DSA-SHA2-256s key from seed")
    msg = bytes.fromhex(c["message"])
    sig = bytes.fromhex(c["signature"])
    check(len(msg) == 2740, "recovery/kat: message is 2740 bytes")
    check(verify(path("slh.pub.der"), msg, sig, c["ctx"]), "recovery/kat: OpenSSL verify, context niscoa/recover/v1")
    check(not verify(path("slh.pub.der"), msg, sig, "niscoa/tx/v1"), "recovery/kat: OpenSSL refuses another context")
    prefix = der[: len(der) - 64]
    n = 0
    for r in load("recovery/reject")["cases"]:
        s = apply(sig, r["signature"])
        p = apply(pk, r["public_key"])
        if len(s) != len(sig) or len(p) != len(pk):
            # Length cases never reach a verifier: the typed decoders refuse them.
            continue
        key = write("slh-mutated.pub.der", prefix + p)
        # An empty ctx is OpenSSL's default context string.
        check(not verify(key, msg, s, r["ctx"] or None), "recovery/reject: OpenSSL refuses " + r["case"])
        n += 1
    check(n == 6, "recovery/reject: six cases reach the verifier")
    m = load("recovery/reject")["commitment_mismatch"]
    other = bytes.fromhex(m["recovery_pk"])
    check(hashlib.sha3_256(b"NISCOA-REC-V1" + other).hexdigest() == m["recovery_commit_of_pk"], "recovery/reject: commitment of the other key (hashlib)")


# ---- edwards25519, transcribed from RFC 8032 5.1 -------------------------------------------------
EP = 2**255 - 19
ED = (-121665 * pow(121666, EP - 2, EP)) % EP
EL = 2**252 + 27742317777372353535851937790883648493
SQRT_M1 = pow(2, (EP - 1) // 4, EP)
IDENTITY = (0, 1)


def ed_add(p1, p2):
    (x1, y1), (x2, y2) = p1, p2
    t = ED * x1 * x2 * y1 * y2 % EP
    x3 = (x1 * y2 + x2 * y1) * pow(1 + t, EP - 2, EP) % EP
    y3 = (y1 * y2 + x1 * x2) * pow(1 - t, EP - 2, EP) % EP
    return (x3, y3)


def ed_mul(n, point):
    out = IDENTITY
    while n:
        if n & 1:
            out = ed_add(out, point)
        point = ed_add(point, point)
        n >>= 1
    return out


def ed_decode(b):
    """RFC 8032 5.1.3. None when the encoding is refused."""
    if len(b) != 32:
        return None
    y = int.from_bytes(b, "little")
    sign = y >> 255
    y &= (1 << 255) - 1
    if y >= EP:
        return None
    u = (y * y - 1) % EP
    v = (ED * y * y + 1) % EP
    x = u * pow(v, 3, EP) * pow(u * pow(v, 7, EP), (EP - 5) // 8, EP) % EP
    if v * x * x % EP == (-u) % EP:
        x = x * SQRT_M1 % EP
    if v * x * x % EP != u:
        return None
    if x == 0 and sign == 1:
        return None
    if x % 2 != sign:
        x = EP - x
    return (x, y)


def ed_order_l(point):
    """Not the identity and [L]P is the identity (NIST SP 800-186 D.1.3.2)."""
    return point is not None and point != IDENTITY and ed_mul(EL, point) == IDENTITY


ED_B = ed_decode(bytes.fromhex("58" + "66" * 31))


def ed_verify_strict(pk, msg, sig):
    """PROTOCOL 3.3: A and R of order L, S below L, cofactorless equation."""
    if len(sig) != 64:
        return False
    a = ed_decode(pk)
    r = ed_decode(sig[:32])
    s = int.from_bytes(sig[32:], "little")
    if not ed_order_l(a) or not ed_order_l(r) or s >= EL:
        return False
    k = int.from_bytes(hashlib.sha512(sig[:32] + pk + msg).digest(), "little") % EL
    return ed_mul(s, ED_B) == ed_add(r, ed_mul(k, a))


def ed_verify_rfc8032(pk, msg, sig):
    """RFC 8032 5.1.7 with the cofactorless equation and no check on the order of A or R."""
    if len(sig) != 64:
        return False
    a = ed_decode(pk)
    r = ed_decode(sig[:32])
    s = int.from_bytes(sig[32:], "little")
    if a is None or r is None or s >= EL:
        return False
    k = int.from_bytes(hashlib.sha512(sig[:32] + pk + msg).digest(), "little") % EL
    return ed_mul(s, ED_B) == ed_add(r, ed_mul(k, a))


def check_ed25519_strict():
    check(ed_order_l(ED_B) and ED_B[1] == 4 * pow(5, EP - 2, EP) % EP, "edwards25519: B has y = 4/5 and order L")
    cases = load("ed25519/strict")["cases"]
    identity_r = 0
    for c in cases:
        pk, msg, sig = bytes.fromhex(c["public_key"]), bytes.fromhex(c["message"]), bytes.fromhex(c["signature"])
        got = ed_verify_strict(pk, msg, sig)
        check(("accept" if got else "reject") == c["expected"], "ed25519/strict: " + c["case"])
        if ed_decode(sig[:32]) == IDENTITY:
            # The order check on R is the only rule that refuses this case.
            check(ed_order_l(ed_decode(pk)) and ed_verify_rfc8032(pk, msg, sig), "  an RFC 8032 verifier accepts it, A has order L")
            identity_r += 1
    check(identity_r == 1, "ed25519/strict: one case with R the identity under a key of order L")


def check_ed25519_edge_cases():
    """Every case of ed25519/edge-cases from the upstream bytes: Wycheproof by tcId with the key of
    its group, ed25519-speccheck by index."""
    data = os.path.join(HERE, "..", "data")
    with open(os.path.join(data, "wycheproof", "ed25519_test.json")) as f:
        wycheproof = json.load(f)
    with open(os.path.join(data, "speccheck", "cases.json")) as f:
        speccheck = json.load(f)
    by_tc = {}
    for g in wycheproof["testGroups"]:
        pk = bytes.fromhex(g["publicKey"]["pk"])
        for t in g["tests"]:
            by_tc[t["tcId"]] = (pk, bytes.fromhex(t["msg"]), bytes.fromhex(t["sig"]))
    v = load("ed25519/edge-cases")
    seen = set()
    for c in v["cases"]:
        kind, n = c["id"].rsplit(" ", 1)
        n = int(n)
        if kind == "wycheproof tcId":
            pk, msg, sig = by_tc[n]
        else:
            check(kind == "speccheck case", "ed25519/edge-cases: id " + c["id"])
            e = speccheck[n]
            pk, msg, sig = bytes.fromhex(e["pub_key"]), bytes.fromhex(e["message"]), bytes.fromhex(e["signature"])
        got = len(pk) == 32 and ed_verify_strict(pk, msg, sig)
        if ("accept" if got else "reject") != c["ours"]:
            check(False, "ed25519/edge-cases: " + c["id"])
        seen.add(c["id"])
    check(len(seen) == len(v["cases"]) == len(by_tc) + len(speccheck), "ed25519/edge-cases: %d cases, each upstream case once, all agree" % len(seen))


def t1_degenerate(ml_dsa_part, k):
    """Some polynomial of t1 (FIPS 204 Algorithm 23, 10-bit coefficients) has only 0 and 1023."""
    t1 = ml_dsa_part[32:]
    for i in range(k):
        poly = int.from_bytes(t1[320 * i : 320 * (i + 1)], "little")
        if all(((poly >> (10 * j)) & 0x3FF) in (0, 0x3FF) for j in range(256)):
            return True
    return False


def check_key_well_formed():
    kat = {
        "account": bytes.fromhex(load("composite/account-kat")["cases"][0]["public_key"])[:-32],
        "session": bytes.fromhex(load("composite/session-kat")["cases"][0]["public_key"])[:-32],
    }
    shape = {"account": (2624, 8), "session": (1984, 6)}
    for c in load("key/well-formed")["cases"]:
        length, k = shape[c["kind"]]
        if c["length"] != length:
            got = "InvalidLength"
        else:
            ml = bytes.fromhex(c["ml_dsa_part"]) if c["ml_dsa_part"] is not None else kat[c["kind"]]
            check(hashlib.sha3_256(ml).hexdigest() == c["ml_dsa_part_sha3_256"], "key/well-formed: ML-DSA part of " + c["case"])
            good = ed_order_l(ed_decode(bytes.fromhex(c["ed25519_part"]))) and not t1_degenerate(ml, k)
            got = "well-formed" if good else "invalid_key"
        check(got == c["result"], "key/well-formed: " + c["case"])


def check_curve():
    p = 2**255 - 19
    d = (-121665 * pow(121666, p - 2, p)) % p
    y = 2
    x2 = (y * y - 1) * pow(d * y * y + 1, p - 2, p) % p
    check(pow(x2, (p - 1) // 2, p) == p - 1, "key/well-formed: y = 2 is not on edwards25519")
    y = 2**255 - 16
    check(y == p + 3, "key/well-formed: f0 ff..ff 7f is y = p + 3")


def main():
    v = openssl("version").stdout.decode().strip()
    print("using", v)
    check_addresses()
    check_curve()
    check_ed25519_strict()
    check_ed25519_edge_cases()
    check_key_well_formed()
    check_kats()
    check_rfc10073()
    check_composite_reject()
    check_recovery()
    print("all checks passed")


main()
