"""Second-implementation checks for the vectors of the keys slice (PROTOCOL 13).

Run from anywhere with:
    python3 -I crates/niscoa-crypto/tests/crosscheck/keys.py [openssl] [node]
Standard library only. The optional arguments are the OpenSSL binary (default
/opt/homebrew/bin/openssl, 3.2 or later for ARGON2ID) and the Node binary (default
/opt/homebrew/bin/node, 24.7 or later for crypto.argon2Sync). It prints one line per check and exits
non-zero on the first failure.

What it checks, independently of the Rust code:
- derive/info: every case rebuilt with struct.pack, and the two worked examples of PROTOCOL 6.1.
- The HKDF-SHA-512 constants of the unit tests in src/derive.rs: Python hmac and OpenSSL kdf HKDF.
- The empty-passphrase BIP-39 seed in tests/bip39.rs, and the official TREZOR seeds of the 24-word
  entries: hashlib.pbkdf2_hmac.
- keystore/decrypt: the 121-byte layout and NCE(KeystorePayload) by hand; the Argon2id key with
  OpenSSL kdf ARGON2ID and Node crypto.argon2Sync; the plaintext with a Python HChaCha20
  (transcribed from draft-irtf-cfrg-xchacha-03 section 2.2, checked on its section 2.2.1 vector)
  and Node chacha20-poly1305 on the subkey and nonce 00000000 || nonce[16..24].
- keystore/reject: every file rebuilt here from the keystore/decrypt file and the case name, and
  every expected error and API error type given by a Python model of the reader (same check
  order, one parameter range, the password limits, Node for Argon2id and the AEAD, unicodedata
  for NFKC).
- keystore/password-nfkc: Node normalize("NFKC") (Unicode 18.0) and Python unicodedata (Unicode
  13.0) give the stored bytes, and every spelling opens its file in the Python reader model. Each
  password a writer refuses has a code point of category Cn or Co. The file written without seal
  is rebuilt here with Node and opens in the reader model.
"""
import hashlib
import hmac
import json
import os
import re
import struct
import subprocess
import sys
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.join(HERE, "..", "..")
VECTORS = os.path.join(HERE, "..", "vectors")
DATA = os.path.join(HERE, "..", "data")
OPENSSL = sys.argv[1] if len(sys.argv) > 1 else "/opt/homebrew/bin/openssl"
NODE = sys.argv[2] if len(sys.argv) > 2 else "/opt/homebrew/bin/node"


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


# ---- Node, for Argon2id, ChaCha20-Poly1305 and NFKC ----------------------------------------------
NODE_SCRIPT = r"""
const crypto = require("crypto");
let input = "";
process.stdin.on("data", (d) => (input += d));
process.stdin.on("end", () => {
  const out = JSON.parse(input).map((op) => {
    const hex = (s) => Buffer.from(s, "hex");
    if (op.op === "argon2id") {
      return crypto.argon2Sync("argon2id", {
        message: hex(op.password), nonce: hex(op.salt), parallelism: op.p,
        tagLength: 32, memory: op.m_kib, passes: op.t,
      }).toString("hex");
    }
    if (op.op === "decrypt") {
      try {
        const d = crypto.createDecipheriv("chacha20-poly1305", hex(op.key), hex(op.nonce),
                                          { authTagLength: 16 });
        d.setAAD(hex(op.aad), { plaintextLength: op.ct.length / 2 });
        d.setAuthTag(hex(op.tag));
        return Buffer.concat([d.update(hex(op.ct)), d.final()]).toString("hex");
      } catch (e) {
        return null;
      }
    }
    if (op.op === "encrypt") {
      const c = crypto.createCipheriv("chacha20-poly1305", hex(op.key), hex(op.nonce),
                                      { authTagLength: 16 });
      c.setAAD(hex(op.aad), { plaintextLength: op.pt.length / 2 });
      const ct = Buffer.concat([c.update(hex(op.pt)), c.final()]);
      return ct.toString("hex") + c.getAuthTag().toString("hex");
    }
    if (op.op === "nfkc") {
      return Buffer.from(op.text.normalize("NFKC"), "utf8").toString("hex");
    }
    if (op.op === "versions") {
      return { node: process.version, icu: process.versions.icu, unicode: process.versions.unicode };
    }
    throw new Error("unknown op " + op.op);
  });
  process.stdout.write(JSON.stringify(out));
});
"""


