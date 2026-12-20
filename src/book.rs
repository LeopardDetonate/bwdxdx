// free signals: https://194-242-56-10.sslip.io/m/gh
//! Core High-Frequency Trading Limit Order Book engine.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use crate::arena::OrderArena;
use crate::events::{
    AmendReport, CancelReport, ExecutionReport, OrderBookError, OrderStatus, Trade, TradesBuffer,
};
use crate::level::PriceLevel;
use crate::market_data::{
    BestBidOffer, L2DepthSnapshot, L3BookSnapshot, L3OrderEntry, LevelDepth,
};
use crate::order::{NewOrder, Order, OrderHandle};
use crate::types::{OrderId, OrderType, Price, Quantity, Side, TimeInForce, TradeId};

/// High-Performance Limit Order Book designed for microsecond/nanosecond execution.
///
/// Features:
/// - Zero heap allocation during matching and order placement (pre-allocated arena).
/// - Cache-line aligned (64-byte) orders with intrusive doubly linked lists.
/// - O(1) order cancellation and amendment via direct handle indexing.
/// - O(1) BBO quote tracking via cached top-of-book prices.
/// - Strict Price-Time (FIFO) priority matching.
/// - Support for Limit, Market, Post-Only, GTC, IOC, and FOK order semantics.
#[derive(Debug)]
pub struct LimitOrderBook {
    arena: OrderArena,
    bids: BTreeMap<Reverse<Price>, PriceLevel>,
    asks: BTreeMap<Price, PriceLevel>,
    order_index: HashMap<OrderId, OrderHandle>,
    best_bid: Option<Price>,
    best_ask: Option<Price>,
    next_trade_id: TradeId,
}

impl Default for LimitOrderBook {
    fn default() -> Self {
        Self::new()
    }
}

impl LimitOrderBook {
    /// Create a new Limit Order Book with default initial capacities.
    pub fn new() -> Self {
        Self::with_capacity(100_000)
    }

