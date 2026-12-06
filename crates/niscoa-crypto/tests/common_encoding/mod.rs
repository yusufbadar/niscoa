//! Fixtures of the encoding slice: the KAT keys of the primitives slice, one fixed value of every
//! `proto` type, and a decoder for each type by name. Used by `tests/{nce,proto,signing,golden_proto}.rs`.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use niscoa_crypto::nce::{self, Canonical, Decoder, NceError};
use niscoa_crypto::proto::{
    AccountState, AssetSpec, BalanceEntry, BlockHeader, Budget, CancelIntent, ChainId, ChainParams, Faucet,
    Fill, GenesisConfig, GrantId, GrantRevoke, KeyState, LegacyId, LegacyScheme, Link, LinkRecord,
    MarketSpec, NetworkKind, OrderIntent, Payload, RecoveryRotate, Register, SessionGrant, SessionOpen,
    Settle, SignedBlock, SignedGrant, SignedOrder, SignedTx, TradingDeposit, TradingWithdraw, Transfer,
    TxAuth, TxBody, Unlink,
};
use niscoa_crypto::{
    AccountPublicKey, AccountSecret, AccountSignature, Address, Hash32, RecoveryPublicKey, RecoverySecret,
    RecoverySignature, SessionPublicKey, SessionSecret, SessionSignature, recovery_commit,
};
use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side, Tif};

use crate::common::kat_messages::{CHAIN_ID, VALID_UNTIL_MS};
use crate::common::{counting, hex_of, load_vector};

// ---- keys of the frozen KATs ------------------------------------------------------------------

/// The case of a frozen vector of the primitives slice.
fn kat_case(name: &str) -> serde_json::Value {
    load_vector(name)["cases"][0].clone()
}

/// `xi || ed_seed` of `composite/account-kat`.
pub fn account_secret() -> AccountSecret {
    let c = kat_case("composite/account-kat");
    let seed: [u8; 64] = [hex_of(&c, "xi"), hex_of(&c, "ed_seed")]
        .concat()
        .try_into()
        .unwrap();
    AccountSecret::from_seed(&seed)
}

/// The public key stored in `composite/account-kat`.
pub fn account_pk() -> AccountPublicKey {
    AccountPublicKey::from_bytes(&hex_of(&kat_case("composite/account-kat"), "public_key")).unwrap()
}

/// The signature stored in `composite/account-kat`.
pub fn account_kat_sig() -> AccountSignature {
    AccountSignature::from_bytes(&hex_of(&kat_case("composite/account-kat"), "signature")).unwrap()
}

/// `xi || ed_seed` of `composite/session-kat`.
pub fn session_secret() -> SessionSecret {
    let c = kat_case("composite/session-kat");
    let seed: [u8; 64] = [hex_of(&c, "xi"), hex_of(&c, "ed_seed")]
        .concat()
        .try_into()
        .unwrap();
    SessionSecret::from_seed(&seed)
}

/// The public key stored in `composite/session-kat`.
pub fn session_pk() -> SessionPublicKey {
    SessionPublicKey::from_bytes(&hex_of(&kat_case("composite/session-kat"), "public_key")).unwrap()
}

/// The signature stored in `composite/session-kat`.
pub fn session_kat_sig() -> SessionSignature {
    SessionSignature::from_bytes(&hex_of(&kat_case("composite/session-kat"), "signature")).unwrap()
}

/// The seed of `recovery/kat`.
pub fn recovery_secret() -> RecoverySecret {
    let seed: [u8; 96] = hex_of(&kat_case("recovery/kat"), "seed").try_into().unwrap();
    RecoverySecret::from_seed(&seed)
}

/// The public key stored in `recovery/kat`.
pub fn recovery_pk() -> RecoveryPublicKey {
    RecoveryPublicKey::from_bytes(&hex_of(&kat_case("recovery/kat"), "public_key")).unwrap()
}

/// The signature stored in `recovery/kat`.
pub fn recovery_kat_sig() -> RecoverySignature {
    RecoverySignature::from_bytes(&hex_of(&kat_case("recovery/kat"), "signature")).unwrap()
}

/// `recovery_commit` of the recovery KAT key.
pub fn recovery_kat_commit() -> Hash32 {
    recovery_commit(&recovery_pk())
}

/// The address of the account KAT key and the recovery KAT commitment. It is the sequencer of the
/// fixed genesis and the sender of the KAT-derived objects that need a registered account.
pub fn kat_address() -> Address {
    Address::from_keys(&account_pk(), &recovery_kat_commit())
}