def node(ops):
    r = subprocess.run([NODE, "-e", NODE_SCRIPT], input=json.dumps(ops), capture_output=True,
                       text=True, check=True)
    return json.loads(r.stdout)


def openssl_argon2id(password, salt, m_kib, t, p):
    r = subprocess.run(
        [OPENSSL, "kdf", "-keylen", "32", "-kdfopt", "hexpass:" + password.hex(),
         "-kdfopt", "hexsalt:" + salt.hex(), "-kdfopt", "iter:%d" % t,
         "-kdfopt", "memcost:%d" % m_kib, "-kdfopt", "lanes:%d" % p, "-kdfopt", "threads:1",
         "ARGON2ID"],
        capture_output=True, text=True, check=True)
    return bytes.fromhex(r.stdout.strip().replace(":", ""))


def openssl_hkdf(ikm, salt, info, n):
    r = subprocess.run(
        [OPENSSL, "kdf", "-keylen", str(n), "-kdfopt", "digest:SHA512",
         "-kdfopt", "hexkey:" + ikm.hex(), "-kdfopt", "hexsalt:" + salt.hex(),
         "-kdfopt", "hexinfo:" + info.hex(), "HKDF"],
        capture_output=True, text=True, check=True)
    return bytes.fromhex(r.stdout.strip().replace(":", ""))


# ---- HChaCha20, transcribed from draft-irtf-cfrg-xchacha-03 section 2.2 ---------------------------
M32 = 0xFFFFFFFF


def rotl(x, n):
    return ((x << n) & M32) | (x >> (32 - n))


def quarter(s, a, b, c, d):
    s[a] = (s[a] + s[b]) & M32
    s[d] = rotl(s[d] ^ s[a], 16)
    s[c] = (s[c] + s[d]) & M32
    s[b] = rotl(s[b] ^ s[c], 12)
    s[a] = (s[a] + s[b]) & M32
    s[d] = rotl(s[d] ^ s[a], 8)
    s[c] = (s[c] + s[d]) & M32
    s[b] = rotl(s[b] ^ s[c], 7)


def hchacha20(key, nonce16):
    s = [0x61707865, 0x3320646E, 0x79622D32, 0x6B206574]
    s += list(struct.unpack("<8I", key)) + list(struct.unpack("<4I", nonce16))
    for _ in range(10):
        quarter(s, 0, 4, 8, 12)
        quarter(s, 1, 5, 9, 13)
        quarter(s, 2, 6, 10, 14)
        quarter(s, 3, 7, 11, 15)
        quarter(s, 0, 5, 10, 15)
        quarter(s, 1, 6, 11, 12)
        quarter(s, 2, 7, 8, 13)
        quarter(s, 3, 4, 9, 14)
    return struct.pack("<8I", *(s[0:4] + s[12:16]))


def xchacha_parts(key, nonce24):
    return hchacha20(key, nonce24[:16]), b"\x00\x00\x00\x00" + nonce24[16:]


# ---- derive/info and the HKDF constants -----------------------------------------------------------
def info(index, generation, label):
    return b"niscoa/v1/" + struct.pack(">I", index) + b"/" + struct.pack(">I", generation) + b"/" + \
        label.encode("ascii")


def hkdf_sha512(salt, ikm, info_bytes, n):
    prk = hmac.new(salt, ikm, hashlib.sha512).digest()
    out, t, counter = b"", b"", 1
    while len(out) < n:
        t = hmac.new(prk, t + info_bytes + bytes([counter]), hashlib.sha512).digest()
        out += t
        counter += 1
    return out[:n]


def rust_consts(path):
    with open(os.path.join(CRATE, path)) as f:
        text = f.read()
    found = {}
    for name, body in re.findall(r'const (\w+): &str =\s*"((?:[0-9a-f]|\\\s*)+)";', text):
        found[name] = re.sub(r"\\\s*", "", body)
    return found


