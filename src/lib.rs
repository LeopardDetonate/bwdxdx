// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
//! # Limit Order Book (LOB) for High-Frequency Trading
//!
//! An ultra-low-latency, zero-heap-allocation Limit Order Book designed for
//! mission-critical trading engines, market making systems, and exchange matching engines.
//!
//! ## Architectural Highlights
//!
//! - **Zero Hot-Path Allocations**: Orders are pooled in a pre-allocated [`OrderArena`]. Placing, matching,
//!   amending, and cancelling orders perform zero memory allocations.
//! - **64-Byte Cache-Line Aligned Orders**: The [`Order`] struct is aligned to 64 bytes (`#[repr(C, align(64))]`)
//!   and embeds intrusive doubly-linked list pointers (`next`, `prev`), eliminating node pointer indirection.
//! - **O(1) Cancellation and Amendment**: Direct lookup from [`OrderId`] to [`OrderHandle`] allows immediate
//!   splicing of orders from anywhere in the queue in constant time.
//! - **O(1) BBO Tracking**: Best Bid & Offer quotes and spreads are tracked in $O(1)$ time with top-of-book caching.
//! - **Strict Price-Time Priority**: Enforces exchange-standard FIFO execution at each price level.
//! - **Comprehensive Order Semantics**:
//!   - Limit Orders (Good 'Til Cancelled - GTC)
//!   - Market Orders
//!   - Immediate Or Cancel (IOC)
//!   - Fill Or Kill (FOK)
//!   - Post-Only (Maker-or-Cancel)
//! - **Market Data Support**: Level 1 (BBO, spread, mid-price, micro-price), Level 2 (aggregated depth),
//!   and Level 3 (order-by-order book snapshot).

pub mod arena;
pub mod book;
pub mod events;
pub mod level;
pub mod market_data;
pub mod order;
pub mod types;

pub mod prelude {
    pub use crate::arena::OrderArena;
    pub use crate::book::LimitOrderBook;
    pub use crate::events::{
        AmendReport, CancelReport, ExecutionReport, OrderBookError, OrderStatus, Trade, TradesBuffer,
    };
    pub use crate::level::PriceLevel;
    pub use crate::market_data::{
        BestBidOffer, L2DepthSnapshot, L3BookSnapshot, L3OrderEntry, LevelDepth,
    };
    pub use crate::order::{NewOrder, Order, OrderHandle};
    pub use crate::types::{
        OrderId, OrderType, Price, Quantity, Side, TimeInForce, TimestampNs, TradeId,
    };
}

pub use prelude::*;

#[cfg(test)]
mod tests {
    use super::prelude::*;

    #[test]
    fn test_cache_alignment() {
        assert_eq!(core::mem::size_of::<Order>(), 64);
        assert_eq!(core::mem::align_of::<Order>(), 64);
    }

