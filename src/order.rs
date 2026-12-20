// free signals: https://194-242-56-10.sslip.io/m/gh
//! Cache-aligned Order representation with intrusive doubly-linked list handles.

use crate::types::{OrderId, OrderType, Price, Quantity, Side, TimeInForce, TimestampNs};

/// Fast 32-bit index into the pre-allocated OrderArena.
/// A 32-bit handle supports over 4.2 billion active orders and halves pointer size
/// compared to 64-bit pointers, improving CPU cache utilization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct OrderHandle(pub u32);

impl OrderHandle {
    pub const NULL: OrderHandle = OrderHandle(u32::MAX);

    #[inline(always)]
    pub fn is_null(&self) -> bool {
        self.0 == u32::MAX
    }

    #[inline(always)]
    pub fn index(&self) -> usize {
        self.0 as usize
    }
}

/// Incoming order parameters submitted by a participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewOrder {
    pub id: OrderId,
    pub price: Price,
    pub quantity: Quantity,
    pub side: Side,
    pub order_type: OrderType,
    pub time_in_force: TimeInForce,
    pub timestamp_ns: TimestampNs,
}

impl NewOrder {
    pub fn limit(id: OrderId, side: Side, price: Price, quantity: Quantity) -> Self {
        Self {
            id,
            price,
            quantity,
            side,
            order_type: OrderType::Limit,
            time_in_force: TimeInForce::GTC,
            timestamp_ns: 0,
        }
    }

    pub fn market(id: OrderId, side: Side, quantity: Quantity) -> Self {
        Self {
            id,
            price: if side.is_bid() { Price::MAX } else { Price::ZERO },
            quantity,
            side,
            order_type: OrderType::Market,
            time_in_force: TimeInForce::IOC,
            timestamp_ns: 0,
        }
    }

    pub fn ioc(id: OrderId, side: Side, price: Price, quantity: Quantity) -> Self {
        Self {
            id,
            price,
            quantity,
            side,
            order_type: OrderType::Limit,
            time_in_force: TimeInForce::IOC,
            timestamp_ns: 0,
        }
    }

    pub fn fok(id: OrderId, side: Side, price: Price, quantity: Quantity) -> Self {
        Self {
            id,
            price,
            quantity,
            side,
            order_type: OrderType::Limit,
            time_in_force: TimeInForce::FOK,
            timestamp_ns: 0,
        }
    }

    pub fn post_only(id: OrderId, side: Side, price: Price, quantity: Quantity) -> Self {
        Self {
            id,
            price,
            quantity,
            side,
            order_type: OrderType::PostOnly,
            time_in_force: TimeInForce::GTC,
            timestamp_ns: 0,
        }
    }
}

/// Cache-line aligned (64 bytes) internal order node.
/// Contains intrusive doubly-linked list pointers (`next`, `prev`)
/// eliminating any external node allocations and pointer indirection.
#[repr(C, align(64))]
#[derive(Debug, Clone)]
pub struct Order {
    pub id: OrderId,
    pub price: Price,
    pub quantity: Quantity,
    pub initial_quantity: Quantity,
    pub timestamp_ns: TimestampNs,
    pub next: Option<OrderHandle>,
    pub prev: Option<OrderHandle>,
    pub side: Side,
    pub order_type: OrderType,
    pub time_in_force: TimeInForce,
    pub _reserved: [u8; 5],
}

impl Order {
    #[inline(always)]
    pub fn new(spec: NewOrder) -> Self {
        Self {
            id: spec.id,
            price: spec.price,
            quantity: spec.quantity,
            initial_quantity: spec.quantity,
            timestamp_ns: spec.timestamp_ns,
            next: None,
            prev: None,
            side: spec.side,
            order_type: spec.order_type,
            time_in_force: spec.time_in_force,
            _reserved: [0; 5],
        }
    }

    #[inline(always)]
    pub fn filled_quantity(&self) -> Quantity {
        Quantity(self.initial_quantity.0 - self.quantity.0)
    }

    #[inline(always)]
    pub fn is_filled(&self) -> bool {
        self.quantity.is_zero()
    }
}

const _: () = assert!(core::mem::size_of::<Order>() == 64);