def check_derive():
    v = load("derive/info")
    check(v["source"] == "niscoa-kat" and v["protocol"] == "PROTOCOL 6.1 and 13", "derive/info header")
    for c in v["cases"]:
        got = info(c["account_index"], c["generation"], c["label"])
        check(got.hex() == c["info"] and len(got) == c["length"],
              "derive/info (%d, %d, %s)" % (c["account_index"], c["generation"], c["label"]))
    by_key = {(c["account_index"], c["generation"], c["label"]): c["info"] for c in v["cases"]}
    check(by_key[(0, 0, "mldsa87/xi")] ==
          "6e6973636f612f76312f" "00000000" "2f" "00000000" "2f" "6d6c64736138372f7869",
          "derive/info: PROTOCOL 6.1 example (0, 0, mldsa87/xi), 30 bytes")
    check(by_key[(1, 2, "ed25519/seed")] ==
          "6e6973636f612f76312f" "00000001" "2f" "00000002" "2f" "656432353531392f73656564",
          "derive/info: PROTOCOL 6.1 example (1, 2, ed25519/seed), 32 bytes")

    consts = rust_consts("src/derive.rs")
    seed = bytes(range(64))
    salt = b"NISCOA-KDF-V1"
    for (i, g) in [(0, 0), (1, 2)]:
        for name, label, n in [("XI", "mldsa87/xi", 32), ("ED", "ed25519/seed", 32),
                               ("REC", "slhdsa-sha2-256s/seed", 96)]:
            expected = consts["%s_%d_%d" % (name, i, g)]
            a = hkdf_sha512(salt, seed, info(i, g, label), n)
            b = openssl_hkdf(seed, salt, info(i, g, label), n)
            check(a.hex() == expected and b == a,
                  "src/derive.rs %s_%d_%d: Python hmac and OpenSSL HKDF" % (name, i, g))


def check_bip39():
    consts = rust_consts("tests/bip39.rs")
    words = " ".join(["abandon"] * 23 + ["art"])
    seed = hashlib.pbkdf2_hmac("sha512", words.encode(), b"mnemonic", 2048, 64)
    check(seed.hex() == consts["EMPTY_PASSPHRASE_SEED_OF_ZERO_ENTROPY"],
          "tests/bip39.rs empty-passphrase seed of zero entropy: hashlib.pbkdf2_hmac")
    with open(os.path.join(DATA, "trezor-bip39", "vectors.json")) as f:
        english = json.load(f)["english"]
    n = 0
    for entropy, mnemonic, seed_hex, _ in english:
        if len(entropy) != 64:
            continue
        got = hashlib.pbkdf2_hmac("sha512", unicodedata.normalize("NFKD", mnemonic).encode(),
                                  b"mnemonicTREZOR", 2048, 64)
        check(got.hex() == seed_hex, "Trezor 24-word seed %s...: hashlib.pbkdf2_hmac" % entropy[:8])
        n += 1
    check(n == 8, "eight 24-word English entries")


# ---- keystore ---------------------------------------------------------------------------------------
M_OFF, T_OFF, P_OFF, CT_OFF = 11, 15, 19, 64


def u32(b, off):
    return struct.unpack(">I", b[off:off + 4])[0]


def set_u32(b, off, v):
    b[off:off + 4] = struct.pack(">I", v)


API = {
    "NotAKeystore": "invalid_keystore", "Unsupported": "invalid_keystore",
    "ParamsOutOfRange": "invalid_keystore", "BadLength": "invalid_keystore",
    "EmptyPassword": "invalid_request", "PasswordTooLong": "invalid_request",
    "UnassignedCharacter": "invalid_request", "OutOfMemory": "out_of_memory",
    "WrongPasswordOrDamaged": "wrong_password",
}


def reader(file, password, cache):
    """A Python model of the reader of PROTOCOL 6.4, in the order the Rust reader documents.

    Returns an error name, or the decrypted payload bytes."""
    if file[:9] != b"NISCOA-KS":
        return "NotAKeystore"
    if len(file) < 10:
        return "BadLength"
    if file[9] != 1:
        return "Unsupported"
    if len(file) < 68:
        return "BadLength"
    if file[10] != 1 or file[39] != 1:
        return "Unsupported"
    m_kib, t, p = u32(file, M_OFF), u32(file, T_OFF), u32(file, P_OFF)
    if not (65536 <= m_kib <= 262144 and 3 <= t <= 16 and 1 <= p <= 4):
        return "ParamsOutOfRange"
    if u32(file, CT_OFF) != 37 or len(file) != 121:
        return "BadLength"
    if password == "":
        return "EmptyPassword"
    pw = unicodedata.normalize("NFKC", password).encode("utf-8")
    if len(password.encode("utf-8")) > 1024 or len(pw) > 1024:
        return "PasswordTooLong"
    salt = bytes(file[23:39])
    key_id = (pw, salt, m_kib, t, p)
    if key_id not in cache:
        cache[key_id] = bytes.fromhex(node([{"op": "argon2id", "password": pw.hex(), "salt": salt.hex(),
                                              "m_kib": m_kib, "t": t, "p": p}])[0])
    subkey, n12 = xchacha_parts(cache[key_id], bytes(file[40:64]))
    plain = node([{"op": "decrypt", "key": subkey.hex(), "nonce": n12.hex(), "aad": bytes(file[:68]).hex(),
                   "ct": bytes(file[68:105]).hex(), "tag": bytes(file[105:121]).hex()}])[0]
    if plain is None:
        return "WrongPasswordOrDamaged"
    plain = bytes.fromhex(plain)
    if len(plain) != 37 or plain[0] != 1:
        return "WrongPasswordOrDamaged"
    return plain


