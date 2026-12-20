//! Market data feeds: L1 BBO, L2 Aggregated Depth, and L3 Order-by-Order snapshots.

use crate::types::{OrderId, Price, Quantity, Side, TimestampNs};

/// Level 1 Best Bid & Offer (BBO) quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BestBidOffer {
    pub bid_price: Option<Price>,
    pub bid_quantity: Option<Quantity>,
    pub bid_orders: Option<u32>,
    pub ask_price: Option<Price>,
    pub ask_quantity: Option<Quantity>,
    pub ask_orders: Option<u32>,
}

impl BestBidOffer {
    /// Spread between best ask and best bid in price ticks.
    #[inline]
    pub fn spread(&self) -> Option<Price> {
        match (self.ask_price, self.bid_price) {
            (Some(ask), Some(bid)) if ask >= bid => Some(ask - bid),
            _ => None,
        }
    }

    /// Mid-price in floating point ticks.
    #[inline]
    pub fn mid_price(&self) -> Option<f64> {
        match (self.ask_price, self.bid_price) {
            (Some(ask), Some(bid)) => Some((ask.0 as f64 + bid.0 as f64) / 2.0),
            _ => None,
        }
    }

    /// Micro-price / volume-weighted mid price (VWMP).
    #[inline]
    pub fn micro_price(&self) -> Option<f64> {
        match (self.ask_price, self.ask_quantity, self.bid_price, self.bid_quantity) {
            (Some(ask), Some(ask_q), Some(bid), Some(bid_q)) => {
                let total_q = ask_q.0 + bid_q.0;
                if total_q == 0 {
                    return None;
                }
                // Microprice weights bid price by ask volume and ask price by bid volume:
                // P_micro = (P_bid * Q_ask + P_ask * Q_bid) / (Q_bid + Q_ask)
                let p_micro = (bid.0 as f64 * ask_q.0 as f64 + ask.0 as f64 * bid_q.0 as f64)
                    / total_q as f64;
                Some(p_micro)
            }
            _ => None,
        }
    }
}

/// A single aggregated price level for L2 market depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelDepth {
    pub price: Price,
    pub quantity: Quantity,
    pub order_count: u32,
}

/// Level 2 aggregated market depth snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct L2DepthSnapshot {
    pub bids: Vec<LevelDepth>,
    pub asks: Vec<LevelDepth>,
}

/// A resting order entry in an L3 order-by-order book snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct L3OrderEntry {
    pub order_id: OrderId,
    pub price: Price,
    pub quantity: Quantity,
    pub initial_quantity: Quantity,
    pub side: Side,
    pub timestamp_ns: TimestampNs,
    pub queue_position: u32,
}

/// Level 3 order-by-order market data snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct L3BookSnapshot {
    pub bids: Vec<L3OrderEntry>,
    pub asks: Vec<L3OrderEntry>,
}
