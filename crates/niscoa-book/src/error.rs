//! Errors of the book.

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
