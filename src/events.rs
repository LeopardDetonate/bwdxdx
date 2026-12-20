//! Execution reports, trade fills, and error definitions.

use crate::types::{OrderId, Price, Quantity, Side, TimestampNs, TradeId};
use core::fmt;

/// Maximum number of trades stored inline without heap allocation.
pub const MAX_INLINE_TRADES: usize = 8;

/// A trade execution event produced when an incoming order matches a resting order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trade {
    pub trade_id: TradeId,
    pub maker_order_id: OrderId,
    pub taker_order_id: OrderId,
    pub price: Price,
    pub quantity: Quantity,
    pub maker_side: Side,
    pub maker_remaining: Quantity,
    pub timestamp_ns: TimestampNs,
}

impl fmt::Display for Trade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TRADE #{} [price={}, qty={}] maker={} ({}), taker={}",
            self.trade_id, self.price, self.quantity, self.maker_order_id, self.maker_side, self.taker_order_id
        )
    }
}

/// Lifecycle status of an order after an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatus {
    /// Accepted and resting on the order book.
    New,
    /// Fully executed.
    Filled,
    /// Partially filled and remaining quantity rests on the book.
    PartiallyFilled,
    /// Cancelled (either user cancelled, IOC remainder cancelled, or FOK abort).
    Cancelled,
    /// Rejected due to policy violation (e.g. Post-Only crossed spread).
    Rejected,
}

/// Zero-allocation buffer for storing trades generated during a match cycle.
#[derive(Debug, Clone)]
pub struct TradesBuffer {
    inline: [Option<Trade>; MAX_INLINE_TRADES],
    overflow: Vec<Trade>,
    count: usize,
}

impl Default for TradesBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TradesBuffer {
    pub const fn new() -> Self {
        Self {
            inline: [None; MAX_INLINE_TRADES],
            overflow: Vec::new(),
            count: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, trade: Trade) {
        if self.count < MAX_INLINE_TRADES {
            self.inline[self.count] = Some(trade);
        } else {
            self.overflow.push(trade);
        }
        self.count += 1;
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.count
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn as_slice(&self) -> Vec<Trade> {
        let mut res = Vec::with_capacity(self.count);
        for i in 0..self.count.min(MAX_INLINE_TRADES) {
            if let Some(t) = self.inline[i] {
                res.push(t);
            }
        }
        if !self.overflow.is_empty() {
            res.extend_from_slice(&self.overflow);
        }
        res
    }

    pub fn iter(&self) -> TradesIter<'_> {
        TradesIter {
            buffer: self,
            index: 0,
        }
    }
}

pub struct TradesIter<'a> {
    buffer: &'a TradesBuffer,
    index: usize,
}

impl<'a> Iterator for TradesIter<'a> {
    type Item = &'a Trade;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.buffer.count {
            return None;
        }
        let current = self.index;
        self.index += 1;
        if current < MAX_INLINE_TRADES {
            self.buffer.inline[current].as_ref()
        } else {
            self.buffer.overflow.get(current - MAX_INLINE_TRADES)
        }
    }
}

/// Execution report detailing the outcome of an order operation.
#[derive(Debug, Clone)]
pub struct ExecutionReport {
    pub order_id: OrderId,
    pub status: OrderStatus,
    pub executed_quantity: Quantity,
    pub remaining_quantity: Quantity,
    pub trades: TradesBuffer,
}

/// Cancellation report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelReport {
    pub order_id: OrderId,
    pub cancelled_quantity: Quantity,
    pub remaining_quantity: Quantity,
}

/// Order amendment report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmendReport {
    pub order_id: OrderId,
    pub old_quantity: Quantity,
    pub new_quantity: Quantity,
    pub queue_priority_retained: bool,
}

/// Errors returned by order book operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderBookError {
    OrderNotFound(OrderId),
    DuplicateOrderId(OrderId),
    InvalidPrice,
    InvalidQuantity,
    PostOnlyCrossesSpread {
        order_price: Price,
        best_opposite_price: Price,
    },
    FOKCannotBeFilled {
        requested_qty: Quantity,
        available_qty: Quantity,
    },
}

impl fmt::Display for OrderBookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderBookError::OrderNotFound(id) => write!(f, "Order {} not found", id),
            OrderBookError::DuplicateOrderId(id) => write!(f, "Order {} already exists", id),
            OrderBookError::InvalidPrice => write!(f, "Order price is invalid (must be > 0)"),
            OrderBookError::InvalidQuantity => write!(f, "Order quantity is invalid (must be > 0)"),
            OrderBookError::PostOnlyCrossesSpread { order_price, best_opposite_price } => {
                write!(
                    f,
                    "Post-Only order at {} crosses best opposite price {}",
                    order_price, best_opposite_price
                )
            }
            OrderBookError::FOKCannotBeFilled { requested_qty, available_qty } => {
                write!(
                    f,
                    "FOK order for {} could only fill {} available",
                    requested_qty, available_qty
                )
            }
        }
    }
}

impl std::error::Error for OrderBookError {}