// ---- small values ------------------------------------------------------------------------------

/// Suite `0x01`, then 32 bytes `fill` (the example addresses of API 1.9).
pub fn addr(fill: u8) -> Address {
    let mut payload = [fill; 33];
    payload[0] = 0x01;
    Address::from_payload(payload).unwrap()
}

pub fn asset(text: &str) -> AssetId {
    text.parse().unwrap()
}

pub fn market(text: &str) -> MarketId {
    text.parse().unwrap()
}

/// A decimal string in whole units as `Amount`.
pub fn amount(text: &str) -> Amount {
    text.parse().unwrap()
}

pub fn price(text: &str) -> Price {
    text.parse().unwrap()
}

pub fn qty(text: &str) -> Qty {
    text.parse().unwrap()
}

pub fn array<const N: usize>(start: u8) -> [u8; N] {
    counting(start, N).try_into().unwrap()
}

/// `chain_id` of the KAT messages and of every fixture below except the block header: 32 zero
/// bytes.
pub fn kat_chain() -> ChainId {
    Hash32(CHAIN_ID)
}

// ---- genesis -----------------------------------------------------------------------------------

/// The fixed `GenesisConfig` of `nce/genesis-config`: `niscoa-devnet`, `Testnet`, created at
/// 1 796 472 000 000, salt 00..0f, the KAT keys as sequencer, `ChainParams::devnet()`.
pub fn genesis() -> GenesisConfig {
    GenesisConfig {
        version: 1,
        network_name: "niscoa-devnet".to_owned(),
        network_kind: NetworkKind::Testnet,
        created_at_ms: 1_796_472_000_000,
        salt: array(0x00),
        sequencer: kat_address(),
        sequencer_account_pk: account_pk(),
        sequencer_recovery_commit: recovery_kat_commit(),
        params: ChainParams::devnet(),
    }
}

// ---- transactions -----------------------------------------------------------------------------

fn body(account: Address, nonce: u64, valid_until_ms: u64, payload: Payload) -> TxBody {
    TxBody {
        version: 1,
        chain_id: kat_chain(),
        account,
        nonce,
        valid_until_ms,
        payload,
    }
}

/// The body of `composite/account-kat` (`kat_messages::transfer_body`).
pub fn kat_transfer_body() -> TxBody {
    body(
        addr(0x22),
        1,
        VALID_UNTIL_MS,
        Payload::Transfer(Transfer {
            to: addr(0x11),
            asset: asset("NIS"),
            amount: Amount::from_raw(100_000_000),
            memo: "kat".to_owned(),
        }),
    )
}

/// The body of `recovery/kat` (`kat_messages::recovery_rotate_body`).
pub fn kat_recovery_body() -> TxBody {
    body(
        addr(0x22),
        0,
        VALID_UNTIL_MS,
        Payload::RecoveryRotate(RecoveryRotate {
            new_account_pk: account_pk(),
            new_recovery_commit: Some(Hash32([0x44; 32])),
        }),
    )
}

/// The `CancelIntent` of `composite/session-kat` (`kat_messages::cancel_intent`).
pub fn kat_cancel() -> CancelIntent {
    CancelIntent {
        version: 1,
        chain_id: kat_chain(),
        grant_id: Hash32([0x33; 32]),
        order_id: OrderId(42),
        issued_at_ms: 1_796_599_000_000,
    }
}

/// The two fills of the `Settle` fixture.
pub fn fills() -> Vec<Fill> {
    vec![
        Fill {
            maker: addr(0x33),
            taker: addr(0x00),
            taker_side: Side::Bid,
            price: price("1.0002"),
            qty: qty("10"),
            maker_order: OrderId(41),
            taker_order: OrderId(42),
        },
        Fill {
            maker: addr(0x44),
            taker: addr(0x00),
            taker_side: Side::Ask,
            price: price("0.9998"),
            qty: qty("0.01"),
            maker_order: OrderId(43),
            taker_order: OrderId(u64::MAX),
        },
    ]
}

/// The `Link` payload fixture: `SolanaRaw`, the all-zero Solana key of the API examples.
pub fn link_payload() -> Link {
    Link {
        scheme: LegacyScheme::SolanaRaw,
        legacy_id: LegacyId::Solana { pubkey: [0; 32] },
        origin: "http://localhost:8787".to_owned(),
        nonce: array(0x00),
        issued_at_ms: 1_796_472_000_000,
        expires_at_ms: 1_796_472_600_000,
        legacy_sig: counting(0x80, 64),
    }
}