def check_hchacha_on_the_draft():
    with open(os.path.join(DATA, "xchacha-draft-03", "sections-2.2.1-A.3.1.txt")) as f:
        text = f.read()
    key = bytes(range(32))
    nonce = bytes.fromhex(re.search(r"Nonce = \(([0-9a-f:]+)\)", text).group(1).replace(":", ""))
    block = text.split("resulting in the following 256-bit key:")[1].split("Resultant HChaCha20 subkey")[0]
    subkey = bytes.fromhex("".join(block.split()))
    check(hchacha20(key, nonce) == subkey, "HChaCha20 transcription: draft-irtf-cfrg-xchacha-03 2.2.1")


def check_keystore_decrypt(cache):
    v = load("keystore/decrypt")
    c = v["cases"][0]
    f = bytes.fromhex(c["file"])
    entropy = bytes.fromhex(c["payload"]["entropy"])
    plain = bytes([c["payload"]["version"]]) + entropy + struct.pack(">I", c["payload"]["account_index"])
    check(len(f) == 121, "keystore/decrypt: 121 bytes")
    check(f[:9] == b"NISCOA-KS" and f[9] == 1 and f[10] == 1 and f[39] == 1,
          "keystore/decrypt: magic, version, kdf, aead")
    check((u32(f, M_OFF), u32(f, T_OFF), u32(f, P_OFF)) == (c["m_kib"], c["t"], c["p"]),
          "keystore/decrypt: m_kib, t, p")
    check(f[23:39].hex() == c["salt"] and f[40:64].hex() == c["nonce"] and u32(f, CT_OFF) == 37,
          "keystore/decrypt: salt, nonce, ct_len")
    check(len(plain) == 37 and plain.hex() == c["plaintext"], "keystore/decrypt: the 37-byte payload")
    pw = unicodedata.normalize("NFKC", c["password"]).encode()
    check(pw.hex() == c["password_nfkc_utf8"], "keystore/decrypt: password bytes")
    salt = bytes.fromhex(c["salt"])
    k1 = openssl_argon2id(pw, salt, c["m_kib"], c["t"], c["p"])
    k2 = bytes.fromhex(node([{"op": "argon2id", "password": pw.hex(), "salt": salt.hex(),
                               "m_kib": c["m_kib"], "t": c["t"], "p": c["p"]}])[0])
    check(k1.hex() == c["argon2id_key"], "keystore/decrypt: Argon2id key, OpenSSL kdf ARGON2ID")
    check(k2.hex() == c["argon2id_key"], "keystore/decrypt: Argon2id key, Node crypto.argon2Sync")
    subkey, n12 = xchacha_parts(k1, f[40:64])
    got = node([{"op": "decrypt", "key": subkey.hex(), "nonce": n12.hex(), "aad": f[:68].hex(),
                 "ct": f[68:105].hex(), "tag": f[105:121].hex()}])[0]
    check(got == c["plaintext"], "keystore/decrypt: Python HChaCha20 + Node chacha20-poly1305 decrypt")
    again = node([{"op": "encrypt", "key": subkey.hex(), "nonce": n12.hex(), "aad": f[:68].hex(),
                   "pt": plain.hex()}])[0]
    check(again == f[68:].hex(), "keystore/decrypt: Node re-encryption gives ciphertext and tag")
    check(reader(f, c["password"], cache) == plain, "keystore/decrypt: Python reader model")
    return f, k1, plain


