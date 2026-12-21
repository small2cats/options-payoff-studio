use payoff_core::*;

fn make_leg(
    right: OptionRight,
    side: Side,
    strike: f64,
    price: f64,
    ratio: u32,
    tau: f64,
) -> OptionLegSpec {
    OptionLegSpec {
        contract_id: format!("INV-{strike}"),
        right,
        side,
        exercise_style: ExerciseStyle::European,
        strike,
        expiration_iso: "2027-01-05".to_string(),
        time_to_expiry_years: tau,
        ratio,
        multiplier: 100.0,
        cash_in_lieu: 0.0,
        bid: price,
        ask: price,
        entry_price: price,
        implied_volatility: Some(0.20),
    }
}

fn make_pos(legs: Vec<OptionLegSpec>) -> StrategyPosition {
    StrategyPosition {
        symbol: "INV".to_string(),
        spot: 100.0,
        package_quantity: 1,
        option_legs: legs,
        underlying_legs: Vec::new(),
        fill_policy: FillPolicy::CustomEntry,
        ..Default::default()
    }
}

#[test]
fn test_all_35_presets_parity_and_invariants() {
    let chain = demo_market_chain("SPY");
    let presets = [
        StrategyPreset::LongCall,
        StrategyPreset::ShortCall,
        StrategyPreset::LongPut,
        StrategyPreset::ShortPut,
        StrategyPreset::BullCallSpread,
        StrategyPreset::BearPutSpread,
        StrategyPreset::BullPutCreditSpread,
        StrategyPreset::BearCallCreditSpread,
        StrategyPreset::Straddle,
        StrategyPreset::Strangle,
        StrategyPreset::Guts,
        StrategyPreset::Strip,
        StrategyPreset::Strap,
        StrategyPreset::CallButterfly,
        StrategyPreset::BrokenWingButterfly,
        StrategyPreset::Condor,
        StrategyPreset::IronButterfly,
        StrategyPreset::IronCondor,
        StrategyPreset::JadeLizard,
        StrategyPreset::Seagull,
        StrategyPreset::CallRatioBackspread,
        StrategyPreset::PutRatioBackspread,
        StrategyPreset::ChristmasTree,
        StrategyPreset::CoveredCall,
        StrategyPreset::MarriedPut,
        StrategyPreset::Collar,
        StrategyPreset::SyntheticLong,
        StrategyPreset::Conversion,
        StrategyPreset::BoxSpread,
        StrategyPreset::CalendarSpread,
        StrategyPreset::DiagonalSpread,
        StrategyPreset::DoubleDiagonal,
        StrategyPreset::JellyRoll,
        StrategyPreset::Cboe16LegCobStrip,
        StrategyPreset::Floor99LegVolStrip,
    ];
    for p in presets {
        let pos = compose_preset(&chain, p, None, 0).unwrap();
        let sw = sweep_expiration_isolated(&pos);
        for probe in [0.0, 450.0, 580.0, chain.spot, 610.0, 900.0] {
            let fast = evaluate_vertices_at(&sw.vertices, sw.left_slope, probe);
            let oracle = evaluate_naive_expiration(&pos, probe);
            assert!((fast - oracle).abs() < 1e-6, "Preset {:?} failed parity at {probe}", p);
        }
    }
}

#[test]
fn test_empty_position_safe_isolated() {
    let pos = StrategyPosition::default();
    let sw = sweep_expiration_isolated(&pos);
    assert_eq!(sw.net_cash_flow, 0.0);
    assert!(sw.breakevens.is_empty());
    let geom = compute_geometry_isolated(&pos, ViewportRect::default());
    assert!(!geom.expiration_polyline.is_empty());
}

