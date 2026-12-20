// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
//! High-Precision Latency Benchmark & Histogram
//!
//! Measures hot-path latency distribution (p50, p90, p99, p99.9, min, max)
//! for order insertion, matching, and cancellation.

use std::time::Instant;
use limit_order_book::prelude::*;

fn main() {
    const WARMUP_ROUNDS: usize = 10_000;
    const BENCH_ROUNDS: usize = 100_000;

    println!("==========================================================");
    println!("     Limit Order Book - Nanosecond Latency Benchmark      ");
    println!("==========================================================");
    println!("Warmup operations: {}", WARMUP_ROUNDS);
    println!("Benchmark iterations: {}\n", BENCH_ROUNDS);

    let mut book = LimitOrderBook::with_capacity(BENCH_ROUNDS + WARMUP_ROUNDS + 10_000);
    let mut latencies: Vec<u64> = Vec::with_capacity(BENCH_ROUNDS);

    // Warmup
    for id in 1..=WARMUP_ROUNDS as u64 {
        let order = NewOrder::limit(id, Side::Bid, Price::new(1000 + (id % 100)), Quantity::new(10));
        let _ = book.add_order(order);
    }
    for id in 1..=WARMUP_ROUNDS as u64 {
        let _ = book.cancel_order(id);
    }

    // Benchmark: Insert Limit Orders
    let start_total = Instant::now();
    for id in (WARMUP_ROUNDS as u64 + 1)..=(WARMUP_ROUNDS + BENCH_ROUNDS) as u64 {
        let order = NewOrder::limit(id, Side::Bid, Price::new(1000 + (id % 100)), Quantity::new(10));
        let t0 = Instant::now();
        let _ = book.add_order(order);
        let elapsed = t0.elapsed().as_nanos() as u64;
        latencies.push(elapsed);
    }
    let total_duration = start_total.elapsed();

    latencies.sort_unstable();

    let min = latencies[0];
    let p50 = latencies[BENCH_ROUNDS * 50 / 100];
    let p90 = latencies[BENCH_ROUNDS * 90 / 100];
    let p99 = latencies[BENCH_ROUNDS * 99 / 100];
    let p999 = latencies[BENCH_ROUNDS * 999 / 1000];
    let max = latencies[BENCH_ROUNDS - 1];
    let sum: u64 = latencies.iter().sum();
    let avg = sum as f64 / BENCH_ROUNDS as f64;
    let ops_sec = (BENCH_ROUNDS as f64 / total_duration.as_secs_f64()) as u64;

    println!("--- Hot-Path Limit Order Placement Latency ---");
    println!("  Throughput:  {:>10} ops/sec", ops_sec);
    println!("  Total Time:  {:>10.2?}", total_duration);
    println!("  Average:     {:>10.1} ns", avg);
    println!("  Min:         {:>10} ns", min);
    println!("  Median (p50):{:>10} ns", p50);
    println!("  p90:         {:>10} ns", p90);
    println!("  p99:         {:>10} ns", p99);
    println!("  p99.9:       {:>10} ns", p999);
    println!("  Max:         {:>10} ns", max);

    // Benchmark: Order Cancellation
    latencies.clear();
    let start_cancel = Instant::now();
    for id in (WARMUP_ROUNDS as u64 + 1)..=(WARMUP_ROUNDS + BENCH_ROUNDS) as u64 {
        let t0 = Instant::now();
        let _ = book.cancel_order(id);
        let elapsed = t0.elapsed().as_nanos() as u64;
        latencies.push(elapsed);
    }
    let cancel_total_duration = start_cancel.elapsed();

    latencies.sort_unstable();

    let c_min = latencies[0];
    let c_p50 = latencies[BENCH_ROUNDS * 50 / 100];
    let c_p90 = latencies[BENCH_ROUNDS * 90 / 100];
    let c_p99 = latencies[BENCH_ROUNDS * 99 / 100];
    let c_p999 = latencies[BENCH_ROUNDS * 999 / 1000];
    let c_max = latencies[BENCH_ROUNDS - 1];
    let c_sum: u64 = latencies.iter().sum();
    let c_avg = c_sum as f64 / BENCH_ROUNDS as f64;
    let c_ops_sec = (BENCH_ROUNDS as f64 / cancel_total_duration.as_secs_f64()) as u64;

    println!("\n--- Hot-Path O(1) Cancellation Latency ---");
    println!("  Throughput:  {:>10} ops/sec", c_ops_sec);
    println!("  Total Time:  {:>10.2?}", cancel_total_duration);
    println!("  Average:     {:>10.1} ns", c_avg);
    println!("  Min:         {:>10} ns", c_min);
    println!("  Median (p50):{:>10} ns", c_p50);
    println!("  p90:         {:>10} ns", c_p90);
    println!("  p99:         {:>10} ns", c_p99);
    println!("  p99.9:       {:>10} ns", c_p999);
    println!("  Max:         {:>10} ns", c_max);
    println!("==========================================================");
}
