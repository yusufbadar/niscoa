//! Refusal reasons (PROTOCOL 7.4, 8.5, 8.9, 9.5, 10.2, 10.4, 10.6, 10.8 and 10.9, API 1.8).

use core::fmt;

/// One variant per refusal reason named in PROTOCOL.md.
///
/// [`Reason::as_str`] returns the PROTOCOL spelling. JSON is that text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The bytes or the JSON are not a canonical encoding (PROTOCOL 7.4).
    Malformed,
    /// A version field holds a version this protocol does not define (PROTOCOL 7.4).
    UnsupportedVersion,
    /// The object names another chain id (PROTOCOL 8.5).
    WrongChain,
    /// The transaction has expired, or it has no expiry under `Recovery` auth (PROTOCOL 8.5).
    Expired,
    /// This auth kind may not carry this payload (PROTOCOL 8.4).
    AuthNotAllowed,
    /// This sender may not send this payload (PROTOCOL 8.4).
    SenderNotAllowed,
    /// `Register` for an account that is registered (PROTOCOL 8.5).
    AlreadyRegistered,
    /// The account is not registered (PROTOCOL 8.5).
    NotRegistered,
    /// The nonce is not the next nonce of the account (PROTOCOL 8.5).
    BadNonce,
    /// The recovery key does not match the recovery commitment of the account (PROTOCOL 8.5).
    RecoveryKeyMismatch,
    /// A signature does not verify (PROTOCOL 8.5).
    InvalidSignature,
    /// A balance, nonce or generation would not fit its type (PROTOCOL 8.5).
    Overflow,
    /// A public key is not well-formed (PROTOCOL 3.4).
    InvalidKey,
    /// The address is not the one the keys give (PROTOCOL 8.5, rule R2).
    AddressMismatch,
    /// The asset is not in the chain parameters (PROTOCOL 8.5).
    UnknownAsset,
    /// The amount is 0 (PROTOCOL 8.5).
    ZeroAmount,
    /// The recipient is the sender or the sequencer (PROTOCOL 8.5).
    InvalidRecipient,
    /// The balance is below the amount (PROTOCOL 8.5).
    InsufficientBalance,
    /// A rotation keeps the stored key or commitment (PROTOCOL 8.5, rule K2).
    KeyUnchanged,
    /// A recovery rotation expires more than `MAX_RECOVERY_TTL_MS` after block time (PROTOCOL 8.5, rule K3).
    ExpiryTooFar,
    /// The amount is not the `faucet_amount` of the asset (PROTOCOL 8.5).
    WrongFaucetAmount,
    /// The market is not in the chain parameters (PROTOCOL 8.5).
    UnknownMarket,
    /// A `Settle` has no fills (PROTOCOL 8.5).
    EmptySettle,
    /// A fill breaks a rule of its market (PROTOCOL 8.5).
    InvalidFill,
    /// The link scheme does not fit the legacy id (PROTOCOL 9.4).
    LinkSchemeMismatch,
    /// The origin is not in `ChainParams.link_origins` (PROTOCOL 9.5).
    LinkOriginNotAllowed,
    /// The link times break rule L3 (PROTOCOL 9.5).
    LinkTimeInvalid,
    /// The link is issued in the future (PROTOCOL 9.5).
    LinkNotYetValid,
    /// The link has expired (PROTOCOL 9.5).
    LinkExpired,
    /// The link nonce was used before (PROTOCOL 9.5).
    LinkNonceUsed,
    /// A live link exists for the legacy id (PROTOCOL 9.5).
    LinkExists,
    /// The sender holds `MAX_LINKS_PER_ACCOUNT` live links (PROTOCOL 9.5).
    LinkLimit,
    /// The legacy signature does not verify (PROTOCOL 9.4).
    InvalidLegacySignature,
    /// No live link exists for the legacy id (PROTOCOL 9.5).
    LinkNotFound,
    /// The live link belongs to another account (PROTOCOL 9.5).
    NotLinkOwner,
    /// The open names another grant (PROTOCOL 10.2).
    GrantMismatch,
    /// The request time is not within `CLOCK_SKEW_MS` of node time (PROTOCOL 10.2).
    StaleRequest,
    /// The grant is not valid yet (PROTOCOL 10.2).
    GrantNotYetValid,
    /// The grant has expired (PROTOCOL 10.2).
    GrantExpired,
    /// The grant is revoked (PROTOCOL 10.2).
    GrantRevoked,
    /// The session key is bound to another grant (PROTOCOL 10.2).
    SessionKeyReused,
    /// The grant was not opened on this node for this account (PROTOCOL 10.4).
    UnknownGrant,
    /// The intent names another account than its grant (PROTOCOL 10.6).
    AccountMismatch,
    /// The intent has expired (PROTOCOL 10.6).
    IntentExpired,
    /// The intent expires after its grant (PROTOCOL 10.6).
    ExpiryBeyondGrant,
    /// The client id was seen before under this grant (PROTOCOL 10.6).
    DuplicateClientId,
    /// The grant does not allow this market (PROTOCOL 10.6).
    MarketNotAllowed,
    /// The price is not a multiple of the `price_tick` of the market (PROTOCOL 10.6).
    InvalidPrice,
    /// The quantity is not a multiple of `qty_step` or is below `min_qty` (PROTOCOL 10.6).
    InvalidQty,
    /// `post_only` is set with a `tif` other than `Gtc` (PROTOCOL 10.6).
    InvalidOrder,
    /// The grant has no budget for the spend asset (PROTOCOL 10.6).
    NoBudget,
    /// The spend is above the `per_order_max` of the budget (PROTOCOL 10.6).
    PerOrderLimit,
    /// The spend would pass the `limit` of the budget (PROTOCOL 10.6).
    BudgetExhausted,
    /// A post-only order would cross the book (PROTOCOL 10.6).
    PostOnlyWouldCross,
    /// A withdrawal would leave less than open orders reserve (PROTOCOL 10.8).
    ReservedByOrders,
    /// No order with this id belongs to the account (PROTOCOL 10.9).
    OrderNotFound,
    /// The order is not open (PROTOCOL 10.9).
    OrderNotOpen,
}