#[test]
fn test_put_call_parity_synthetic_forward_vs_stock() {
    let pos_syn = make_pos(vec![
        make_leg(OptionRight::Call, Side::Long, 100.0, 5.0, 1, 0.25),
        make_leg(OptionRight::Put, Side::Short, 100.0, 5.0, 1, 0.25),
    ]);
    let mut pos_stk = make_pos(vec![]);
    pos_stk.underlying_legs.push(UnderlyingLegSpec {
        symbol: "INV".into(),
        kind: UnderlyingKind::Equity,
        side: Side::Long,
        units: 100.0,
        multiplier: 1.0,
        entry_price: 100.0,
        bid: None,
        ask: None,
    });
    let sw_syn = sweep_expiration_isolated(&pos_syn);
    let sw_stk = sweep_expiration_isolated(&pos_stk);
    for s in [0.0, 50.0, 100.0, 150.0, 300.0] {
        let p1 = evaluate_vertices_at(&sw_syn.vertices, sw_syn.left_slope, s);
        let p2 = evaluate_vertices_at(&sw_stk.vertices, sw_stk.left_slope, s);
        assert!((p1 - p2).abs() < 1e-9);
    }
}

#[test]
fn test_heterogeneous_multipliers_mini_plus_standard_plus_adjusted() {
    let mut l1 = make_leg(OptionRight::Call, Side::Long, 100.0, 4.0, 1, 0.1);
    l1.multiplier = 100.0;
    let mut l2 = make_leg(OptionRight::Call, Side::Short, 105.0, 2.0, 5, 0.1);
    l2.multiplier = 10.0; // Mini options: 5 * 10 = 50 shares short delta above 105
    let pos = make_pos(vec![l1, l2]);
    let sw = sweep_expiration_isolated(&pos);
    // Above 105 slope is +100 - 50 = +50
    assert!((sw.right_slope - 50.0).abs() < 1e-9);
    let p_120 = evaluate_vertices_at(&sw.vertices, sw.left_slope, 120.0);
    assert!((p_120 - ((20.0 - 4.0) * 100.0 - (15.0 - 2.0) * 50.0)).abs() < 1e-6);
}

#[test]
fn test_fill_policy_natural_vs_mid_vs_custom() {
    let mut opt = make_leg(OptionRight::Put, Side::Short, 100.0, 2.50, 1, 0.1);
    opt.bid = 2.10;
    opt.ask = 2.40;
    let mut p_nat = make_pos(vec![opt.clone()]);
    p_nat.fill_policy = FillPolicy::NaturalBidAsk;
    let mut p_mid = make_pos(vec![opt.clone()]);
    p_mid.fill_policy = FillPolicy::Mid;
    let mut p_half = make_pos(vec![opt]);
    p_half.fill_policy = FillPolicy::SpreadFraction(0.5);

    assert!((p_nat.net_cash_flow() - 210.0).abs() < 1e-6);
    assert!((p_mid.net_cash_flow() - 225.0).abs() < 1e-6);
    assert!((p_half.net_cash_flow() - 225.0).abs() < 1e-6);
}

#[test]
fn test_unbounded_signed_call_profit_and_left_breakeven() {
    // Long Put on UnboundedSigned (WTI futures) with strike 5, prem 2 => profit unlimited left, BE at 3.0
    let mut pos = make_pos(vec![make_leg(OptionRight::Put, Side::Long, 5.0, 2.0, 1, 0.1)]);
    pos.spot = 0.0;
    pos.domain_mode = PriceDomainMode::UnboundedSigned;
    let sw = sweep_expiration_isolated(&pos);
    assert_eq!(sw.extrema.max_profit, Extremum::Unlimited);
    assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 3.0 }]);
    // Short Call at strike -5, prem 3 on UnboundedSigned => left ray flat +300, right ray unlimited loss, BE at -2.0
    let mut pos2 = make_pos(vec![make_leg(OptionRight::Call, Side::Short, -5.0, 3.0, 1, 0.1)]);
    pos2.spot = -10.0;
    pos2.domain_mode = PriceDomainMode::UnboundedSigned;
    let sw2 = sweep_expiration_isolated(&pos2);
    assert_eq!(sw2.extrema.max_loss, Extremum::Unlimited);
    assert_eq!(sw2.breakevens, vec![BreakevenEvent::Point { spot: -2.0 }]);
}