/// One `TxBody` per payload of PROTOCOL 8.4, in tag order, with its name.
///
/// `transfer` is the body of `composite/account-kat` and `recovery_rotate` the body of
/// `recovery/kat`. The sequencer builds `faucet` and `settle` with `valid_until_ms` 0.
pub fn tx_bodies() -> Vec<(&'static str, TxBody)> {
    let sender = kat_address();
    vec![
        (
            "register",
            body(
                sender,
                0,
                VALID_UNTIL_MS,
                Payload::Register(Register {
                    account_pk: account_pk(),
                    recovery_commit: recovery_kat_commit(),
                }),
            ),
        ),
        ("transfer", kat_transfer_body()),
        (
            "link",
            body(sender, 2, VALID_UNTIL_MS, Payload::Link(link_payload())),
        ),
        ("recovery_rotate", kat_recovery_body()),
        (
            "unlink",
            body(
                sender,
                3,
                VALID_UNTIL_MS,
                Payload::Unlink(Unlink {
                    legacy_id: LegacyId::Evm { address: array(0xa0) },
                }),
            ),
        ),
        (
            "trading_deposit",
            body(
                sender,
                4,
                VALID_UNTIL_MS,
                Payload::TradingDeposit(TradingDeposit {
                    asset: asset("USD"),
                    amount: amount("1000"),
                }),
            ),
        ),
        (
            "trading_withdraw",
            body(
                sender,
                5,
                VALID_UNTIL_MS,
                Payload::TradingWithdraw(TradingWithdraw {
                    asset: asset("USD"),
                    amount: amount("250"),
                }),
            ),
        ),
        (
            "faucet",
            body(
                sender,
                0,
                0,
                Payload::Faucet(Faucet {
                    to: addr(0x00),
                    asset: asset("USD"),
                    amount: amount("10000"),
                }),
            ),
        ),
        (
            "settle",
            body(
                sender,
                1,
                0,
                Payload::Settle(Settle {
                    market: market("NIS-USD"),
                    fills: fills(),
                }),
            ),
        ),
    ]
}

/// The KAT transfer with the stored KAT signature: a `SignedTx` with `Composite` auth.
pub fn kat_signed_transfer() -> SignedTx {
    SignedTx {
        body: kat_transfer_body(),
        auth: TxAuth::Composite {
            sig: account_kat_sig(),
        },
    }
}

/// The KAT recovery rotation with the stored KAT signature: a `SignedTx` with `Recovery` auth.
pub fn kat_signed_recovery() -> SignedTx {
    SignedTx {
        body: kat_recovery_body(),
        auth: TxAuth::Recovery {
            recovery_pk: recovery_pk(),
            sig: recovery_kat_sig(),
        },
    }
}

// ---- state -------------------------------------------------------------------------------------

/// An unregistered account with one balance (PROTOCOL 13 `state/account-leaf`, case 1).
pub fn unregistered_account() -> AccountState {
    AccountState {
        address: addr(0x11),
        keys: None,
        nonce: 0,
        recovery_nonce: 0,
        balances: vec![BalanceEntry {
            asset: asset("NIS"),
            main: amount("1"),
            trading: Amount::ZERO,
        }],
    }
}

/// A registered account with two assets. Its `BTC` entry is zero, so it is omitted (PROTOCOL 13
/// `state/account-leaf`, case 2). [`registered_account_with_zero_entry`] keeps it.
pub fn registered_account() -> AccountState {
    AccountState {
        address: kat_address(),
        keys: Some(KeyState {
            account_pk: account_pk(),
            recovery_commit: recovery_kat_commit(),
            account_generation: 0,
            recovery_generation: 0,
        }),
        nonce: 2,
        recovery_nonce: 0,
        balances: vec![
            BalanceEntry {
                asset: asset("NIS"),
                main: amount("1000"),
                trading: amount("10"),
            },
            BalanceEntry {
                asset: asset("USD"),
                main: amount("9000"),
                trading: amount("989.998"),
            },
        ],
    }
}

/// [`registered_account`] with its zero `BTC` entry still in the list. It does not encode.
pub fn registered_account_with_zero_entry() -> AccountState {
    let mut state = registered_account();
    state.balances.insert(
        0,
        BalanceEntry {
            asset: asset("BTC"),
            main: Amount::ZERO,
            trading: Amount::ZERO,
        },
    );
    state
}

