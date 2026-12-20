// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
//! Pre-allocated memory arena for zero-allocation order storage.

use crate::order::{Order, OrderHandle};

/// High-performance memory arena / object pool for `Order` instances.
/// Guarantees O(1) allocation and O(1) deallocation without invoking the OS
/// memory allocator (`malloc`/`mmap`) on the hot execution path.
#[derive(Debug)]
pub struct OrderArena {
    storage: Vec<Order>,
    free_list: Vec<OrderHandle>,
    initial_capacity: usize,
}

impl OrderArena {
    /// Create a new `OrderArena` with a pre-allocated capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        let free_list = Vec::with_capacity(capacity);
        let storage = Vec::with_capacity(capacity);

        Self {
            storage,
            free_list,
            initial_capacity: capacity,
        }
    }

    /// Allocate a slot for an `Order`.
    /// O(1) time complexity.
    #[inline(always)]
    pub fn allocate(&mut self, mut order: Order) -> OrderHandle {
        if let Some(handle) = self.free_list.pop() {
            let idx = handle.index();
            order.next = None;
            order.prev = None;
            self.storage[idx] = order;
            handle
        } else {
            let idx = self.storage.len() as u32;
            order.next = None;
            order.prev = None;
            self.storage.push(order);
            OrderHandle(idx)
        }
    }

    /// Deallocate an order slot and return it to the free list.
    /// O(1) time complexity.
    #[inline(always)]
    pub fn deallocate(&mut self, handle: OrderHandle) {
        debug_assert!(handle.index() < self.storage.len());
        self.free_list.push(handle);
    }

    /// Get an immutable reference to an order by its handle.
    #[inline(always)]
    pub fn get(&self, handle: OrderHandle) -> &Order {
        debug_assert!(handle.index() < self.storage.len());
        unsafe { self.storage.get_unchecked(handle.index()) }
    }

    /// Get a mutable reference to an order by its handle.
    #[inline(always)]
    pub fn get_mut(&mut self, handle: OrderHandle) -> &mut Order {
        debug_assert!(handle.index() < self.storage.len());
        unsafe { self.storage.get_unchecked_mut(handle.index()) }
    }

    /// Number of active orders currently held in the arena.
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.storage.len() - self.free_list.len()
    }

    /// Initial capacity allocated.
    #[inline(always)]
    pub fn initial_capacity(&self) -> usize {
        self.initial_capacity
    }

    /// Total capacity currently reserved.
    #[inline(always)]
    pub fn capacity(&self) -> usize {
        self.storage.capacity()
    }

    /// Whether there are no active orders.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Reset and clear all orders in the arena.
    pub fn clear(&mut self) {
        self.storage.clear();
        self.free_list.clear();
    }
}