#[test]
fn test_venue_checks_across_all_leg_thresholds() {
    let policy = EntitlementPolicy::floor_institutional();
    let make_n_legs = |n: usize| -> StrategyPosition {
        let legs = (0..n)
            .map(|i| make_leg(OptionRight::Call, Side::Long, 100.0 + i as f64, 1.0, 1, 0.1))
            .collect();
        make_pos(legs)
    };

    // 6 legs: all equity option COBs eligible
    let v6 = analyze_venue_isolated(&make_n_legs(6), &policy).unwrap();
    assert!(v6.venues.iter().filter(|v| v.venue_code != "CME_UDS").all(|v| v.status == VenueStatus::EligibleElectronic));

    // 7 legs: PHLX ineligible, ISE/BOX/Cboe/NYSE eligible
    let v7 = analyze_venue_isolated(&make_n_legs(7), &policy).unwrap();
    assert_eq!(v7.venues.iter().find(|v| v.venue_code == "NASDAQ_PHLX").unwrap().status, VenueStatus::IneligibleExceedsLimit);
    assert_eq!(v7.venues.iter().find(|v| v.venue_code == "NASDAQ_ISE").unwrap().status, VenueStatus::EligibleElectronic);

    // 11 legs: ISE ineligible, BOX/Cboe/NYSE eligible
    let v11 = analyze_venue_isolated(&make_n_legs(11), &policy).unwrap();
    assert_eq!(v11.venues.iter().find(|v| v.venue_code == "NASDAQ_ISE").unwrap().status, VenueStatus::IneligibleExceedsLimit);
    assert_eq!(v11.venues.iter().find(|v| v.venue_code == "BOX_COB").unwrap().status, VenueStatus::EligibleElectronic);

    // 13 legs: BOX COB ineligible (max 12), Cboe COB & NYSE eligible
    let v13 = analyze_venue_isolated(&make_n_legs(13), &policy).unwrap();
    assert_eq!(v13.venues.iter().find(|v| v.venue_code == "BOX_COB").unwrap().status, VenueStatus::IneligibleExceedsLimit);
    assert_eq!(v13.venues.iter().find(|v| v.venue_code == "CBOE_COB").unwrap().status, VenueStatus::EligibleElectronic);

    // 17 legs: Cboe COB & NYSE ineligible, Cboe Floor & BOX QOO FloorRequired
    let v17 = analyze_venue_isolated(&make_n_legs(17), &policy).unwrap();
    assert_eq!(v17.venues.iter().find(|v| v.venue_code == "CBOE_COB").unwrap().status, VenueStatus::IneligibleExceedsLimit);
    assert_eq!(v17.venues.iter().find(|v| v.venue_code == "CBOE_FLOOR").unwrap().status, VenueStatus::FloorExecutionRequired);
    assert_eq!(v17.venues.iter().find(|v| v.venue_code == "BOX_QOO").unwrap().status, VenueStatus::FloorExecutionRequired);

    // 101 legs: Cboe Floor ineligible (> 100 max)
    let v101 = analyze_venue_isolated(&make_n_legs(101), &policy).unwrap();
    assert_eq!(v101.venues.iter().find(|v| v.venue_code == "CBOE_FLOOR").unwrap().status, VenueStatus::IneligibleExceedsLimit);
}

#[test]
fn test_cme_uds_futures_40_leg_limit() {
    let chain = demo_market_chain("ES_FUT");
    let mut pos = compose_preset(&chain, StrategyPreset::Straddle, None, 0).unwrap();
    let policy = EntitlementPolicy::floor_institutional();
    let vr = analyze_venue_isolated(&pos, &policy).unwrap();
    assert_eq!(vr.venues.iter().find(|v| v.venue_code == "CME_UDS").unwrap().status, VenueStatus::EligibleElectronic);
    // Add 39 futures legs -> 41 total -> exceeds CME 40 limit
    for i in 0..39 {
        pos.underlying_legs.push(UnderlyingLegSpec {
            symbol: format!("ES-{i}"),
            kind: UnderlyingKind::Future,
            side: Side::Long,
            units: 1.0,
            multiplier: 50.0,
            entry_price: 5955.0,
            bid: None,
            ask: None,
        });
    }
    let vr41 = analyze_venue_isolated(&pos, &policy).unwrap();
    assert_eq!(vr41.venues.iter().find(|v| v.venue_code == "CME_UDS").unwrap().status, VenueStatus::IneligibleExceedsLimit);
}