/// The BIP-173 example P2WPKH address `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4`.
pub const BIP173_P2WPKH: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";

/// Its witness program (BIP-173 test vectors).
pub fn bip173_program() -> [u8; 20] {
    crate::common::unhex_array("751e76e8199196d454941c45d1b3a323f1433bd6")
}

/// The `LinkRecord` of `state/link-leaf`: a `Bip322Simple` link of the BIP-173 example address.
pub fn link_record() -> LinkRecord {
    LinkRecord {
        legacy_id: LegacyId::BitcoinP2wpkh {
            program: bip173_program(),
        },
        account: kat_address(),
        scheme: LegacyScheme::Bip322Simple,
        origin: "http://localhost:5173".to_owned(),
        nonce: array(0x10),
        issued_at_ms: 1_796_472_000_000,
        expires_at_ms: 1_796_472_600_000,
        legacy_sig: counting(0x40, 108),
        height: 9,
        time_ms: 1_796_472_050_000,
    }
}

// ---- blocks ------------------------------------------------------------------------------------

/// The header of `nce/block-header`: height 1 of the fixed genesis.
pub fn block_header(chain_id: ChainId) -> BlockHeader {
    BlockHeader {
        version: 1,
        chain_id,
        height: 1,
        prev: Hash32(array(0x20)),
        tx_root: Hash32(array(0x40)),
        tx_count: 1,
        state_root: Hash32(array(0x60)),
        time_ms: 1_796_472_001_000,
    }
}

// ---- sessions ----------------------------------------------------------------------------------

/// The grant of `nce/session-grant`: the session KAT key, one hour, `NIS-USD`, budgets in `NIS` and
/// `USD`.
pub fn session_grant() -> SessionGrant {
    SessionGrant {
        version: 1,
        chain_id: kat_chain(),
        account: kat_address(),
        session_pk: session_pk(),
        not_before_ms: 1_796_598_000_000,
        expires_at_ms: 1_796_601_600_000,
        salt: array(0x20),
        markets: vec![market("NIS-USD")],
        budgets: vec![
            Budget {
                asset: asset("NIS"),
                limit: amount("10"),
                per_order_max: amount("1"),
            },
            Budget {
                asset: asset("USD"),
                limit: amount("1000"),
                per_order_max: amount("100"),
            },
        ],
    }
}

pub fn grant_id() -> GrantId {
    session_grant().grant_id().unwrap()
}

pub fn session_open() -> SessionOpen {
    SessionOpen {
        version: 1,
        chain_id: kat_chain(),
        grant_id: grant_id(),
        issued_at_ms: 1_796_598_000_500,
    }
}

/// Revoke-all (no `grant_id`) and revoke-one.
pub fn grant_revokes() -> Vec<(&'static str, GrantRevoke)> {
    let revoke = |grant_id| GrantRevoke {
        version: 1,
        chain_id: kat_chain(),
        account: kat_address(),
        grant_id,
        issued_at_ms: 1_796_599_500_000,
    };
    vec![("all", revoke(None)), ("one", revoke(Some(grant_id())))]
}

/// A resting buy and an immediate post-only sell.
pub fn order_intents() -> Vec<(&'static str, OrderIntent)> {
    let intent = |side, p: &str, q: &str, tif, post_only, client: u8| OrderIntent {
        version: 1,
        chain_id: kat_chain(),
        account: kat_address(),
        grant_id: grant_id(),
        market: market("NIS-USD"),
        side,
        price: price(p),
        qty: qty(q),
        tif,
        post_only,
        client_id: array(client),
        expires_at_ms: 1_796_598_600_000,
    };
    vec![
        (
            "buy_gtc",
            intent(Side::Bid, "1.0002", "10", Tif::Gtc, false, 0x30),
        ),
        (
            "sell_ioc_post_only",
            intent(Side::Ask, "0.9998", "0.01", Tif::Ioc, true, 0x40),
        ),
    ]
}

// ---- decoding by type name ---------------------------------------------------------------------