def rebuild(kat, name, key):
    """The file of a keystore/reject case, from its name alone."""
    f = bytearray(kat)
    edits = {
        "wrong magic": lambda: f.__setitem__(0, ord("M")),
        "lower-case magic": lambda: f.__setitem__(slice(0, 9), b"niscoa-ks"),
        "version 0": lambda: f.__setitem__(9, 0),
        "version 2": lambda: f.__setitem__(9, 2),
        "version 2 with a bad ct_len": lambda: (f.__setitem__(9, 2), set_u32(f, CT_OFF, 36)),
        "kdf 0": lambda: f.__setitem__(10, 0),
        "kdf 2": lambda: f.__setitem__(10, 2),
        "aead 0": lambda: f.__setitem__(39, 0),
        "aead 2": lambda: f.__setitem__(39, 2),
        "aead 2 with m_kib 0": lambda: (f.__setitem__(39, 2), set_u32(f, M_OFF, 0)),
        "m_kib 65535": lambda: set_u32(f, M_OFF, 65535),
        "m_kib 0": lambda: set_u32(f, M_OFF, 0),
        "m_kib 262145": lambda: set_u32(f, M_OFF, 262145),
        "m_kib 1048576": lambda: set_u32(f, M_OFF, 1048576),
        "m_kib u32::MAX": lambda: set_u32(f, M_OFF, 0xFFFFFFFF),
        "m_kib 262144 is in range": lambda: (set_u32(f, M_OFF, 262144), set_u32(f, CT_OFF, 36)),
        "m_kib 65536 is in range": lambda: set_u32(f, CT_OFF, 36),
        "t 2": lambda: set_u32(f, T_OFF, 2),
        "t 0": lambda: set_u32(f, T_OFF, 0),
        "t 17": lambda: set_u32(f, T_OFF, 17),
        "t 16 is in range": lambda: (set_u32(f, T_OFF, 16), set_u32(f, CT_OFF, 36)),
        "p 0": lambda: set_u32(f, P_OFF, 0),
        "p 5": lambda: set_u32(f, P_OFF, 5),
        "p 4 is in range": lambda: (set_u32(f, P_OFF, 4), set_u32(f, CT_OFF, 36)),
        "t 2 with a bad ct_len": lambda: (set_u32(f, T_OFF, 2), set_u32(f, CT_OFF, 36)),
        "ct_len 36": lambda: set_u32(f, CT_OFF, 36),
        "ct_len 38": lambda: set_u32(f, CT_OFF, 38),
        "ct_len 0": lambda: set_u32(f, CT_OFF, 0),
        "file of 122 bytes": lambda: f.append(0),
        "empty password on a bad file": lambda: f.__setitem__(9, 2),
        "password of 1025 bytes on a bad file": lambda: set_u32(f, T_OFF, 2),
        "tampered tag": lambda: f.__setitem__(120, f[120] ^ 1),
        "tampered ciphertext": lambda: f.__setitem__(68, f[68] ^ 1),
        "tampered nonce": lambda: f.__setitem__(63, f[63] ^ 1),
        "tampered salt": lambda: f.__setitem__(23, f[23] ^ 1),
        "m_kib 65537": lambda: set_u32(f, M_OFF, 65537),
    }
    cuts = {"empty file": 0, "8 bytes of the magic": 8, "magic only": 9, "header of 67 bytes": 67,
            "file of 120 bytes": 120, "header only": 68}
    if name in edits:
        edits[name]()
        return bytes(f)
    if name in cuts:
        return bytes(f[:cuts[name]])
    if name == "not a keystore and too short":
        return b"NISCOA"
    if name == "version 2 on a 10-byte file":
        return bytes(f[:9]) + b"\x02"
    if name in ("empty password", "wrong password", "password in another case", "password of 1025 bytes",
                "password of 150 bytes and 1650 after NFKC", "password of 1026 bytes and 684 after NFKC",
                "password of 1024 bytes",
                "password with U+FFFF", "password with U+E000"):
        return bytes(f)
    if name == "payload of version 2":
        subkey, n12 = xchacha_parts(key, bytes(f[40:64]))
        plain = b"\x02" + bytes(range(0xA0, 0xC0)) + struct.pack(">I", 7)
        sealed = node([{"op": "encrypt", "key": subkey.hex(), "nonce": n12.hex(), "aad": bytes(f[:68]).hex(),
                        "pt": plain.hex()}])[0]
        return bytes(f[:68]) + bytes.fromhex(sealed)
    raise SystemExit("FAIL keystore/reject: no Python rule for case %r" % name)


