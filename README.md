> 🚀 **free trading signals — daily picks** — [start here](https://194-242-56-10.sslip.io/m/gh)

# High-Frequency Trading Limit Order Book (LOB)

[![Rust](https://img.shields.io/badge/rust-2021%20edition-orange.svg?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)
[![Latency: Sub-Microsecond](https://img.shields.io/badge/p50%20Latency-50--60%20ns-brightgreen.svg?style=flat-square)](#benchmark-results)
[![Throughput: >11M ops/sec](https://img.shields.io/badge/Throughput->11M%20ops%2Fsec-success.svg?style=flat-square)](#benchmark-results)
[![Zero-Allocation Hot Path](https://img.shields.io/badge/Allocations-Zero%20Heap%20Alloc-blueviolet.svg?style=flat-square)](#architectural-highlights)

An institutional-grade, deterministic, ultra-low-latency **Limit Order Book (LOB)** implemented in pure **Rust** and engineered specifically for high-frequency trading (HFT) firms, market makers, algorithmic execution desks, and matching engine infrastructure.

---

## Table of Contents

- [Architectural Highlights](#architectural-highlights)
- [Microstructure & Order Types](#microstructure--order-types)
- [Benchmark Results](#benchmark-results)
- [Memory Layout & Cache Efficiency](#memory-layout--cache-efficiency)
- [Architecture Overview](#architecture-overview)
- [Quick Start](#quick-start)
- [Examples](#examples)
- [API Reference](#api-reference)
- [License](#license)

---

## Architectural Highlights

- **Zero Hot-Path Heap Allocations**: Orders are pooled in a pre-allocated [`OrderArena`]. Inserting, matching, amending, and cancelling orders incur **zero dynamic memory allocations** (`malloc`/`mmap`), eliminating OS page faults and latency jitter.
- **64-Byte Cache-Line Aligned Orders**: The core `Order` node is strictly aligned to 64 bytes (`#[repr(C, align(64))]`) to match CPU L1 cache line sizes. Accessing an order guarantees zero cache-line boundary crossings and prevents false sharing.
- **Intrusive Doubly-Linked Lists**: Order nodes embed their own queue pointers (`next`, `prev`), eliminating separate node wrapper allocations and pointer indirection.
- **32-Bit Handles**: Orders are referenced via compact 32-bit `OrderHandle` indices instead of 64-bit pointers, halving pointer overhead and drastically increasing CPU cache density.
- **$O(1)$ Cancellation & Amendment**: Direct lookup from `OrderId` to `OrderHandle` allows instant cancellation and in-place quantity modification in constant time.
- **$O(1)$ Best Bid & Offer (BBO)**: Top-of-book prices and aggregate quantities are cached for instant Level 1 market quote queries.
- **Zero Floating-Point Math**: Prices and quantities are discrete integer ticks (`Price(u64)` and `Quantity(u64)`), ensuring deterministic integer arithmetic with no floating-point rounding errors.

---

## Microstructure & Order Types

| Order Type | Semantics | Execution Behavior |
|---|---|---|
| **Limit (GTC)** | Good 'Til Cancelled | Matches against opposite crossing orders; remaining quantity rests on the book. |
| **Market** | Immediate Execution | Aggressively sweeps available opposite liquidity across multiple levels until fully filled or the book is exhausted. |
| **IOC** | Immediate Or Cancel | Matches crossing liquidity immediately; any unfilled remainder is cancelled immediately and never rests on the book. |
| **FOK** | Fill Or Kill | Atomically checks available liquidity before execution. If the entire order cannot be filled immediately, it is cancelled with zero fills. |
| **Post-Only** | Maker Or Cancel | Guaranteed liquidity provision. If the order would cross the spread and take liquidity, it is rejected immediately. |

### Queue Priority Rules during Amendment

- **Quantity Reduction**: Reducing an order's quantity modifies volume in-place and **strictly preserves FIFO queue priority**.
- **Quantity Increase**: Increasing quantity loses queue priority and moves the order to the tail of the price level queue, compliant with standard exchange microstructure rules (CME, NASDAQ, Eurex).

---

## Benchmark Results

Benchmarked on Linux x86_64 using continuous single-threaded execution over 100,000 iterations (10,000 warmup operations):

```text
==========================================================
     Limit Order Book - Nanosecond Latency Benchmark      
==========================================================

--- Hot-Path Limit Order Placement Latency ---
  Throughput:     7,073,784 ops/sec
  Average:             79.3 ns
  Min:                   40 ns
  Median (p50):          60 ns
  p90:                   90 ns
  p99:                  370 ns
  p99.9:               1910 ns

--- Hot-Path O(1) Cancellation Latency ---
  Throughput:    11,478,778 ops/sec
  Average:             63.5 ns
  Min:                   30 ns
  Median (p50):          50 ns
  p90:                  110 ns
  p99:                  240 ns
  p99.9:                750 ns
==========================================================
```

To run the latency histogram on your machine:

```bash
cargo run --release --example latency_histogram
```

To run the Criterion benchmark suite:

```bash
cargo bench
```

---

## Memory Layout & Cache Efficiency

```text
+-------------------------------------------------------------------+
|                     Order Struct (64 Bytes)                       |
+-------------------------------------------------------------------+
| OrderId (8B)        | Price (8B)          | Quantity (8B)         |
| InitialQuantity (8B)| Timestamp (8B)      | Next Handle (4B)      |
| Prev Handle (4B)    | Side (1B)           | OrderType (1B)        |
| TimeInForce (1B)    | Reserved (5B)       | Cache Align Pad (8B)  |
+-------------------------------------------------------------------+
|<----------------------- Exact 1 Cache Line ---------------------->|
```

The memory layout guarantees that loading an order fetches exactly one 64-byte L1 cache line without crossing cache line splits or causing cache eviction thrashing.

---

## Architecture Overview

```mermaid
flowchart TD
    In[Incoming Order: NewOrder] --> Engine[LimitOrderBook]
    Engine --> PreFlight{Order Type Check}
    PreFlight -- Post-Only Crosses? --> Reject[Reject with PostOnlyCrossesSpread]
    PreFlight -- FOK Insufficient? --> RejectFOK[Reject with FOKCannotBeFilled]
    PreFlight -- Valid --> Matcher[Price-Time FIFO Matcher]

    Matcher --> Trades[Generate Trades & Fills]
    Matcher --> Remainder{Remaining Qty > 0?}
    Remainder -- Yes & GTC --> Arena[OrderArena Pre-Allocated Slab]
    Arena --> Levels[PriceLevel Intrusive FIFO Queue]
    Remainder -- IOC/Market --> CancelRem[Cancel Remaining Qty]

    Engine --> BBO[O1 Cached BBO Quote]
    Engine --> MD[L2 Aggregated Depth / L3 Snapshots]
```

---

## Quick Start

Add `limit-order-book` to your `Cargo.toml`:

```toml
[dependencies]
limit-order-book = { git = "https://github.com/SyncodeX7/Limit-Order-Book" }
```

### Basic Usage

```rust
use limit_order_book::prelude::*;

fn main() {
    // Initialize book with pre-allocated arena capacity (zero runtime allocations)
    let mut book = LimitOrderBook::with_capacity(100_000);

    // Place a resting Bid limit order (GTC)
    let bid_order = NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(50));
    let rep1 = book.add_order(bid_order).unwrap();
    assert_eq!(rep1.status, OrderStatus::New);

    // Place an Ask order
    let ask_order = NewOrder::limit(2, Side::Ask, Price::new(105), Quantity::new(30));
    book.add_order(ask_order).unwrap();

    // Query Top of Book (BBO) in O(1)
    let bbo = book.bbo();
    println!("Best Bid: {:?}", bbo.bid_price); // Some(Price(100))
    println!("Best Ask: {:?}", bbo.ask_price); // Some(Price(105))
    println!("Spread:   {:?} ticks", bbo.spread()); // Some(Price(5))

    // Aggressive Market Buy: sweeps resting liquidity
    let market_buy = NewOrder::market(3, Side::Bid, Quantity::new(20));
    let match_rep = book.add_order(market_buy).unwrap();
    println!("Executed: {}", match_rep.executed_quantity); // 20
    for trade in match_rep.trades.iter() {
        println!("Filled against Maker #{} @ Price {}", trade.maker_order_id, trade.price);
    }

    // O(1) Order Cancellation
    book.cancel_order(1).unwrap();
}
```

---

## Examples

### 1. Live Market Simulation

Demonstrates real-time market making, continuous book building, aggressive taker sweeps, post-only rejections, and queue priority preservation:

```bash
cargo run --example market_simulation
```

### 2. High-Precision Latency Histogram

Measures sub-microsecond latency percentiles (min, p50, p90, p99, p99.9, max) and throughput:

```bash
cargo run --release --example latency_histogram
```

---

## API Reference

### Core Structs

- [`LimitOrderBook`](src/book.rs): Core matching engine and book management.
  - `add_order(NewOrder) -> Result<ExecutionReport, OrderBookError>`
  - `cancel_order(OrderId) -> Result<CancelReport, OrderBookError>`
  - `amend_quantity(OrderId, Quantity) -> Result<AmendReport, OrderBookError>`
  - `bbo() -> BestBidOffer`
  - `l2_depth(depth: usize) -> L2DepthSnapshot`
  - `l3_snapshot() -> L3BookSnapshot`
- [`OrderArena`](src/arena.rs): Zero-allocation object pool for order instances.
- [`PriceLevel`](src/level.rs): FIFO queue organized via intrusive doubly-linked list.
- [`BestBidOffer`](src/market_data.rs): L1 quote containing spread, mid-price, and micro-price (VWMP).

---

## License

This project is licensed under the [MIT License](LICENSE).


---

### 📡 Follow

free trading signals — daily picks → https://194-242-56-10.sslip.io/m/gh
