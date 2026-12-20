// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion};
use limit_order_book::prelude::*;

fn bench_order_insertion(c: &mut Criterion) {
    let mut group = c.benchmark_group("Order Insertion");

    group.bench_function("insert_limit_order_gtc", |b| {
        let mut book = LimitOrderBook::with_capacity(200_000);
        let mut order_id = 1;

        b.iter_batched(
            || {
                order_id += 1;
                (
                    order_id,
                    Price::new(100 + (order_id % 50)),
                    Quantity::new(10),
                )
            },
            |(id, price, qty)| {
                let order = NewOrder::limit(id, Side::Bid, price, qty);
                black_box(book.add_order(black_box(order)).unwrap());
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_order_cancellation(c: &mut Criterion) {
    let mut group = c.benchmark_group("Order Cancellation");

    group.bench_function("cancel_order_o1", |b| {
        b.iter_batched_ref(
            || {
                let mut book = LimitOrderBook::with_capacity(10_000);
                for id in 1..=1000 {
                    book.add_order(NewOrder::limit(
                        id,
                        Side::Bid,
                        Price::new(100 + (id % 20)),
                        Quantity::new(10),
                    ))
                    .unwrap();
                }
                (book, 500u64)
            },
            |(book, id)| {
                black_box(book.cancel_order(black_box(*id)).unwrap());
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_order_matching(c: &mut Criterion) {
    let mut group = c.benchmark_group("Order Matching");

    group.bench_function("match_market_order_sweep", |b| {
        b.iter_batched_ref(
            || {
                let mut book = LimitOrderBook::with_capacity(10_000);
                // Pre-populate ask levels
                for i in 1..=50 {
                    book.add_order(NewOrder::limit(
                        i,
                        Side::Ask,
                        Price::new(100 + i),
                        Quantity::new(10),
                    ))
                    .unwrap();
                }
                (book, 99999u64)
            },
            |(book, taker_id)| {
                // Taker sweeps 25 units
                let order = NewOrder::market(*taker_id, Side::Bid, Quantity::new(25));
                black_box(book.add_order(black_box(order)).unwrap());
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_order_amendment(c: &mut Criterion) {
    let mut group = c.benchmark_group("Order Amendment");

    group.bench_function("amend_quantity_reduce", |b| {
        b.iter_batched_ref(
            || {
                let mut book = LimitOrderBook::with_capacity(1_000);
                book.add_order(NewOrder::limit(1, Side::Bid, Price::new(100), Quantity::new(50)))
                    .unwrap();
                book
            },
            |book| {
                black_box(book.amend_quantity(1, Quantity::new(25)).unwrap());
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_order_insertion,
    bench_order_cancellation,
    bench_order_matching,
    bench_order_amendment,
);
criterion_main!(benches);
