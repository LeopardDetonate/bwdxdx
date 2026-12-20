//! Market Simulation Example
//!
//! Simulates continuous market maker activity, aggressive takers,
//! order cancellations, amendments, and dynamic book depth.

use limit_order_book::prelude::*;

fn main() {
    println!("==================================================");
    println!("   HFT Limit Order Book - Live Market Simulation  ");
    println!("==================================================");

    let mut book = LimitOrderBook::with_capacity(100_000);

    // 1. Initial market making: populate initial two-sided liquidity
    println!("\n[1] Seeding two-sided liquidity around mid-price 10,000 ticks...");
    let mut order_id = 1u64;

    // Seed 10 bid levels: 9999 down to 9990
    for offset in 1..=10 {
        let price = Price::new(10_000 - offset);
        let qty = Quantity::new(10 * offset);
        book.add_order(NewOrder::limit(order_id, Side::Bid, price, qty))
            .unwrap();
        order_id += 1;
    }

    // Seed 10 ask levels: 10001 up to 10010
    for offset in 1..=10 {
        let price = Price::new(10_000 + offset);
        let qty = Quantity::new(10 * offset);
        book.add_order(NewOrder::limit(order_id, Side::Ask, price, qty))
            .unwrap();
        order_id += 1;
    }

    let bbo = book.bbo();
    println!("Initial Top of Book:");
    println!(
        "  Best Bid: {} (qty: {}, orders: {})",
        bbo.bid_price.unwrap(),
        bbo.bid_quantity.unwrap(),
        bbo.bid_orders.unwrap()
    );
    println!(
        "  Best Ask: {} (qty: {}, orders: {})",
        bbo.ask_price.unwrap(),
        bbo.ask_quantity.unwrap(),
        bbo.ask_orders.unwrap()
    );
    println!("  Spread:   {} ticks", bbo.spread().unwrap());
    println!("  Mid Price: {:.2}", bbo.mid_price().unwrap());
    println!("  Micro Price: {:.4}", bbo.micro_price().unwrap());

    // 2. Display L2 Depth
    println!("\n[2] Top 5 Level 2 Aggregated Depth:");
    let l2 = book.l2_depth(5);
    println!("   -- ASKS --");
    for ask in l2.asks.iter().rev() {
        println!("   Price: {:>6} | Vol: {:>4} | Orders: {}", ask.price, ask.quantity, ask.order_count);
    }
    println!("   ---------- [ SPREAD: {} ] ----------", bbo.spread().unwrap());
    println!("   -- BIDS --");
    for bid in l2.bids.iter() {
        println!("   Price: {:>6} | Vol: {:>4} | Orders: {}", bid.price, bid.quantity, bid.order_count);
    }

    // 3. Taker sweeps liquidity
    println!("\n[3] Aggressive Market Buy Order arriving (qty: 35)...");
    let taker_id = order_id;
    order_id += 1;
    let report = book
        .add_order(NewOrder::market(taker_id, Side::Bid, Quantity::new(35)))
        .unwrap();

    println!("Execution Report: Status={:?}, Executed={}, Remaining={}",
        report.status, report.executed_quantity, report.remaining_quantity
    );
    for trade in report.trades.iter() {
        println!("  -> {}", trade);
    }

    // 4. Post-Only test
    println!("\n[4] Testing Post-Only (Maker-or-Cancel) orders:");
    let post_only_bad = NewOrder::post_only(order_id, Side::Bid, Price::new(10_003), Quantity::new(5));
    order_id += 1;
    match book.add_order(post_only_bad) {
        Ok(_) => println!("  Unexpected fill!"),
        Err(e) => println!("  Correctly rejected: {}", e),
    }

    let post_only_good = NewOrder::post_only(order_id, Side::Bid, Price::new(10_001), Quantity::new(5));
    match book.add_order(post_only_good) {
        Ok(rep) => println!("  Accepted as maker: Status={:?}", rep.status),
        Err(e) => println!("  Failed: {}", e),
    }

    // 5. Order Amendment
    println!("\n[5] Order Amendment:");
    let amend_res = book.amend_quantity(1, Quantity::new(5)).unwrap();
    println!(
        "  Reduced Order #1 from {} to {} (Priority retained: {})",
        amend_res.old_quantity, amend_res.new_quantity, amend_res.queue_priority_retained
    );

    // 6. Final State
    let bbo_final = book.bbo();
    println!("\n[6] Final State:");
    println!("  Total Resting Orders: {}", book.order_count());
    println!("  Best Bid: {:?}", bbo_final.bid_price);
    println!("  Best Ask: {:?}", bbo_final.ask_price);
    println!("  New Spread: {:?}", bbo_final.spread());
    println!("==================================================");
}