#[test]
fn test_portfolio_margin_savings_and_broad_index_shocks() {
    let chain = demo_market_chain("SPX");
    let pos = compose_preset(&chain, StrategyPreset::CoveredCall, None, 0).unwrap();
    let policy = EntitlementPolicy::floor_institutional();
    let m = compute_margin_isolated(&pos, &policy).unwrap();
    assert_eq!(m.tims_shock_profile.len(), 10); // BroadIndex 10-point grid
    assert!(m.portfolio_margin < m.reg_t_margin);
    assert!(m.pm_savings_pct > 0.0);
}

#[test]
fn test_what_if_roll_comparison_overlay() {
    let chain = demo_market_chain("SPY");
    let current = compose_preset(&chain, StrategyPreset::BullCallSpread, None, 0).unwrap();
    let mut rolled = current.clone();
    rolled.package_quantity = 2;
    let rep = analyze_strategy(&current, Some(&rolled), ViewportRect::default(), &EntitlementPolicy::floor_institutional()).unwrap();
    let comp = rep.comparison.expect("comparison present");
    assert!((comp.net_cash_flow - 2.0 * rep.net_cash_flow).abs() < 1e-5);
    assert!((comp.delta_net_cash_flow - rep.net_cash_flow).abs() < 1e-5);
    assert!(!rep.chart_geometry.unwrap().comparison_polyline.is_empty());
}

#[test]
fn test_scenario_matrix_horizon_and_vol() {
    let chain = demo_market_chain("SPY");
    let pos = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
    let spots = vec![565.0, 575.0, 585.0, 595.0, 605.0];
    let days = vec![0.0, 10.0, 20.0, 30.0];
    let mat = compute_scenario_matrix(&pos, MatrixAxisMode::HorizonDays, &spots, &days, 500.0);
    assert_eq!(mat.cells.len(), 20);
    let mat_vol = compute_scenario_matrix(&pos, MatrixAxisMode::VolShift, &spots, &[-0.05, 0.0, 0.05], 500.0);
    assert_eq!(mat_vol.cells.len(), 15);
}

#[test]
fn test_zero_allocation_scratch_reuse() {
    let chain = demo_market_chain("SPY");
    let pos = compose_preset(&chain, StrategyPreset::Floor99LegVolStrip, None, 0).unwrap();
    let mut compact = Vec::with_capacity(128);
    prepare_compact_legs(&pos, &mut compact);
    let mut scratch = PayoffScratch::with_capacity(256);
    let s1 = evaluate_compact_with_scratch(&compact, 0.0, pos.domain_mode, &mut scratch);
    let cap_k = scratch.kinks.capacity();
    let cap_v = scratch.vertices.capacity();
    let cap_b = scratch.breakevens.capacity();
    let s2 = evaluate_compact_with_scratch(&compact, 0.0, pos.domain_mode, &mut scratch);
    assert_eq!(s1.unique_kinks, s2.unique_kinks);
    assert_eq!(scratch.kinks.capacity(), cap_k);
    assert_eq!(scratch.vertices.capacity(), cap_v);
    assert_eq!(scratch.breakevens.capacity(), cap_b);
}

#[test]
fn test_custom_entitlement_capability_mask_resolution() {
    let mut custom = EntitlementPolicy::dma_basic();
    custom.tier = SeatTier::Custom;
    custom.max_legs = 12;
    custom.payoff_capabilities = vec![
        "expiration_sweep".into(),
        "margin_reg_t".into(),
        "venue_routing".into(),
    ];
    let chain = demo_market_chain("SPY");
    let ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
    assert!(analyze_venue_isolated(&ic, &custom).is_ok());
    assert!(matches!(
        compute_risk_isolated(&ic, &custom),
        Err(PayoffError::EntitlementDenied { .. })
    ));
}

#[test]
fn test_american_vs_european_bs2002_early_put_premium() {
    let spot = 80.0;
    let strike = 100.0;
    let eur = option_theoretical_price(spot, strike, 0.5, 0.06, 0.0, 0.20, OptionRight::Put, ExerciseStyle::European, &[], 0.0);
    let amer = option_theoretical_price(spot, strike, 0.5, 0.06, 0.0, 0.20, OptionRight::Put, ExerciseStyle::American, &[], 0.0);
    assert!(amer >= eur + 0.05);
    assert!(amer >= strike - spot - 1e-9);
}