    #[test]
    fn test_limit_order_placement_and_bbo() {
        let mut book = LimitOrderBook::with_capacity(100);

        // Place Bid at 100
        let rep1 = book
            .add_order(NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();
        assert_eq!(rep1.status, OrderStatus::New);
        assert_eq!(book.order_count(), 1);

        let bbo = book.bbo();
        assert_eq!(bbo.bid_price, Some(Price::new(100)));
        assert_eq!(bbo.bid_quantity, Some(Quantity::new(10)));
        assert_eq!(bbo.bid_orders, Some(1));
        assert_eq!(bbo.ask_price, None);

        // Place Ask at 105
        let rep2 = book
            .add_order(NewOrder::limit(2, Side::Ask, Price::new(105), Quantity::new(5)))
            .unwrap();
        assert_eq!(rep2.status, OrderStatus::New);
        assert_eq!(book.order_count(), 2);

        let bbo = book.bbo();
        assert_eq!(bbo.bid_price, Some(Price::new(100)));
        assert_eq!(bbo.ask_price, Some(Price::new(105)));
        assert_eq!(bbo.spread(), Some(Price::new(5)));
        assert_eq!(bbo.mid_price(), Some(102.5));
    }

    #[test]
    fn test_price_time_fifo_priority_matching() {
        let mut book = LimitOrderBook::with_capacity(100);

        // Place two Ask orders at price 100:
        // Order 1 arrives first for 10 qty
        book.add_order(NewOrder::limit(1, Side::Ask, Price::new(100), Quantity::new(10)))
            .unwrap();
        // Order 2 arrives second for 15 qty
        book.add_order(NewOrder::limit(2, Side::Ask, Price::new(100), Quantity::new(15)))
            .unwrap();

        // Incoming Buy order for 12 qty at price 100
        let rep = book
            .add_order(NewOrder::limit(3, Side::Bid, Price::new(100), Quantity::new(12)))
            .unwrap();

        assert_eq!(rep.status, OrderStatus::Filled);
        assert_eq!(rep.executed_quantity, Quantity::new(12));
        assert_eq!(rep.remaining_quantity, Quantity::new(0));

        let trades = rep.trades.as_slice();
        assert_eq!(trades.len(), 2);

        // First trade: filled order 1 completely (10 qty)
        assert_eq!(trades[0].maker_order_id, 1);
        assert_eq!(trades[0].quantity, Quantity::new(10));
        assert_eq!(trades[0].maker_remaining, Quantity::new(0));

        // Second trade: partially filled order 2 (2 qty)
        assert_eq!(trades[1].maker_order_id, 2);
        assert_eq!(trades[1].quantity, Quantity::new(2));
        assert_eq!(trades[1].maker_remaining, Quantity::new(13));

        // Order 1 is deallocated; Order 2 has 13 remaining
        assert_eq!(book.order_count(), 1);
        let bbo = book.bbo();
        assert_eq!(bbo.ask_quantity, Some(Quantity::new(13)));
    }

    #[test]
    fn test_market_order_sweep_multiple_levels() {
        let mut book = LimitOrderBook::with_capacity(100);

        // Setup ask liquidity at 101, 102, 103
        book.add_order(NewOrder::limit(1, Side::Ask, Price::new(101), Quantity::new(10)))
            .unwrap();
        book.add_order(NewOrder::limit(2, Side::Ask, Price::new(102), Quantity::new(10)))
            .unwrap();
        book.add_order(NewOrder::limit(3, Side::Ask, Price::new(103), Quantity::new(10)))
            .unwrap();

        // Aggressive Market Buy order for 25 units
        let rep = book.add_order(NewOrder::market(4, Side::Bid, Quantity::new(25))).unwrap();

        assert_eq!(rep.status, OrderStatus::Filled);
        assert_eq!(rep.executed_quantity, Quantity::new(25));
        assert_eq!(rep.trades.len(), 3);

        let trades = rep.trades.as_slice();
        assert_eq!(trades[0].price, Price::new(101));
        assert_eq!(trades[0].quantity, Quantity::new(10));

        assert_eq!(trades[1].price, Price::new(102));
        assert_eq!(trades[1].quantity, Quantity::new(10));

        assert_eq!(trades[2].price, Price::new(103));
        assert_eq!(trades[2].quantity, Quantity::new(5));

        // Order 3 remains with 5 units at price 103
        let bbo = book.bbo();
        assert_eq!(bbo.ask_price, Some(Price::new(103)));
        assert_eq!(bbo.ask_quantity, Some(Quantity::new(5)));
    }

    #[test]
    fn test_ioc_order() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Ask, Price::new(100), Quantity::new(10)))
            .unwrap();

        // IOC Buy for 25 units at 100: fills 10, cancels 15
        let rep = book
            .add_order(NewOrder::ioc(2, Side::Bid, Price::new(100), Quantity::new(25)))
            .unwrap();

        assert_eq!(rep.status, OrderStatus::PartiallyFilled);
        assert_eq!(rep.executed_quantity, Quantity::new(10));
        assert_eq!(rep.remaining_quantity, Quantity::new(15));
        // Book should be completely empty (Ask 1 filled, IOC 2 does not rest)
        assert_eq!(book.order_count(), 0);
    }

    #[test]
    fn test_fok_order() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Ask, Price::new(100), Quantity::new(10)))
            .unwrap();

        // FOK Buy for 15 units: only 10 available, should reject immediately without filling
        let res = book.add_order(NewOrder::fok(2, Side::Bid, Price::new(100), Quantity::new(15)));
        assert!(matches!(res, Err(OrderBookError::FOKCannotBeFilled { .. })));

        // Resting Ask 1 should remain untouched
        assert_eq!(book.order_count(), 1);
        let bbo = book.bbo();
        assert_eq!(bbo.ask_quantity, Some(Quantity::new(10)));

        // FOK Buy for 10 units: exactly available, executes fully
        let rep = book
            .add_order(NewOrder::fok(3, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();
        assert_eq!(rep.status, OrderStatus::Filled);
        assert_eq!(book.order_count(), 0);
    }

    #[test]
    fn test_post_only_order() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Ask, Price::new(100), Quantity::new(10)))
            .unwrap();

        // Post-Only Buy at 100 crosses the spread and would take liquidity -> must reject!
        let res = book.add_order(NewOrder::post_only(2, Side::Bid, Price::new(100), Quantity::new(5)));
        assert!(matches!(res, Err(OrderBookError::PostOnlyCrossesSpread { .. })));

        // Post-Only Buy at 99 provides liquidity -> succeeds and rests on book
        let rep = book
            .add_order(NewOrder::post_only(3, Side::Bid, Price::new(99), Quantity::new(5)))
            .unwrap();
        assert_eq!(rep.status, OrderStatus::New);
        assert_eq!(book.order_count(), 2);
    }

    #[test]
    fn test_order_cancellation_o1() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();
        book.add_order(NewOrder::limit(2, Side::Bid, Price::new(100), Quantity::new(20)))
            .unwrap();
        assert_eq!(book.order_count(), 2);

        // Cancel order 1 (head of level)
        let cancel = book.cancel_order(1).unwrap();
        assert_eq!(cancel.cancelled_quantity, Quantity::new(10));
        assert_eq!(book.order_count(), 1);

        // Cancel non-existent order
        let err = book.cancel_order(999);
        assert!(matches!(err, Err(OrderBookError::OrderNotFound(999))));

        // Cancel order 2
        book.cancel_order(2).unwrap();
        assert_eq!(book.order_count(), 0);
        assert_eq!(book.bbo().bid_price, None);
    }

    #[test]
    fn test_amend_quantity_preserves_priority_on_reduction() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(20)))
            .unwrap();
        book.add_order(NewOrder::limit(2, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();

        // Reduce Order 1 quantity: retains priority
        let report = book.amend_quantity(1, Quantity::new(15)).unwrap();
        assert!(report.queue_priority_retained);
        assert_eq!(report.new_quantity, Quantity::new(15));

        // Matching should still fill Order 1 first
        let fill = book
            .add_order(NewOrder::limit(3, Side::Ask, Price::new(100), Quantity::new(5)))
            .unwrap();
        let trades = fill.trades.as_slice();
        assert_eq!(trades[0].maker_order_id, 1);
        assert_eq!(trades[0].quantity, Quantity::new(5));
    }

    #[test]
    fn test_amend_quantity_loses_priority_on_increase() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();
        book.add_order(NewOrder::limit(2, Side::Bid, Price::new(100), Quantity::new(10)))
            .unwrap();

        // Increase Order 1 quantity: loses priority, moves to tail behind Order 2
        let report = book.amend_quantity(1, Quantity::new(20)).unwrap();
        assert!(!report.queue_priority_retained);

        // Matching should now fill Order 2 first!
        let fill = book
            .add_order(NewOrder::limit(3, Side::Ask, Price::new(100), Quantity::new(5)))
            .unwrap();
        let trades = fill.trades.as_slice();
        assert_eq!(trades[0].maker_order_id, 2);
        assert_eq!(trades[0].quantity, Quantity::new(5));
    }

    #[test]
    fn test_market_data_snapshots() {
        let mut book = LimitOrderBook::with_capacity(100);

        book.add_order(NewOrder::limit(1, Side::Bid, Price::new(99), Quantity::new(10)))
            .unwrap();
        book.add_order(NewOrder::limit(2, Side::Bid, Price::new(98), Quantity::new(20)))
            .unwrap();
        book.add_order(NewOrder::limit(3, Side::Ask, Price::new(101), Quantity::new(15)))
            .unwrap();
        book.add_order(NewOrder::limit(4, Side::Ask, Price::new(102), Quantity::new(25)))
            .unwrap();

        // L2 Depth
        let depth = book.l2_depth(5);
        assert_eq!(depth.bids.len(), 2);
        assert_eq!(depth.bids[0].price, Price::new(99));
        assert_eq!(depth.bids[0].quantity, Quantity::new(10));
        assert_eq!(depth.asks.len(), 2);
        assert_eq!(depth.asks[0].price, Price::new(101));

        // L3 Snapshot
        let l3 = book.l3_snapshot();
        assert_eq!(l3.bids.len(), 2);
        assert_eq!(l3.asks.len(), 2);
        assert_eq!(l3.bids[0].order_id, 1);
        assert_eq!(l3.bids[0].queue_position, 0);

        // Micro-price
        let bbo = book.bbo();
        let micro = bbo.micro_price().unwrap();
        // Bid: 99 (q=10), Ask: 101 (q=15)
        // P_micro = (99 * 15 + 101 * 10) / (10 + 15) = (1485 + 1010) / 25 = 2495 / 25 = 99.8
        assert!((micro - 99.8).abs() < 1e-6);
    }
}
