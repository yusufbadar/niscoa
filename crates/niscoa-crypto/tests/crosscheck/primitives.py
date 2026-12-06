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


def check_composite_reject():
    k = load("composite/account-kat")["cases"][0]
    keygen_from_seed("ML-DSA-87", k["xi"], "acct")
    mp = bytes.fromhex(k["m_prime"])
    sig = bytes.fromhex(k["signature"])
    n = 0
    for c in load("composite/reject")["cases"]:
        op = c["signature"]
        touches = ("xor" in op and op["xor"]["index"] < 4627) or ("replace_from" in op and op["replace_from"]["index"] == 0)
        if not touches:
            continue
        s = apply(sig, op)
        check(not verify(path("acct.pub.der"), mp, s[:4627], k["label"]), "composite/reject: OpenSSL refuses " + c["case"])
        n += 1
    check(n == 3, "composite/reject: three ML-DSA cases")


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
    check_kats()
    check_rfc10073()
    check_composite_reject()
    check_recovery()
    print("all checks passed")


main()