/// Decodes `bytes` as the type named `ty` and encodes the result again.
///
/// Every type with a NCE form in this crate has a name here. Used by the reject vector, the random
/// input tests and the canonicality property.
pub fn decode_as(ty: &str, bytes: &[u8]) -> Result<Vec<u8>, NceError> {
    fn round<T: Canonical>(bytes: &[u8]) -> Result<Vec<u8>, NceError> {
        let value: T = nce::from_bytes(bytes)?;
        Ok(nce::to_bytes(&value).expect("a decoded value encodes"))
    }
    match ty {
        "bool" => {
            let mut dec = Decoder::new(bytes);
            let v = dec.bool()?;
            dec.finish()?;
            Ok(vec![u8::from(v)])
        }
        "Address" => round::<Address>(bytes),
        "Hash32" => round::<Hash32>(bytes),
        "AssetId" => round::<AssetId>(bytes),
        "MarketId" => round::<MarketId>(bytes),
        "Side" => round::<Side>(bytes),
        "Tif" => round::<Tif>(bytes),
        "Price" => round::<Price>(bytes),
        "Qty" => round::<Qty>(bytes),
        "Amount" => round::<Amount>(bytes),
        "OrderId" => round::<OrderId>(bytes),
        "NetworkKind" => round::<NetworkKind>(bytes),
        "GenesisConfig" => round::<GenesisConfig>(bytes),
        "ChainParams" => round::<ChainParams>(bytes),
        "AssetSpec" => round::<AssetSpec>(bytes),
        "MarketSpec" => round::<MarketSpec>(bytes),
        "TxBody" => round::<TxBody>(bytes),
        "Payload" => round::<Payload>(bytes),
        "Register" => round::<Register>(bytes),
        "Transfer" => round::<Transfer>(bytes),
        "Link" => round::<Link>(bytes),
        "RecoveryRotate" => round::<RecoveryRotate>(bytes),
        "Unlink" => round::<Unlink>(bytes),
        "TradingDeposit" => round::<TradingDeposit>(bytes),
        "TradingWithdraw" => round::<TradingWithdraw>(bytes),
        "Faucet" => round::<Faucet>(bytes),
        "Settle" => round::<Settle>(bytes),
        "Fill" => round::<Fill>(bytes),
        "TxAuth" => round::<TxAuth>(bytes),
        "SignedTx" => round::<SignedTx>(bytes),
        "LegacyScheme" => round::<LegacyScheme>(bytes),
        "LegacyId" => round::<LegacyId>(bytes),
        "LinkRecord" => round::<LinkRecord>(bytes),
        "AccountState" => round::<AccountState>(bytes),
        "KeyState" => round::<KeyState>(bytes),
        "BalanceEntry" => round::<BalanceEntry>(bytes),
        "BlockHeader" => round::<BlockHeader>(bytes),
        "SignedBlock" => round::<SignedBlock>(bytes),
        "SessionGrant" => round::<SessionGrant>(bytes),
        "Budget" => round::<Budget>(bytes),
        "SignedGrant" => round::<SignedGrant>(bytes),
        "SessionOpen" => round::<SessionOpen>(bytes),
        "GrantRevoke" => round::<GrantRevoke>(bytes),
        "OrderIntent" => round::<OrderIntent>(bytes),
        "SignedOrder" => round::<SignedOrder>(bytes),
        "CancelIntent" => round::<CancelIntent>(bytes),
        other => panic!("no decoder for {other}"),
    }
}

/// Every name [`decode_as`] knows.
pub const TYPE_NAMES: &[&str] = &[
    "bool",
    "Address",
    "Hash32",
    "AssetId",
    "MarketId",
    "Side",
    "Tif",
    "Price",
    "Qty",
    "Amount",
    "OrderId",
    "NetworkKind",
    "GenesisConfig",
    "ChainParams",
    "AssetSpec",
    "MarketSpec",
    "TxBody",
    "Payload",
    "Register",
    "Transfer",
    "Link",
    "RecoveryRotate",
    "Unlink",
    "TradingDeposit",
    "TradingWithdraw",
    "Faucet",
    "Settle",
    "Fill",
    "TxAuth",
    "SignedTx",
    "LegacyScheme",
    "LegacyId",
    "LinkRecord",
    "AccountState",
    "KeyState",
    "BalanceEntry",
    "BlockHeader",
    "SignedBlock",
    "SessionGrant",
    "Budget",
    "SignedGrant",
    "SessionOpen",
    "GrantRevoke",
    "OrderIntent",
    "SignedOrder",
    "CancelIntent",
];

/// The `MarketSpec` of the devnet, for tests that change one field.
pub fn devnet_market() -> MarketSpec {
    ChainParams::devnet().markets[0].clone()
}