impl Reason {
    /// Every reason, in the order of the enum.
    pub const ALL: [Self; 57] = [
        Self::Malformed,
        Self::UnsupportedVersion,
        Self::WrongChain,
        Self::Expired,
        Self::AuthNotAllowed,
        Self::SenderNotAllowed,
        Self::AlreadyRegistered,
        Self::NotRegistered,
        Self::BadNonce,
        Self::RecoveryKeyMismatch,
        Self::InvalidSignature,
        Self::Overflow,
        Self::InvalidKey,
        Self::AddressMismatch,
        Self::UnknownAsset,
        Self::ZeroAmount,
        Self::InvalidRecipient,
        Self::InsufficientBalance,
        Self::KeyUnchanged,
        Self::ExpiryTooFar,
        Self::WrongFaucetAmount,
        Self::UnknownMarket,
        Self::EmptySettle,
        Self::InvalidFill,
        Self::LinkSchemeMismatch,
        Self::LinkOriginNotAllowed,
        Self::LinkTimeInvalid,
        Self::LinkNotYetValid,
        Self::LinkExpired,
        Self::LinkNonceUsed,
        Self::LinkExists,
        Self::LinkLimit,
        Self::InvalidLegacySignature,
        Self::LinkNotFound,
        Self::NotLinkOwner,
        Self::GrantMismatch,
        Self::StaleRequest,
        Self::GrantNotYetValid,
        Self::GrantExpired,
        Self::GrantRevoked,
        Self::SessionKeyReused,
        Self::UnknownGrant,
        Self::AccountMismatch,
        Self::IntentExpired,
        Self::ExpiryBeyondGrant,
        Self::DuplicateClientId,
        Self::MarketNotAllowed,
        Self::InvalidPrice,
        Self::InvalidQty,
        Self::InvalidOrder,
        Self::NoBudget,
        Self::PerOrderLimit,
        Self::BudgetExhausted,
        Self::PostOnlyWouldCross,
        Self::ReservedByOrders,
        Self::OrderNotFound,
        Self::OrderNotOpen,
    ];

    /// The PROTOCOL spelling, for example `"bad_nonce"`.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnsupportedVersion => "unsupported_version",
            Self::WrongChain => "wrong_chain",
            Self::Expired => "expired",
            Self::AuthNotAllowed => "auth_not_allowed",
            Self::SenderNotAllowed => "sender_not_allowed",
            Self::AlreadyRegistered => "already_registered",
            Self::NotRegistered => "not_registered",
            Self::BadNonce => "bad_nonce",
            Self::RecoveryKeyMismatch => "recovery_key_mismatch",
            Self::InvalidSignature => "invalid_signature",
            Self::Overflow => "overflow",
            Self::InvalidKey => "invalid_key",
            Self::AddressMismatch => "address_mismatch",
            Self::UnknownAsset => "unknown_asset",
            Self::ZeroAmount => "zero_amount",
            Self::InvalidRecipient => "invalid_recipient",
            Self::InsufficientBalance => "insufficient_balance",
            Self::KeyUnchanged => "key_unchanged",
            Self::ExpiryTooFar => "expiry_too_far",
            Self::WrongFaucetAmount => "wrong_faucet_amount",
            Self::UnknownMarket => "unknown_market",
            Self::EmptySettle => "empty_settle",
            Self::InvalidFill => "invalid_fill",
            Self::LinkSchemeMismatch => "link_scheme_mismatch",
            Self::LinkOriginNotAllowed => "link_origin_not_allowed",
            Self::LinkTimeInvalid => "link_time_invalid",
            Self::LinkNotYetValid => "link_not_yet_valid",
            Self::LinkExpired => "link_expired",
            Self::LinkNonceUsed => "link_nonce_used",
            Self::LinkExists => "link_exists",
            Self::LinkLimit => "link_limit",
            Self::InvalidLegacySignature => "invalid_legacy_signature",
            Self::LinkNotFound => "link_not_found",
            Self::NotLinkOwner => "not_link_owner",
            Self::GrantMismatch => "grant_mismatch",
            Self::StaleRequest => "stale_request",
            Self::GrantNotYetValid => "grant_not_yet_valid",
            Self::GrantExpired => "grant_expired",
            Self::GrantRevoked => "grant_revoked",
            Self::SessionKeyReused => "session_key_reused",
            Self::UnknownGrant => "unknown_grant",
            Self::AccountMismatch => "account_mismatch",
            Self::IntentExpired => "intent_expired",
            Self::ExpiryBeyondGrant => "expiry_beyond_grant",
            Self::DuplicateClientId => "duplicate_client_id",
            Self::MarketNotAllowed => "market_not_allowed",
            Self::InvalidPrice => "invalid_price",
            Self::InvalidQty => "invalid_qty",
            Self::InvalidOrder => "invalid_order",
            Self::NoBudget => "no_budget",
            Self::PerOrderLimit => "per_order_limit",
            Self::BudgetExhausted => "budget_exhausted",
            Self::PostOnlyWouldCross => "post_only_would_cross",
            Self::ReservedByOrders => "reserved_by_orders",
            Self::OrderNotFound => "order_not_found",
            Self::OrderNotOpen => "order_not_open",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