def check_keystore_reject(kat, key, cache):
    v = load("keystore/reject")
    names = set()
    shrinks = [c for c in v["cases"] if c["name"] == "password of 1026 bytes and 684 after NFKC"]
    check(len(shrinks) == 1 and shrinks[0]["password"] == "e\u0301" * 342, "keystore/reject: the password over the limit before NFKC only")
    raw, nfkc = len(shrinks[0]["password"].encode()), len(unicodedata.normalize("NFKC", shrinks[0]["password"]).encode())
    check((raw, nfkc) == (1026, 684), "keystore/reject: it is 1026 bytes, and 684 after NFKC")
    for c in v["cases"]:
        f = bytes.fromhex(c["file"])
        check(f == rebuild(kat, c["name"], key), "keystore/reject %r: file rebuilt from its name" % c["name"])
        got = reader(f, c["password"], cache)
        check(got == c["error"], "keystore/reject %r: Python reader model gives %s" % (c["name"], c["error"]))
        check(API[got] == c["api"], "keystore/reject %r: API error type %s" % (c["name"], c["api"]))
        names.add(c["name"])
    check(len(names) == len(v["cases"]), "keystore/reject: case names are unique")


def check_keystore_nfkc(plain, cache):
    v = load("keystore/password-nfkc")
    versions = node([{"op": "versions"}])[0]
    ok("Node %s, ICU %s, Unicode %s; Python unicodedata %s" % (
        versions["node"], versions["icu"], versions["unicode"], unicodedata.unidata_version))
    for c in v["cases"]:
        spellings = c["spellings"]
        check([s.encode().hex() for s in spellings] == c["spellings_utf8"], "%s: UTF-8 of the spellings" % c["name"])
        check(len(set(spellings)) == len(spellings), "%s: spellings differ" % c["name"])
        js = node([{"op": "nfkc", "text": s} for s in spellings])
        check(all(h == c["nfkc_utf8"] for h in js), "%s: Node NFKC" % c["name"])
        py = [unicodedata.normalize("NFKC", s).encode().hex() for s in spellings]
        check(all(h == c["nfkc_utf8"] for h in py), "%s: Python unicodedata NFKC" % c["name"])
        f = bytes.fromhex(c["file"])
        check(f[23:39].hex() == c["salt"] and f[40:64].hex() == c["nonce"], "%s: salt and nonce" % c["name"])
        for s in spellings:
            check(reader(f, s, cache) == plain, "%s: %r opens the file" % (c["name"], s))
    for w in v["writer_refuses"]:
        check(w["password"].encode().hex() == w["password_utf8"], "%s: UTF-8 of the password" % w["name"])
        cats = [unicodedata.category(ch) for ch in w["password"]]
        check(any(cat in ("Cn", "Co") for cat in cats), "%s: a code point of category Cn or Co" % w["name"])
        check(w["error"] == "UnassignedCharacter" and API[w["error"]] == w["api"], "%s: invalid_request" % w["name"])
    r = v["reader_accepts"]
    pw = unicodedata.normalize("NFKC", r["password"]).encode()
    check(pw.hex() == r["nfkc_utf8"] and r["password"].encode().hex() == r["password_utf8"], "%s: password bytes" % r["name"])
    salt, nonce = bytes.fromhex(r["salt"]), bytes.fromhex(r["nonce"])
    header = (b"NISCOA-KS\x01\x01" + struct.pack(">III", v["m_kib"], v["t"], v["p"]) + salt + b"\x01" + nonce
              + struct.pack(">I", 37))
    key = bytes.fromhex(node([{"op": "argon2id", "password": pw.hex(), "salt": salt.hex(),
                                "m_kib": v["m_kib"], "t": v["t"], "p": v["p"]}])[0])
    subkey, n12 = xchacha_parts(key, nonce)
    sealed = node([{"op": "encrypt", "key": subkey.hex(), "nonce": n12.hex(), "aad": header.hex(), "pt": plain.hex()}])[0]
    check((header + bytes.fromhex(sealed)).hex() == r["file"], "%s: file rebuilt with Node" % r["name"])
    check(reader(bytes.fromhex(r["file"]), r["password"], cache) == plain, "%s: opens in the reader model" % r["name"])


def main():
    check_derive()
    check_bip39()
    check_hchacha_on_the_draft()
    cache = {}
    kat, key, plain = check_keystore_decrypt(cache)
    check_keystore_reject(kat, key, cache)
    check_keystore_nfkc(plain, cache)
    print("all checks passed")


if __name__ == "__main__":
    main()
