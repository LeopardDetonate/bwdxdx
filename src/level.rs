//! Price Level FIFO queue with intrusive doubly-linked list.

use crate::arena::OrderArena;
use crate::order::OrderHandle;
use crate::types::{Price, Quantity, Side};

/// A price level in the order book, maintaining a FIFO queue of orders.
/// Insertion, cancellation, and head extraction are all strictly O(1) operations.
#[derive(Debug, Clone)]
pub struct PriceLevel {
    pub price: Price,
    pub side: Side,
    pub total_quantity: Quantity,
    pub order_count: u32,
    pub head: Option<OrderHandle>,
    pub tail: Option<OrderHandle>,
}

impl PriceLevel {
    pub fn new(price: Price, side: Side) -> Self {
        Self {
            price,
            side,
            total_quantity: Quantity::ZERO,
            order_count: 0,
            head: None,
            tail: None,
        }
    }

    /// Append an order to the tail of the FIFO queue (Time priority).
    /// O(1) time complexity.
    #[inline(always)]
    pub fn push_back(&mut self, handle: OrderHandle, arena: &mut OrderArena) {
        let order = arena.get_mut(handle);
        order.next = None;
        order.prev = self.tail;
        self.total_quantity += order.quantity;
        self.order_count += 1;

        if let Some(tail_handle) = self.tail {
            let tail_order = arena.get_mut(tail_handle);
            tail_order.next = Some(handle);
        } else {
            self.head = Some(handle);
        }
        self.tail = Some(handle);
    }

    /// Remove an arbitrary order from the FIFO queue by handle (e.g. on cancellation).
    /// O(1) time complexity.
    #[inline(always)]
    pub fn remove(&mut self, handle: OrderHandle, arena: &mut OrderArena) {
        let (prev, next, qty) = {
            let order = arena.get(handle);
            (order.prev, order.next, order.quantity)
        };

        if let Some(prev_handle) = prev {
            arena.get_mut(prev_handle).next = next;
        } else {
            self.head = next;
        }

        if let Some(next_handle) = next {
            arena.get_mut(next_handle).prev = prev;
        } else {
            self.tail = prev;
        }

        self.total_quantity -= qty;
        self.order_count = self.order_count.saturating_sub(1);

        let order = arena.get_mut(handle);
        order.prev = None;
        order.next = None;
    }

    /// Pop the head order from the FIFO queue (first in line for execution).
    /// O(1) time complexity.
    #[inline(always)]
    pub fn pop_front(&mut self, arena: &mut OrderArena) -> Option<OrderHandle> {
        let head_handle = self.head?;
        self.remove(head_handle, arena);
        Some(head_handle)
    }

    /// Reduce total quantity of the level when an order is partially filled or amended.
    #[inline(always)]
    pub fn reduce_quantity(&mut self, qty: Quantity) {
        self.total_quantity = self.total_quantity.saturating_sub(qty);
    }

    /// Whether this price level has zero orders remaining.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.order_count == 0 || self.head.is_none()
    }
}
