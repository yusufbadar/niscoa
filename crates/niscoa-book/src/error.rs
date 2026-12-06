//! Errors of the book and of matching.

/// Why a delta or a snapshot was refused. A refused call changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum BookError {
    /// A `Set` with quantity 0.
    #[error("order quantity is zero")]
    ZeroQty,
    /// A `Set` whose price is zero or negative.
    #[error("order price is not positive")]
    InvalidPrice,
}

/// Why `MatchingBook::cancel_owned` refused. A refused cancel changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum CancelError {
    /// No order with this id rests for this owner: the id is unknown, another owner's, or one of
    /// this owner's orders that already filled or was cancelled. The book keeps only resting
    /// orders, so it cannot tell these apart. The node checks its own order record for PROTOCOL 10.9
    /// steps 8 (`order_not_found`) and 9 (`order_not_open`) before it calls `cancel_owned`.
    #[error("order not found")]
    NotFound,
    /// `IocRemainder` or `SelfTrade`, which only `submit` gives.
    #[error("cancel reason only submit may give")]
    ReasonNotAllowed,
}