#[test]
fn test_short_box_spread_borrowing_recognition() {
    let mut pos = make_pos(vec![
        make_leg(OptionRight::Call, Side::Short, 580.0, 22.0, 1, 0.25),
        make_leg(OptionRight::Put, Side::Long, 580.0, 10.0, 1, 0.25),
        make_leg(OptionRight::Call, Side::Long, 600.0, 10.25, 1, 0.25),
        make_leg(OptionRight::Put, Side::Short, 600.0, 18.0, 1, 0.25),
    ]);
    pos.spot = 590.0;
    let rep = analyze_venue_routing(&pos);
    let b = rep.box_financing.unwrap();
    assert!(b.is_borrowing_short_box);
    assert!((b.net_upfront_cash - 1975.0).abs() < 1e-6);
}

#[test]
fn test_pin_risk_alert_triggers_near_expiry() {
    let pos = StrategyPosition {
        symbol: "PIN".into(),
        spot: 100.2,
        option_legs: vec![make_leg(OptionRight::Call, Side::Short, 100.0, 1.5, 1, 2.0 / 365.0)],
        ..Default::default()
    };
    let sw = sweep_expiration_isolated(&pos);
    let risk = compute_risk_analytics(&pos, &sw.vertices, sw.left_slope, sw.extrema, false);
    assert!(risk.alerts.iter().any(|a| a.kind == AlertKind::StrikePinRisk && a.severity == AlertSeverity::Critical));
}

#[test]
fn test_all_demo_markets_and_presets_smoke() {
    for sym in ["SPY", "SPX", "NVDA", "QQQ", "ES_FUT", "CL_FUT"] {
        let chain = demo_market_chain(sym);
        assert_eq!(chain.expiries.len(), 3);
        let pos = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
        let rep = analyze_strategy(&pos, None, ViewportRect::default(), &EntitlementPolicy::floor_institutional()).unwrap();
        assert!(rep.chart_geometry.is_some());
        assert!(rep.margin.is_some());
        assert!(rep.venue_report.is_some());
    }
}

#[test]
fn test_negative_spot_domain_entitlement_enforcement() {
    let chain = demo_market_chain("CL_FUT");
    let pos = compose_preset(&chain, StrategyPreset::Straddle, None, 0).unwrap();
    let cob = EntitlementPolicy::electronic_cob();
    assert!(matches!(
        analyze_strategy(&pos, None, ViewportRect::default(), &cob),
        Err(PayoffError::EntitlementDenied { capability, .. }) if capability == "negative_spot_domain"
    ));
    let floor = EntitlementPolicy::floor_institutional();
    assert!(analyze_strategy(&pos, None, ViewportRect::default(), &floor).is_ok());
}

#[test]
fn test_bsm_put_call_parity_continuous_dividends() {
    let s = 120.0;
    let k = 115.0;
    let t = 0.5;
    let r = 0.05;
    let q = 0.02;
    let sig = 0.25;
    let c = bsm_greeks(s, k, t, r, q, sig, OptionRight::Call, &[], 0.0);
    let p = bsm_greeks(s, k, t, r, q, sig, OptionRight::Put, &[], 0.0);
    let rhs = s * (-q * t).exp() - k * (-r * t).exp();
    assert!(((c.theoretical_value - p.theoretical_value) - rhs).abs() < 1e-10);
    assert!(((c.delta - p.delta) - (-q * t).exp()).abs() < 1e-10);
}

#[test]
fn test_norm_inv_cdf_round_trip_tails() {
    for p in [1e-6, 0.001, 0.05, 0.5, 0.95, 0.999, 1.0 - 1e-6] {
        let z = theoretical::norm_inv_cdf(p);
        let p2 = theoretical::norm_cdf(z);
        assert!((p - p2).abs() < 1e-10, "Mismatch at p={p}: p2={p2}");
    }
}

#[test]
fn test_covered_call_collat_and_equity_futures_cash_flow() {
    let chain = demo_market_chain("SPY");
    let cc = compose_preset(&chain, StrategyPreset::CoveredCall, None, 0).unwrap();
    assert_eq!(cc.underlying_legs.len(), 1);
    assert_eq!(cc.option_legs.len(), 1);
    let sw = sweep_expiration_isolated(&cc);
    assert!(matches!(sw.extrema.max_profit, Extremum::Bounded { .. }));
    assert!(matches!(sw.extrema.max_loss, Extremum::Bounded { at_zero_boundary: true, .. }));
}

