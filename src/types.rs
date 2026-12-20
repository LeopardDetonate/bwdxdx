// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
//! Core domain types for high-frequency trading limit order book.

use core::fmt;
use core::ops::{Add, AddAssign, Sub, SubAssign};

/// Side of an order: Bid (Buy) or Ask (Sell).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side {
    Bid = 0,
    Ask = 1,
}

impl Side {
    #[inline(always)]
    pub fn opposite(&self) -> Self {
        match self {
            Side::Bid => Side::Ask,
            Side::Ask => Side::Bid,
        }
    }

    #[inline(always)]
    pub fn is_bid(&self) -> bool {
        matches!(self, Side::Bid)
    }

    #[inline(always)]
    pub fn is_ask(&self) -> bool {
        matches!(self, Side::Ask)
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Side::Bid => write!(f, "BID"),
            Side::Ask => write!(f, "ASK"),
        }
    }
}

/// Order type specifying execution behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OrderType {
    /// Limit order with a specified price ceiling/floor.
    Limit = 0,
    /// Market order that aggressively matches available liquidity.
    Market = 1,
    /// Post-Only / Maker-or-Cancel order. Rejected if it would cross the spread and take liquidity.
    PostOnly = 2,
}

impl fmt::Display for OrderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderType::Limit => write!(f, "LIMIT"),
            OrderType::Market => write!(f, "MARKET"),
            OrderType::PostOnly => write!(f, "POST_ONLY"),
        }
    }
}

/// Time In Force defines the lifetime and fill behavior of an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TimeInForce {
    /// Good 'Til Cancelled: Rests on the book until filled or cancelled.
    GTC = 0,
    /// Immediate Or Cancel: Matches immediately; any remaining unexecuted portion is cancelled.
    IOC = 1,
    /// Fill Or Kill: Entire order must be executed immediately, otherwise completely cancelled.
    FOK = 2,
}

impl fmt::Display for TimeInForce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeInForce::GTC => write!(f, "GTC"),
            TimeInForce::IOC => write!(f, "IOC"),
            TimeInForce::FOK => write!(f, "FOK"),
        }
    }
}

/// Price representation in discrete tick increments or fixed-point integer units.
/// In HFT systems, integer representations are strictly preferred over floats
/// to prevent non-determinism, rounding inaccuracies, and IEEE-754 latency overhead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Price(pub u64);

impl Price {
    pub const ZERO: Price = Price(0);
    pub const MIN: Price = Price(u64::MIN);
    pub const MAX: Price = Price(u64::MAX);

    #[inline(always)]
    pub const fn new(ticks: u64) -> Self {
        Price(ticks)
    }

    #[inline(always)]
    pub const fn as_u64(&self) -> u64 {
        self.0
    }
}

impl From<u64> for Price {
    #[inline(always)]
    fn from(val: u64) -> Self {
        Price(val)
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Add for Price {
    type Output = Self;
    #[inline(always)]
    fn add(self, rhs: Self) -> Self::Output {
        Price(self.0 + rhs.0)
    }
}

impl AddAssign for Price {
    #[inline(always)]
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for Price {
    type Output = Self;
    #[inline(always)]
    fn sub(self, rhs: Self) -> Self::Output {
        Price(self.0 - rhs.0)
    }
}

impl SubAssign for Price {
    #[inline(always)]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

/// Order quantity / volume representation in integer base lots or contracts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Quantity(pub u64);

impl Quantity {
    pub const ZERO: Quantity = Quantity(0);
    pub const MAX: Quantity = Quantity(u64::MAX);

    #[inline(always)]
    pub const fn new(val: u64) -> Self {
        Quantity(val)
    }

    #[inline(always)]
    pub const fn as_u64(&self) -> u64 {
        self.0
    }

    #[inline(always)]
    pub const fn is_zero(&self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub fn saturating_sub(self, rhs: Self) -> Self {
        Quantity(self.0.saturating_sub(rhs.0))
    }
}

impl From<u64> for Quantity {
    #[inline(always)]
    fn from(val: u64) -> Self {
        Quantity(val)
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Add for Quantity {
    type Output = Self;
    #[inline(always)]
    fn add(self, rhs: Self) -> Self::Output {
        Quantity(self.0 + rhs.0)
    }
}

impl AddAssign for Quantity {
    #[inline(always)]
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for Quantity {
    type Output = Self;
    #[inline(always)]
    fn sub(self, rhs: Self) -> Self::Output {
        Quantity(self.0 - rhs.0)
    }
}

impl SubAssign for Quantity {
    #[inline(always)]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

/// Unique Order Identifier.
pub type OrderId = u64;

/// Unique Trade Execution Identifier.
pub type TradeId = u64;

/// Timestamp in nanoseconds.
pub type TimestampNs = u64;
