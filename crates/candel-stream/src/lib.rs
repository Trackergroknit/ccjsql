// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Generation III (`v6.1.0` GA): Multi-Exchange Live WebSocket Wire Normalizer,
//! Stateful Time-Stepping Algo `SOR` Execution Runner, Causal Intrabar Tick Replay
//! Synthesizer, and `WebGL2` / `wgpu` Instanced `Float32` Viewport Packer.

pub mod live_sor;
pub mod webgl2_pack;
pub mod ws_parsers;

pub use live_sor::{
    LiveRunnerStatus, LiveSorEngine, LiveSorSnapshotDto, LiveSorStartRequest, LiveSorStepInput,
};
pub use webgl2_pack::{
    expand_candles_to_intrabar_ticks, pack_webgl2_viewport_instances, IntrabarReplayTickDto,
    WebGl2ViewportPackDto,
};
pub use ws_parsers::{parse_exchange_ws_frame, NormalizedTickDto, StreamVenue};

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{generate_synthetic_candles, Candle, Price, Quantity};
    use candel_exec::{ExecAlgoKind, ExecSide};

    #[test]
    fn parses_binance_aggtrade_and_book_ticker_and_depth_frames() {
        let agg_buy = r#"{
            "e": "aggTrade",
            "E": 1760000000100,
            "s": "BTCUSDT",
            "a": 991234,
            "p": "96520.50",
            "q": "0.75000000",
            "T": 1760000000095,
            "m": false,
            "M": true
        }"#;
        let ticks = parse_exchange_ws_frame(agg_buy).expect("valid binance aggTrade");
        assert_eq!(ticks.len(), 1);
        let t = &ticks[0];
        assert_eq!(t.venue, StreamVenue::Binance);
        assert_eq!(t.symbol, "BTCUSDT");
        assert_eq!(t.timestamp_ms, 1_760_000_000_095);
        assert!((t.price - 96_520.50).abs() < 1e-9);
        assert!((t.size - 0.75).abs() < 1e-9);
        assert!(!t.is_buyer_maker);
        assert!((t.signed_cvd_delta - 0.75).abs() < 1e-9);

        let book_ticker = r#"{
            "u": 400900217,
            "s": "ETHUSDT",
            "b": "3200.00",
            "B": "30.0",
            "a": "3201.00",
            "A": "10.0",
            "T": 1760000000200
        }"#;
        let b_ticks = parse_exchange_ws_frame(book_ticker).expect("valid binance bookTicker");
        assert_eq!(b_ticks.len(), 1);
        let bt = &b_ticks[0];
        assert_eq!(bt.venue, StreamVenue::Binance);
        assert_eq!(bt.symbol, "ETHUSDT");
        assert_eq!(bt.best_bid, Some(3_200.0));
        assert_eq!(bt.best_ask, Some(3_201.0));
        // Stoikov micro-price = (3200 * 10 + 3201 * 30) / 40 = 3200.75
        assert!((bt.micro_price.unwrap() - 3_200.75).abs() < 1e-9);
        // Imbalance = (30 - 10) / 40 * 100 = +50.0%
        assert!((bt.book_imbalance_pct.unwrap() - 50.0).abs() < 1e-9);

        let wrapped_depth = r#"{
            "stream": "solusdt@depth5@100ms",
            "data": {
                "lastUpdateId": 1992,
                "bids": [["185.00", "20.0"], ["184.90", "50.0"]],
                "asks": [["185.20", "60.0"], ["185.30", "40.0"]]
            }
        }"#;
        let d_ticks = parse_exchange_ws_frame(wrapped_depth).expect("valid binance partial depth");
        assert_eq!(d_ticks.len(), 1);
        assert_eq!(d_ticks[0].symbol, "SOLUSDT");
        assert!((d_ticks[0].book_imbalance_pct.unwrap() - (-50.0)).abs() < 1e-9);
    }

    #[test]
    fn parses_coinbase_ticker_and_match_with_iso8601_timestamp() {
        let cb_ticker = r#"{
            "type": "ticker",
            "sequence": 37475248783,
            "product_id": "BTC-USD",
            "price": "96480.25",
            "best_bid": "96480.00",
            "best_ask": "96481.00",
            "side": "sell",
            "time": "2026-12-15T12:00:00.250000Z",
            "last_size": "0.40"
        }"#;
        let ticks = parse_exchange_ws_frame(cb_ticker).expect("valid coinbase ticker");
        assert_eq!(ticks.len(), 1);
        let t = &ticks[0];
        assert_eq!(t.venue, StreamVenue::Coinbase);
        assert_eq!(t.symbol, "BTC-USD");
        // 2026-12-15T12:00:00.250Z = 1797336000250 ms
        assert_eq!(t.timestamp_ms, 1_797_336_000_250);
        assert!((t.price - 96_480.25).abs() < 1e-9);
        assert!((t.size - 0.40).abs() < 1e-9);
        assert!(!t.is_buyer_maker);
        assert!((t.signed_cvd_delta - 0.40).abs() < 1e-9);
        assert_eq!(t.best_bid, Some(96_480.0));
        assert_eq!(t.best_ask, Some(96_481.0));
        assert!((t.micro_price.unwrap() - 96_480.5).abs() < 1e-9);

        let cb_match = r#"{
            "type": "match",
            "product_id": "ETH-USD",
            "price": "3210.00",
            "size": "2.50",
            "side": "buy",
            "time": "2026-12-15T12:00:01.000Z"
        }"#;
        let m_ticks = parse_exchange_ws_frame(cb_match).expect("valid coinbase match");
        assert_eq!(m_ticks.len(), 1);
        assert!(m_ticks[0].is_buyer_maker);
        assert!((m_ticks[0].signed_cvd_delta - (-2.50)).abs() < 1e-9);
    }

    #[test]
    fn parses_bybit_v5_public_trade_and_orderbook_frames() {
        let bybit_trades = r#"{
            "topic": "publicTrade.BTCUSDT",
            "type": "snapshot",
            "ts": 1760000001000,
            "data": [
                {"T": 1760000000990, "s": "BTCUSDT", "S": "Buy", "v": "1.25", "p": "96510.0"},
                {"T": 1760000000995, "s": "BTCUSDT", "S": "Sell", "v": "0.50", "p": "96509.5"}
            ]
        }"#;
        let ticks = parse_exchange_ws_frame(bybit_trades).expect("valid bybit publicTrade");
        assert_eq!(ticks.len(), 2);
        assert_eq!(ticks[0].venue, StreamVenue::Bybit);
        assert!(!ticks[0].is_buyer_maker);
        assert!((ticks[0].signed_cvd_delta - 1.25).abs() < 1e-9);
        assert!(ticks[1].is_buyer_maker);
        assert!((ticks[1].signed_cvd_delta - (-0.50)).abs() < 1e-9);

        let bybit_book = r#"{
            "topic": "orderbook.1.SOLUSDT",
            "type": "snapshot",
            "ts": 1760000002000,
            "data": {
                "s": "SOLUSDT",
                "b": [["186.00", "15.0"]],
                "a": [["186.20", "45.0"]]
            }
        }"#;
        let b_ticks = parse_exchange_ws_frame(bybit_book).expect("valid bybit orderbook");
        assert_eq!(b_ticks.len(), 1);
        assert_eq!(b_ticks[0].venue, StreamVenue::Bybit);
        assert_eq!(b_ticks[0].symbol, "SOLUSDT");
        assert_eq!(b_ticks[0].best_bid, Some(186.0));
        assert_eq!(b_ticks[0].best_ask, Some(186.2));
        // (186.0 * 45 + 186.2 * 15) / 60 = 186.05
        assert!((b_ticks[0].micro_price.unwrap() - 186.05).abs() < 1e-9);
        assert!((b_ticks[0].book_imbalance_pct.unwrap() - (-50.0)).abs() < 1e-9);
    }

    #[test]
    fn parses_hyperliquid_l1_trades_and_l2book_frames() {
        let hl_trades = r#"{
            "channel": "trades",
            "data": [
                {"coin": "BTC", "side": "B", "px": "96550.0", "sz": "0.60", "time": 1760000003001},
                {"coin": "BTC", "side": "A", "px": "96548.0", "sz": "0.20", "time": 1760000003005}
            ]
        }"#;
        let ticks = parse_exchange_ws_frame(hl_trades).expect("valid hyperliquid trades");
        assert_eq!(ticks.len(), 2);
        assert_eq!(ticks[0].venue, StreamVenue::Hyperliquid);
        assert_eq!(ticks[0].symbol, "BTC");
        assert!(!ticks[0].is_buyer_maker);
        assert!((ticks[0].signed_cvd_delta - 0.60).abs() < 1e-9);
        assert!(ticks[1].is_buyer_maker);
        assert!((ticks[1].signed_cvd_delta - (-0.20)).abs() < 1e-9);

        let hl_book = r#"{
            "channel": "l2Book",
            "data": {
                "coin": "ETH",
                "time": 1760000004000,
                "levels": [
                    [{"px": "3220.0", "sz": "40.0", "n": 4}],
                    [{"px": "3221.0", "sz": "10.0", "n": 2}]
                ]
            }
        }"#;
        let b_ticks = parse_exchange_ws_frame(hl_book).expect("valid hyperliquid l2Book");
        assert_eq!(b_ticks.len(), 1);
        assert_eq!(b_ticks[0].venue, StreamVenue::Hyperliquid);
        assert_eq!(b_ticks[0].symbol, "ETH");
        assert!((b_ticks[0].micro_price.unwrap() - 3_220.8).abs() < 1e-9);
        assert!((b_ticks[0].book_imbalance_pct.unwrap() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn ws_parser_handles_heartbeats_synthetic_pulse_and_rejects_malformed_json() {
        let ack = r#"{"channel":"subscriptionResponse","data":{"method":"subscribe"}}"#;
        assert!(parse_exchange_ws_frame(ack).unwrap().is_empty());

        let pulse = NormalizedTickDto {
            venue: StreamVenue::SyntheticPulse,
            symbol: "NASDAQ:NVDA".to_string(),
            timestamp_ms: 1_760_000_005_000,
            price: 145.25,
            size: 50.0,
            is_buyer_maker: false,
            signed_cvd_delta: 50.0,
            best_bid: Some(145.24),
            best_ask: Some(145.26),
            micro_price: Some(145.25),
            book_imbalance_pct: Some(12.5),
        };
        let pulse_json = serde_json::to_string(&pulse).unwrap();
        let reparsed = parse_exchange_ws_frame(&pulse_json).unwrap();
        assert_eq!(reparsed.len(), 1);
        assert_eq!(reparsed[0].venue, StreamVenue::SyntheticPulse);

        assert!(parse_exchange_ws_frame("").is_err());
        assert!(parse_exchange_ws_frame("{not_json").is_err());
        assert!(parse_exchange_ws_frame(r#"{"foo":"bar"}"#).is_err());
    }

    #[test]
    fn live_sor_engine_full_lifecycle_transitions_to_completed() {
        let candles = generate_synthetic_candles(80, 96_500.0, 60);
        let req = LiveSorStartRequest {
            symbol: "BINANCE:BTCUSDT".to_string(),
            algo: ExecAlgoKind::Twap,
            side: ExecSide::Buy,
            target_notional_usd: 400_000.0,
            horizon_slices: 8,
            urgency: 1.0,
            max_pov_pct: 15.0,
            execution_target: "binance_testnet".to_string(),
        };

        let mut engine = LiveSorEngine::start(&req, &candles).expect("engine starts");
        let init_snap = engine.snapshot();
        assert_eq!(init_snap.status, LiveRunnerStatus::Running);
        assert_eq!(init_snap.slices_completed, 0);
        assert!((init_snap.completion_pct - 0.0).abs() < 1e-9);

        let crypto_venues = ["Binance", "Bybit v5", "Coinbase", "Hyperliquid L1", "OKX"];
        for idx in 0..8 {
            let live_px = init_snap.arrival_mid_price * (1.0 + 0.0001 * idx as f64);
            let snap = engine
                .step(&LiveSorStepInput {
                    live_price: live_px,
                    live_bid: Some(live_px - 1.5),
                    live_ask: Some(live_px + 1.5),
                    bar_volume: 120.0,
                    ofi_imbalance: 0.05,
                })
                .expect("step succeeds");

            assert_eq!(snap.slices_completed, idx + 1);
            let last = snap.last_slice.as_ref().expect("last slice present");
            assert!(crypto_venues.contains(&last.venue.as_str()));

            if idx < 7 {
                assert_eq!(snap.status, LiveRunnerStatus::Running);
            } else {
                assert_eq!(snap.status, LiveRunnerStatus::Completed);
                assert!((snap.completion_pct - 100.0).abs() < 1e-9);
                assert!(snap.remaining_qty.abs() < 1e-9);
                assert!(snap.avg_fill_price > 0.0);
                assert!(snap.live_is_bps.is_finite());
                assert_eq!(snap.executed_slices.len(), 8);
            }
        }
    }

    #[test]
    fn live_sor_pause_resume_and_abort_controls() {
        let candles = generate_synthetic_candles(60, 150.0, 60);
        let req = LiveSorStartRequest {
            symbol: "NASDAQ:NVDA".to_string(),
            algo: ExecAlgoKind::Vwap,
            side: ExecSide::Sell,
            target_notional_usd: 150_000.0,
            horizon_slices: 6,
            urgency: 1.2,
            max_pov_pct: 12.0,
            execution_target: "alpaca_paper".to_string(),
        };

        let mut engine = LiveSorEngine::start(&req, &candles).unwrap();
        let step_in = LiveSorStepInput {
            live_price: 150.0,
            live_bid: Some(149.98),
            live_ask: Some(150.02),
            bar_volume: 25_000.0,
            ofi_imbalance: 0.0,
        };

        let s1 = engine.step(&step_in).unwrap();
        assert_eq!(s1.slices_completed, 1);
        assert_eq!(s1.status, LiveRunnerStatus::Running);

        // Pause freezes slice execution
        let paused = engine.set_paused(true);
        assert_eq!(paused.status, LiveRunnerStatus::Paused);
        let while_paused = engine.step(&step_in).unwrap();
        assert_eq!(while_paused.slices_completed, 1);
        assert_eq!(while_paused.status, LiveRunnerStatus::Paused);

        // Resume allows stepping again
        let resumed = engine.set_paused(false);
        assert_eq!(resumed.status, LiveRunnerStatus::Running);
        let s2 = engine.step(&step_in).unwrap();
        assert_eq!(s2.slices_completed, 2);

        // Abort terminates permanently with remaining inventory preserved
        let aborted = engine.abort();
        assert_eq!(aborted.status, LiveRunnerStatus::Aborted);
        assert!(aborted.remaining_qty > 0.0);
        let after_abort = engine.step(&step_in).unwrap();
        assert_eq!(after_abort.slices_completed, 2);
        assert_eq!(after_abort.status, LiveRunnerStatus::Aborted);
    }

    #[test]
    fn live_sor_almgren_chriss_urgency_and_iex_dlimit_toxicity_routing() {
        let candles = generate_synthetic_candles(80, 180.0, 60);

        let mut low_urg = LiveSorEngine::start(
            &LiveSorStartRequest {
                symbol: "NASDAQ:AAPL".to_string(),
                algo: ExecAlgoKind::AlmgrenChriss,
                side: ExecSide::Buy,
                target_notional_usd: 200_000.0,
                horizon_slices: 10,
                urgency: 0.2,
                ..Default::default()
            },
            &candles,
        )
        .unwrap();

        let mut high_urg = LiveSorEngine::start(
            &LiveSorStartRequest {
                symbol: "NASDAQ:AAPL".to_string(),
                algo: ExecAlgoKind::AlmgrenChriss,
                side: ExecSide::Buy,
                target_notional_usd: 200_000.0,
                horizon_slices: 10,
                urgency: 4.5,
                ..Default::default()
            },
            &candles,
        )
        .unwrap();

        let calm_step = LiveSorStepInput {
            live_price: 180.0,
            live_bid: Some(179.98),
            live_ask: Some(180.02),
            bar_volume: 40_000.0,
            ofi_imbalance: 0.02,
        };

        let low_s0 = low_urg.step(&calm_step).unwrap();
        let high_s0 = high_urg.step(&calm_step).unwrap();
        // Higher Almgren-Chriss urgency strictly front-loads slice 0 quantity
        assert!(high_s0.filled_qty > low_s0.filled_qty);
        assert_eq!(low_s0.ofi_repegs, 0);
        assert!(low_s0.last_slice.as_ref().unwrap().is_maker);

        // Toxic adverse OFI sweep (-0.85 against passive Buy bid) triggers repeg and routes to IEX D-Limit!
        let toxic_step = LiveSorStepInput {
            live_price: 179.60,
            live_bid: Some(179.55),
            live_ask: Some(179.65),
            bar_volume: 40_000.0,
            ofi_imbalance: -0.85,
        };
        let low_s1 = low_urg.step(&toxic_step).unwrap();
        let last = low_s1.last_slice.as_ref().unwrap();
        assert!(last.ofi_toxicity_repeg);
        assert!(!last.is_maker);
        assert_eq!(last.venue, "IEX");
        assert_eq!(low_s1.ofi_repegs, 1);
    }

    #[test]
    fn live_sor_pov_cap_and_iceberg_schedule_conservation() {
        let candles = generate_synthetic_candles(32, 100.0, 60);
        let mut pov_engine = LiveSorEngine::start(
            &LiveSorStartRequest {
                symbol: "SOLUSDT".to_string(),
                algo: ExecAlgoKind::Pov,
                side: ExecSide::Buy,
                target_notional_usd: 100_000.0,
                horizon_slices: 4,
                max_pov_pct: 10.0,
                ..Default::default()
            },
            &candles,
        )
        .unwrap();

        for _ in 0..4 {
            let snap = pov_engine
                .step(&LiveSorStepInput {
                    live_price: 100.0,
                    live_bid: Some(99.98),
                    live_ask: Some(100.02),
                    bar_volume: 200.0, // 10% POV cap => at most 20.0 units per slice
                    ofi_imbalance: 0.0,
                })
                .unwrap();
            assert!(snap.last_slice.unwrap().filled_qty <= 20.0 + 1e-9);
        }
        assert_eq!(pov_engine.snapshot().status, LiveRunnerStatus::Completed);

        let mut ice_engine = LiveSorEngine::start(
            &LiveSorStartRequest {
                symbol: "NASDAQ:MSFT".to_string(),
                algo: ExecAlgoKind::Iceberg,
                side: ExecSide::Sell,
                target_notional_usd: 120_000.0,
                horizon_slices: 5,
                ..Default::default()
            },
            &candles,
        )
        .unwrap();
        for _ in 0..5 {
            ice_engine
                .step(&LiveSorStepInput {
                    live_price: 100.0,
                    live_bid: None,
                    live_ask: None,
                    bar_volume: 10_000.0,
                    ofi_imbalance: 0.0,
                })
                .unwrap();
        }
        let ice_snap = ice_engine.snapshot();
        assert_eq!(ice_snap.status, LiveRunnerStatus::Completed);
        assert!((ice_snap.completion_pct - 100.0).abs() < 1e-9);
    }

    #[test]
    fn webgl2_viewport_packer_preserves_exact_extremes_on_120k_candles() {
        let mut candles: Vec<Candle> = (0..120_000)
            .map(|i| {
                let base = 500.0 + ((i as f64) * 0.013).sin() * 45.0;
                Candle {
                    timestamp_ns: 1_760_000_000_000_000_000 + (i as i64) * 60_000_000_000,
                    open: Price::from_f64(base),
                    high: Price::from_f64(base + 2.25),
                    low: Price::from_f64(base - 2.25),
                    close: Price::from_f64(base + 0.50),
                    volume: Quantity::from_f64(100.0 + (i % 50) as f64),
                }
            })
            .collect();

        // Inject needle flash-crash low and needle squeeze high at arbitrary interior indices
        let needle_low_px = 123.50;
        let needle_high_px = 987.25;
        candles[37_419].low = Price::from_f64(needle_low_px);
        candles[91_883].high = Price::from_f64(needle_high_px);

        let pack = pack_webgl2_viewport_instances(&candles, 0, candles.len(), 2_048);
        assert_eq!(pack.total_source_bars, 120_000);
        assert_eq!(pack.visible_start_idx, 0);
        assert_eq!(pack.visible_end_idx, 120_000);
        assert_eq!(pack.instance_count, 2_048);
        assert!(pack.instance_count <= 2_048);
        assert_eq!(pack.decimation_stride, 59);
        assert_eq!(pack.instance_f32_buffer.len(), 2_048 * 8);

        assert!((pack.min_price - needle_low_px).abs() < 1e-9);
        assert!((pack.max_price - needle_high_px).abs() < 1e-9);

        let mut packed_max_high = f32::NEG_INFINITY;
        let mut packed_min_low = f32::INFINITY;
        let mut packed_vol_sum = 0.0_f64;
        for inst in pack.instance_f32_buffer.as_chunks::<8>().0 {
            packed_max_high = packed_max_high.max(inst[2]);
            packed_min_low = packed_min_low.min(inst[3]);
            packed_vol_sum += f64::from(inst[5]);
            assert!(inst[6] == 1.0 || inst[6] == -1.0);
            assert!((0.0..=1.0).contains(&inst[7]));
        }

        assert!((packed_max_high - needle_high_px as f32).abs() < 1e-4);
        assert!((packed_min_low - needle_low_px as f32).abs() < 1e-4);

        let expected_vol_sum: f64 = candles.iter().map(|c| c.volume.to_f64()).sum();
        assert!((packed_vol_sum - expected_vol_sum).abs() / expected_vol_sum < 1e-5);
    }

    #[test]
    fn webgl2_viewport_packer_handles_250k_candles_and_subslice_windows() {
        let mut candles: Vec<Candle> = (0..250_000)
            .map(|i| Candle {
                timestamp_ns: 1_760_000_000_000_000_000 + (i as i64) * 1_000_000_000,
                open: Price::from_f64(1_000.0),
                high: Price::from_f64(1_005.0),
                low: Price::from_f64(995.0),
                close: Price::from_f64(1_001.0),
                volume: Quantity::from_f64(10.0),
            })
            .collect();
        candles[249_999].high = Price::from_f64(1_777.0);
        candles[0].low = Price::from_f64(444.0);

        let pack = pack_webgl2_viewport_instances(&candles, 0, 250_000, 4_096);
        assert_eq!(pack.instance_count, 4_096);
        assert!((pack.max_price - 1_777.0).abs() < 1e-9);
        assert!((pack.min_price - 444.0).abs() < 1e-9);

        let small = pack_webgl2_viewport_instances(&candles, 100, 150, 4_096);
        assert_eq!(small.decimation_stride, 1);
        assert_eq!(small.instance_count, 50);
    }

    #[test]
    fn expand_candles_to_intrabar_ticks_conserves_exact_ohlcv_for_bull_and_bear_bars() {
        let candles = vec![
            // Bullish bar: Open -> Low -> High -> Close
            Candle {
                timestamp_ns: 1_760_000_000_000_000_000,
                open: Price::from_f64(100.00),
                high: Price::from_f64(108.50),
                low: Price::from_f64(97.25),
                close: Price::from_f64(106.75),
                volume: Quantity::from_f64(1_250.5),
            },
            // Bearish bar: Open -> High -> Low -> Close
            Candle {
                timestamp_ns: 1_760_000_060_000_000_000,
                open: Price::from_f64(106.75),
                high: Price::from_f64(109.00),
                low: Price::from_f64(95.125),
                close: Price::from_f64(96.50),
                volume: Quantity::from_f64(2_400.25),
            },
        ];

        // Also verifies clamping < 4 -> 4 and > 16 -> 16
        assert_eq!(expand_candles_to_intrabar_ticks(&candles, 1).len(), 2 * 4);
        assert_eq!(expand_candles_to_intrabar_ticks(&candles, 99).len(), 2 * 16);

        for ticks_per_bar in [4, 7, 12, 16] {
            let expanded = expand_candles_to_intrabar_ticks(&candles, ticks_per_bar);
            assert_eq!(expanded.len(), candles.len() * ticks_per_bar);

            for (bar_idx, orig) in candles.iter().enumerate() {
                let slice = &expanded[bar_idx * ticks_per_bar..(bar_idx + 1) * ticks_per_bar];
                let sum_tick_vol: f64 = slice.iter().map(|t| t.tick_volume).sum();
                assert!((sum_tick_vol - orig.volume.to_f64()).abs() < 1e-6);

                // Causal ordering check: bullish hits low before high; bearish hits high before low
                let low_pos = slice
                    .iter()
                    .position(|t| (t.price - orig.low.to_f64()).abs() < 1e-9)
                    .expect("visits exact low");
                let high_pos = slice
                    .iter()
                    .position(|t| (t.price - orig.high.to_f64()).abs() < 1e-9)
                    .expect("visits exact high");
                if orig.is_bullish() {
                    assert!(low_pos < high_pos);
                } else {
                    assert!(high_pos < low_pos);
                }

                // Final sub-tick partial_candle equals exact original Candle
                let final_tick = &slice[ticks_per_bar - 1];
                assert_eq!(final_tick.sub_tick_index, ticks_per_bar - 1);
                assert_eq!(final_tick.partial_candle, *orig);
            }
        }
    }
}