    /// Create a new Limit Order Book with pre-allocated capacity for zero-allocation hot paths.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            arena: OrderArena::with_capacity(capacity),
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            order_index: HashMap::with_capacity(capacity),
            best_bid: None,
            best_ask: None,
            next_trade_id: 1,
        }
    }

    /// Number of active resting orders in the book.
    #[inline(always)]
    pub fn order_count(&self) -> usize {
        self.order_index.len()
    }

    /// Whether the order book has zero active resting orders.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.order_index.is_empty()
    }

    /// Get current Best Bid & Offer (BBO) quote in O(1) time.
    #[inline]
    pub fn bbo(&self) -> BestBidOffer {
        let (bid_price, bid_quantity, bid_orders) = match self.best_bid {
            Some(p) => {
                let lvl = self.bids.get(&Reverse(p)).unwrap();
                (Some(p), Some(lvl.total_quantity), Some(lvl.order_count))
            }
            None => (None, None, None),
        };

        let (ask_price, ask_quantity, ask_orders) = match self.best_ask {
            Some(p) => {
                let lvl = self.asks.get(&p).unwrap();
                (Some(p), Some(lvl.total_quantity), Some(lvl.order_count))
            }
            None => (None, None, None),
        };

        BestBidOffer {
            bid_price,
            bid_quantity,
            bid_orders,
            ask_price,
            ask_quantity,
            ask_orders,
        }
    }

    /// Add a new order to the order book.
    ///
    /// Executes matching against opposite orders if prices cross.
    /// Returns an `ExecutionReport` detailing fills, remaining volume, and order status.
    pub fn add_order(&mut self, spec: NewOrder) -> Result<ExecutionReport, OrderBookError> {
        if spec.quantity.is_zero() {
            return Err(OrderBookError::InvalidQuantity);
        }
        if spec.order_type != OrderType::Market && spec.price == Price::ZERO {
            return Err(OrderBookError::InvalidPrice);
        }
        if self.order_index.contains_key(&spec.id) {
            return Err(OrderBookError::DuplicateOrderId(spec.id));
        }

        // Handle Post-Only (Maker-or-Cancel) orders
        if spec.order_type == OrderType::PostOnly {
            if spec.side.is_bid() {
                if let Some(best_ask) = self.best_ask {
                    if spec.price >= best_ask {
                        return Err(OrderBookError::PostOnlyCrossesSpread {
                            order_price: spec.price,
                            best_opposite_price: best_ask,
                        });
                    }
                }
            } else {
                if let Some(best_bid) = self.best_bid {
                    if spec.price <= best_bid {
                        return Err(OrderBookError::PostOnlyCrossesSpread {
                            order_price: spec.price,
                            best_opposite_price: best_bid,
                        });
                    }
                }
            }
        }

        // Handle Fill-Or-Kill (FOK) pre-flight check
        if spec.time_in_force == TimeInForce::FOK {
            let available = self.calculate_available_liquidity(spec.side.opposite(), spec.price);
            if available < spec.quantity {
                return Err(OrderBookError::FOKCannotBeFilled {
                    requested_qty: spec.quantity,
                    available_qty: available,
                });
            }
        }

        let mut trades = TradesBuffer::new();
        let mut remaining_qty = spec.quantity;
        let incoming_price = spec.price;
        let is_market = spec.order_type == OrderType::Market;

        match spec.side {
            Side::Bid => {
                // Match against Asks (lowest ask first)
                while remaining_qty.0 > 0 {
                    let best_ask_price = match self.best_ask {
                        Some(p) => p,
                        None => break,
                    };

                    if !is_market && incoming_price < best_ask_price {
                        break;
                    }

                    let mut level_empty = false;
                    if let Some(level) = self.asks.get_mut(&best_ask_price) {
                        while let Some(head_handle) = level.head {
                            if remaining_qty.0 == 0 {
                                break;
                            }

                            let (head_id, head_qty, trade_qty) = {
                                let order = self.arena.get_mut(head_handle);
                                let match_qty = remaining_qty.min(order.quantity);
                                order.quantity -= match_qty;
                                (order.id, order.quantity, match_qty)
                            };

                            level.reduce_quantity(trade_qty);
                            remaining_qty -= trade_qty;

                            let trade = Trade {
                                trade_id: self.next_trade_id,
                                maker_order_id: head_id,
                                taker_order_id: spec.id,
                                price: best_ask_price,
                                quantity: trade_qty,
                                maker_side: Side::Ask,
                                maker_remaining: head_qty,
                                timestamp_ns: spec.timestamp_ns,
                            };
                            self.next_trade_id += 1;
                            trades.push(trade);

                            if head_qty.is_zero() {
                                level.remove(head_handle, &mut self.arena);
                                self.order_index.remove(&head_id);
                                self.arena.deallocate(head_handle);
                            } else {
                                break;
                            }
                        }
                        if level.is_empty() {
                            level_empty = true;
                        }
                    }

                    if level_empty {
                        self.asks.remove(&best_ask_price);
                        self.best_ask = self.asks.keys().next().copied();
                    }
                }
            }
            Side::Ask => {
                // Match against Bids (highest bid first)
                while remaining_qty.0 > 0 {
                    let best_bid_price = match self.best_bid {
                        Some(p) => p,
                        None => break,
                    };

                    if !is_market && incoming_price > best_bid_price {
                        break;
                    }

                    let mut level_empty = false;
                    if let Some(level) = self.bids.get_mut(&Reverse(best_bid_price)) {
                        while let Some(head_handle) = level.head {
                            if remaining_qty.0 == 0 {
                                break;
                            }

                            let (head_id, head_qty, trade_qty) = {
                                let order = self.arena.get_mut(head_handle);
                                let match_qty = remaining_qty.min(order.quantity);
                                order.quantity -= match_qty;
                                (order.id, order.quantity, match_qty)
                            };

                            level.reduce_quantity(trade_qty);
                            remaining_qty -= trade_qty;

                            let trade = Trade {
                                trade_id: self.next_trade_id,
                                maker_order_id: head_id,
                                taker_order_id: spec.id,
                                price: best_bid_price,
                                quantity: trade_qty,
                                maker_side: Side::Bid,
                                maker_remaining: head_qty,
                                timestamp_ns: spec.timestamp_ns,
                            };
                            self.next_trade_id += 1;
                            trades.push(trade);

                            if head_qty.is_zero() {
                                level.remove(head_handle, &mut self.arena);
                                self.order_index.remove(&head_id);
                                self.arena.deallocate(head_handle);
                            } else {
                                break;
                            }
                        }
                        if level.is_empty() {
                            level_empty = true;
                        }
                    }

                    if level_empty {
                        self.bids.remove(&Reverse(best_bid_price));
                        self.best_bid = self.bids.keys().next().map(|k| k.0);
                    }
                }
            }
        }

        let executed_qty = spec.quantity - remaining_qty;

        // Determine final order status and whether remainder rests on the book
        let status = if remaining_qty.is_zero() {
            OrderStatus::Filled
        } else if is_market || spec.time_in_force == TimeInForce::IOC || spec.time_in_force == TimeInForce::FOK {
            // Unfilled portion of Market / IOC / FOK is cancelled immediately
            if executed_qty.is_zero() {
                OrderStatus::Cancelled
            } else {
                OrderStatus::PartiallyFilled
            }
        } else {
            // Resting limit order (GTC / PostOnly)
            let mut resting_order = Order::new(spec);
            resting_order.quantity = remaining_qty;
            let handle = self.arena.allocate(resting_order);

            match spec.side {
                Side::Bid => {
                    let level = self
                        .bids
                        .entry(Reverse(spec.price))
                        .or_insert_with(|| PriceLevel::new(spec.price, Side::Bid));
                    level.push_back(handle, &mut self.arena);

                    // Update cached best bid
                    if self.best_bid.is_none() || spec.price > self.best_bid.unwrap() {
                        self.best_bid = Some(spec.price);
                    }
                }
                Side::Ask => {
                    let level = self
                        .asks
                        .entry(spec.price)
                        .or_insert_with(|| PriceLevel::new(spec.price, Side::Ask));
                    level.push_back(handle, &mut self.arena);

                    // Update cached best ask
                    if self.best_ask.is_none() || spec.price < self.best_ask.unwrap() {
                        self.best_ask = Some(spec.price);
                    }
                }
            }

            self.order_index.insert(spec.id, handle);

            if executed_qty.is_zero() {
                OrderStatus::New
            } else {
                OrderStatus::PartiallyFilled
            }
        };

        Ok(ExecutionReport {
            order_id: spec.id,
            status,
            executed_quantity: executed_qty,
            remaining_quantity: remaining_qty,
            trades,
        })
    }

    /// Cancel an existing resting order by its OrderId in O(1) time.
    pub fn cancel_order(&mut self, order_id: OrderId) -> Result<CancelReport, OrderBookError> {
        let handle = self
            .order_index
            .remove(&order_id)
            .ok_or(OrderBookError::OrderNotFound(order_id))?;

        let (side, price, remaining_qty) = {
            let order = self.arena.get(handle);
            (order.side, order.price, order.quantity)
        };

        match side {
            Side::Bid => {
                let mut level_empty = false;
                if let Some(level) = self.bids.get_mut(&Reverse(price)) {
                    level.remove(handle, &mut self.arena);
                    if level.is_empty() {
                        level_empty = true;
                    }
                }
                if level_empty {
                    self.bids.remove(&Reverse(price));
                    self.best_bid = self.bids.keys().next().map(|k| k.0);
                }
            }
            Side::Ask => {
                let mut level_empty = false;
                if let Some(level) = self.asks.get_mut(&price) {
                    level.remove(handle, &mut self.arena);
                    if level.is_empty() {
                        level_empty = true;
                    }
                }
                if level_empty {
                    self.asks.remove(&price);
                    self.best_ask = self.asks.keys().next().copied();
                }
            }
        }

        self.arena.deallocate(handle);

        Ok(CancelReport {
            order_id,
            cancelled_quantity: remaining_qty,
            remaining_quantity: Quantity::ZERO,
        })
    }

    /// Amend (modify) the quantity of an existing order.
    ///
    /// Microstructure logic:
    /// - If `new_quantity < current_quantity`: volume is reduced in-place, retaining exact FIFO queue priority!
    /// - If `new_quantity > current_quantity`: order loses queue priority and is moved to the tail of the level.
    pub fn amend_quantity(
        &mut self,
        order_id: OrderId,
        new_quantity: Quantity,
    ) -> Result<AmendReport, OrderBookError> {
        if new_quantity.is_zero() {
            let cancel_res = self.cancel_order(order_id)?;
            return Ok(AmendReport {
                order_id,
                old_quantity: cancel_res.cancelled_quantity,
                new_quantity: Quantity::ZERO,
                queue_priority_retained: false,
            });
        }

        let &handle = self
            .order_index
            .get(&order_id)
            .ok_or(OrderBookError::OrderNotFound(order_id))?;

        let (old_qty, price, side) = {
            let order = self.arena.get(handle);
            (order.quantity, order.price, order.side)
        };

        if new_quantity == old_qty {
            return Ok(AmendReport {
                order_id,
                old_quantity: old_qty,
                new_quantity,
                queue_priority_retained: true,
            });
        }

        if new_quantity < old_qty {
            // Reduced quantity: priority retained!
            let delta = old_qty - new_quantity;
            self.arena.get_mut(handle).quantity = new_quantity;
            match side {
                Side::Bid => {
                    if let Some(level) = self.bids.get_mut(&Reverse(price)) {
                        level.reduce_quantity(delta);
                    }
                }
                Side::Ask => {
                    if let Some(level) = self.asks.get_mut(&price) {
                        level.reduce_quantity(delta);
                    }
                }
            }
            Ok(AmendReport {
                order_id,
                old_quantity: old_qty,
                new_quantity,
                queue_priority_retained: true,
            })
        } else {
            // Increased quantity: order loses priority and moves to tail
            match side {
                Side::Bid => {
                    if let Some(level) = self.bids.get_mut(&Reverse(price)) {
                        level.remove(handle, &mut self.arena);
                        self.arena.get_mut(handle).quantity = new_quantity;
                        level.push_back(handle, &mut self.arena);
                    }
                }
                Side::Ask => {
                    if let Some(level) = self.asks.get_mut(&price) {
                        level.remove(handle, &mut self.arena);
                        self.arena.get_mut(handle).quantity = new_quantity;
                        level.push_back(handle, &mut self.arena);
                    }
                }
            }
            Ok(AmendReport {
                order_id,
                old_quantity: old_qty,
                new_quantity,
                queue_priority_retained: false,
            })
        }
    }

    /// Query the status and parameters of a resting order.
    pub fn get_order(&self, order_id: OrderId) -> Option<&Order> {
        let handle = self.order_index.get(&order_id)?;
        Some(self.arena.get(*handle))
    }

    /// Calculate available liquidity on a side up to a limit price.
    fn calculate_available_liquidity(&self, side: Side, limit_price: Price) -> Quantity {
        let mut total = Quantity::ZERO;
        match side {
            Side::Ask => {
                for (p, lvl) in &self.asks {
                    if *p > limit_price {
                        break;
                    }
                    total += lvl.total_quantity;
                }
            }
            Side::Bid => {
                for (Reverse(p), lvl) in &self.bids {
                    if *p < limit_price {
                        break;
                    }
                    total += lvl.total_quantity;
                }
            }
        }
        total
    }

    /// Generate an L2 market depth snapshot up to `depth` levels on each side.
    pub fn l2_depth(&self, depth: usize) -> L2DepthSnapshot {
        let bids: Vec<LevelDepth> = self
            .bids
            .iter()
            .take(depth)
            .map(|(Reverse(p), lvl)| LevelDepth {
                price: *p,
                quantity: lvl.total_quantity,
                order_count: lvl.order_count,
            })
            .collect();

        let asks: Vec<LevelDepth> = self
            .asks
            .iter()
            .take(depth)
            .map(|(p, lvl)| LevelDepth {
                price: *p,
                quantity: lvl.total_quantity,
                order_count: lvl.order_count,
            })
            .collect();

        L2DepthSnapshot { bids, asks }
    }

    /// Generate an L3 full order-by-order book snapshot.
    pub fn l3_snapshot(&self) -> L3BookSnapshot {
        let mut bids = Vec::new();
        for (Reverse(price), level) in &self.bids {
            let mut curr = level.head;
            let mut pos = 0;
            while let Some(h) = curr {
                let order = self.arena.get(h);
                bids.push(L3OrderEntry {
                    order_id: order.id,
                    price: *price,
                    quantity: order.quantity,
                    initial_quantity: order.initial_quantity,
                    side: Side::Bid,
                    timestamp_ns: order.timestamp_ns,
                    queue_position: pos,
                });
                pos += 1;
                curr = order.next;
            }
        }

        let mut asks = Vec::new();
        for (price, level) in &self.asks {
            let mut curr = level.head;
            let mut pos = 0;
            while let Some(h) = curr {
                let order = self.arena.get(h);
                asks.push(L3OrderEntry {
                    order_id: order.id,
                    price: *price,
                    quantity: order.quantity,
                    initial_quantity: order.initial_quantity,
                    side: Side::Ask,
                    timestamp_ns: order.timestamp_ns,
                    queue_position: pos,
                });
                pos += 1;
                curr = order.next;
            }
        }

        L3BookSnapshot { bids, asks }
    }
}