#[test]
fn test_ratio_backspread_two_breakevens_when_credit() {
    // Sell 1 100C @ 6.00, Buy 2 105C @ 2.50 -> Net Credit +1.00 -> above 100 drops to -4.00 at 105, then rises +1x -> BE1=101, BE2=109!
    let pos = make_pos(vec![
        make_leg(OptionRight::Call, Side::Short, 100.0, 6.0, 1, 0.1),
        make_leg(OptionRight::Call, Side::Long, 105.0, 2.5, 2, 0.1),
    ]);
    let sw = sweep_expiration_isolated(&pos);
    assert_eq!(sw.breakevens, vec![
        BreakevenEvent::Point { spot: 101.0 },
        BreakevenEvent::Point { spot: 109.0 },
    ]);
    assert_eq!(sw.extrema.max_profit, Extremum::Unlimited);
}

#[test]
fn test_16_leg_cob_matches_naive_at_all_strikes() {
    let chain = demo_market_chain("SPY");
    let pos = compose_preset(&chain, StrategyPreset::Cboe16LegCobStrip, None, 0).unwrap();
    let sw = sweep_expiration_isolated(&pos);
    for v in &sw.vertices {
        let oracle = evaluate_naive_expiration(&pos, v.spot);
        assert!((v.pnl - oracle).abs() < 1e-6);
    }
}

#[test]
fn test_100_leg_floor_strip_matches_naive_and_routes_to_par() {
    let chain = demo_market_chain("SPY");
    let pos = compose_preset(&chain, StrategyPreset::Floor99LegVolStrip, None, 0).unwrap();
    let sw = sweep_expiration_isolated(&pos);
    for probe in [0.0, 500.0, 575.0, 585.0, 605.0, 750.0] {
        let fast = evaluate_vertices_at(&sw.vertices, sw.left_slope, probe);
        let oracle = evaluate_naive_expiration(&pos, probe);
        assert!((fast - oracle).abs() < 1e-5);
    }
    let vr = analyze_venue_routing(&pos);
    assert_eq!(vr.total_leg_count, 100);
    assert!(vr.recommended_route.contains("Floor Open Outcry"));
}

#[test]
fn test_deep_itm_short_put_early_exercise_alert() {
    let pos = StrategyPosition {
        symbol: "RATEPUT".into(),
        spot: 50.0,
        rate_curve: vec![RatePoint { tenor_years: 1.0, rate: 0.06 }],
        option_legs: vec![OptionLegSpec {
            contract_id: "RP-100P".into(),
            right: OptionRight::Put,
            side: Side::Short,
            exercise_style: ExerciseStyle::American,
            strike: 100.0,
            expiration_iso: "2027-06-01".into(),
            time_to_expiry_years: 0.5,
            ratio: 1,
            multiplier: 100.0,
            cash_in_lieu: 0.0,
            bid: 50.0,
            ask: 50.2,
            entry_price: 50.0,
            implied_volatility: Some(0.15),
        }],
        ..Default::default()
    };
    let sw = sweep_expiration_isolated(&pos);
    let risk = compute_risk_analytics(&pos, &sw.vertices, sw.left_slope, sw.extrema, false);
    assert!(risk.alerts.iter().any(|a| a.kind == AlertKind::DeepItmPutAssignment));
}

#[test]
fn test_spy_585_default_iron_condor_t0_zero_at_spot() {
    let chain = demo_market_chain("SPY");
    assert_eq!(chain.spot, 585.0);
    let ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
    assert_eq!(ic.fill_policy, FillPolicy::Mid);
    let rep = analyze_strategy(&ic, None, ViewportRect::default(), &EntitlementPolicy::floor_institutional()).unwrap();
    let t0_pnl = rep.spot_pnl_now.expect("spot_pnl_now present");
    assert!(t0_pnl.abs() < 0.01, "Expected T+0 P&L ~ $0 at spot $585, got {t0_pnl}");
}

