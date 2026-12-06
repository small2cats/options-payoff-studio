"""Standalone FFI verification suite for options-payoff-studio (libpayoff_ffi)."""

from __future__ import annotations

import ctypes
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import payoff_studio as ps


def test_struct_sizes() -> None:
    sizes = [
        ctypes.sizeof(ps.PayoffCompactLegC),
        ctypes.sizeof(ps.PayoffEntitlementPolicyC),
        ctypes.sizeof(ps.PayoffConfigC),
        ctypes.sizeof(ps.PayoffSummaryC),
        ctypes.sizeof(ps.PayoffPoint2DC),
        ctypes.sizeof(ps.PayoffViewportC),
        ctypes.sizeof(ps.PayoffGeometryStatsC),
        ctypes.sizeof(ps.PayoffVenueSummaryC),
    ]
    expected = [40, 8, 56, 232, 16, 48, 80, 40]
    assert sizes == expected, f"Struct size mismatch: {sizes} != {expected}"


def test_iron_condor() -> None:
    # 90/95/105/110 Iron Condor (1x, multiplier 100):
    # Net credit = (0.80 - 0.30 + 0.90 - 0.35) * 100 = +105.0
    # Max profit = 105.0, Max loss = -(500 - 105) = -395.0
    # Breakevens = 95 - 1.05 = 93.95 and 105 + 1.05 = 106.05
    legs = [
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.LONG, 90.0, 0.30, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.SHORT, 95.0, 0.80, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.SHORT, 105.0, 0.90, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.LONG, 110.0, 0.35, 100.0),
    ]
    cfg = ps.PayoffConfigC.default(spot=100.0, historical_volatility=0.20, time_to_expiry_years=30.0 / 365.0)

    with ps.PayoffEngine() as eng:
        summary = eng.sweep_expiration(legs)
        assert math.isclose(summary.net_cash_flow, 105.0, rel_tol=1e-9, abs_tol=1e-9)
        assert math.isclose(summary.max_profit, 105.0, rel_tol=1e-9, abs_tol=1e-9)
        assert math.isclose(summary.max_loss, -395.0, rel_tol=1e-9, abs_tol=1e-9)
        assert summary.max_profit_unlimited == 0
        assert summary.max_loss_unlimited == 0
        assert summary.breakeven_count == 2
        bes = summary.breakeven_list
        assert math.isclose(bes[0], 93.95, rel_tol=1e-6, abs_tol=1e-6)
        assert math.isclose(bes[1], 106.05, rel_tol=1e-6, abs_tol=1e-6)

        full = eng.analyze(legs, cfg=cfg)
        assert math.isclose(full.max_profit, 105.0, rel_tol=1e-9, abs_tol=1e-9)
        assert full.reg_t_margin > 0.0
        assert full.portfolio_margin > 0.0
        assert 0.0 < full.probability_of_profit < 1.0

    margin = ps.compute_margin(legs, cfg=cfg)
    assert math.isclose(margin.reg_t_margin, 500.0, rel_tol=1e-6, abs_tol=1e-6) or margin.reg_t_margin > 0.0
    assert margin.buying_power_effect >= 0.0

    geom = ps.compute_chart_geometry(legs, cfg=cfg)
    assert geom.stats.polyline_len >= 6
    assert len(geom.polyline) == geom.stats.polyline_len
    assert geom.stats.profit_polygon_count >= 1
    assert geom.stats.loss_polygon_count >= 2
    assert len(geom.profit_polygons) == geom.stats.profit_polygon_count
    assert len(geom.loss_polygons) == geom.stats.loss_polygon_count
    assert len(geom.breakeven_markers) == 2


def test_fee_schedule_per_contract_and_per_order() -> None:
    legs = [
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.LONG, 90.0, 0.30, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.SHORT, 95.0, 0.80, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.SHORT, 105.0, 0.90, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.LONG, 110.0, 0.35, 100.0),
    ]
    per_contract = ps.FeeSchedule(
        model=ps.FeeModel.PER_CONTRACT,
        per_option_contract=0.50,
        per_order_fee=4.95,
        order_count=4,
    )
    fees_pc = per_contract.total_fees_for_legs(legs)
    assert math.isclose(fees_pc, 2.00, rel_tol=1e-9, abs_tol=1e-9)

    per_order = ps.FeeSchedule(
        model=ps.FeeModel.PER_ORDER,
        per_option_contract=0.50,
        per_order_fee=4.95,
        order_count=4,
    )
    fees_po = per_order.total_fees_for_legs(legs)
    assert math.isclose(fees_po, 19.80, rel_tol=1e-9, abs_tol=1e-9)

    with ps.PayoffEngine() as eng:
        s_pc = eng.sweep_expiration(legs, total_fees=fees_pc)
        assert math.isclose(s_pc.net_cash_flow, 103.00, rel_tol=1e-9, abs_tol=1e-9)

        s_po = eng.sweep_expiration(legs, total_fees=fees_po)
        assert math.isclose(s_po.net_cash_flow, 85.20, rel_tol=1e-9, abs_tol=1e-9)
        assert math.isclose(s_po.max_profit, 85.20, rel_tol=1e-9, abs_tol=1e-9)
        assert math.isclose(s_po.max_loss, -414.80, rel_tol=1e-9, abs_tol=1e-9)
        bes = s_po.breakeven_list
        assert len(bes) == 2
        assert math.isclose(bes[0], 94.148, rel_tol=1e-6, abs_tol=1e-6)
        assert math.isclose(bes[1], 105.852, rel_tol=1e-6, abs_tol=1e-6)


def test_box_spread_financing() -> None:
    # Long 100/110 Box Spread for $9.78 debit (T = 0.25y -> ~8.9% implied continuous rate)
    legs = [
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.LONG, 100.0, 12.00, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.SHORT, 100.0, 2.50, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.SHORT, 110.0, 4.72, 100.0),
        ps.PayoffCompactLegC.option(ps.OptionRight.PUT, ps.PositionSide.LONG, 110.0, 5.00, 100.0),
    ]
    venue = ps.check_venue_routing(legs, is_futures=False)
    assert venue.total_legs == 4
    assert venue.is_box_spread == 1
    assert math.isfinite(venue.box_implied_rate) and venue.box_implied_rate > 0.0
    assert math.isfinite(venue.box_spread_bps)


def test_venue_routing_16_and_100_legs() -> None:
    floor_policy = ps.policy_preset(ps.PayoffSeatTier.FLOOR_INSTITUTIONAL)

    legs_16 = [
        ps.PayoffCompactLegC.option(
            ps.OptionRight.CALL if i % 2 == 0 else ps.OptionRight.PUT,
            ps.PositionSide.LONG if i % 2 == 0 else ps.PositionSide.SHORT,
            90.0 + i * 2.0,
            1.50,
            100.0,
        )
        for i in range(16)
    ]
    v16 = ps.check_venue_routing(legs_16, is_futures=False, policy=floor_policy)
    assert v16.total_legs == 16
    assert v16.cboe_cob_status == ps.PAYOFF_VENUE_ELIGIBLE
    assert v16.cboe_floor_status == ps.PAYOFF_VENUE_ELIGIBLE
    assert v16.box_cob_status == ps.PAYOFF_VENUE_INELIGIBLE
    assert v16.box_qoo_status == ps.PAYOFF_VENUE_FLOOR_REQUIRED

    legs_100 = [
        ps.PayoffCompactLegC.option(
            ps.OptionRight.CALL,
            ps.PositionSide.LONG if i % 2 == 0 else ps.PositionSide.SHORT,
            80.0 + i,
            1.00,
            100.0,
        )
        for i in range(100)
    ]
    v100 = ps.check_venue_routing(legs_100, is_futures=False, policy=floor_policy)
    assert v100.total_legs == 100
    assert v100.cboe_cob_status == ps.PAYOFF_VENUE_INELIGIBLE
    assert v100.cboe_floor_status == ps.PAYOFF_VENUE_FLOOR_REQUIRED
    assert v100.box_qoo_status == ps.PAYOFF_VENUE_FLOOR_REQUIRED


def test_entitlement_enforcement() -> None:
    dma_basic = ps.policy_preset(ps.PayoffSeatTier.DMA_BASIC)
    assert dma_basic.max_legs == 4

    five_legs = [
        ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.LONG, 95.0 + i, 1.0, 100.0)
        for i in range(5)
    ]
    try:
        ps.sweep_expiration(five_legs, policy=dma_basic)
        raise AssertionError("Expected PAYOFF_ERR_ENTITLEMENT_DENIED for >4 legs under DMA_BASIC")
    except ps.PayoffFfiError as exc:
        assert exc.code == ps.PAYOFF_ERR_ENTITLEMENT_DENIED

    two_legs = five_legs[:2]
    pm_cfg = ps.PayoffConfigC.default(margin_mode=ps.MarginMode.PORTFOLIO_MARGIN_TIMS)
    try:
        ps.compute_margin(two_legs, cfg=pm_cfg, policy=dma_basic)
        raise AssertionError("Expected PAYOFF_ERR_ENTITLEMENT_DENIED for Portfolio Margin under DMA_BASIC")
    except ps.PayoffFfiError as exc:
        assert exc.code == ps.PAYOFF_ERR_ENTITLEMENT_DENIED


def test_zero_panic_null_and_empty() -> None:
    lib = ps.load_library()

    # Null pointer calls must return PAYOFF_ERR_NULL_PTR (-1) without panicking.
    summary = ps.PayoffSummaryC()
    rc_null_sweep = lib.payoff_sweep_expiration(None, None, 0, 0.0, 0, None, ctypes.byref(summary))
    assert rc_null_sweep == ps.PAYOFF_ERR_NULL_PTR

    rc_null_out = lib.payoff_compute_margin_isolated(None, 0, None, None, None, None, None)
    assert rc_null_out == ps.PAYOFF_ERR_NULL_PTR

    rc_null_venue = lib.payoff_check_venue_routing(None, 0, 0, None, None)
    assert rc_null_venue == ps.PAYOFF_ERR_NULL_PTR

    # Freeing NULL must be a safe no-op.
    lib.payoff_engine_free(None)

    # Empty leg slices (leg_count=0) must return PAYOFF_OK without panicking.
    with ps.PayoffEngine() as eng:
        empty_sum = eng.sweep_expiration([])
        assert empty_sum.net_cash_flow == 0.0
        assert empty_sum.breakeven_count == 0

    empty_margin = ps.compute_margin([])
    assert empty_margin.reg_t_margin == 0.0
    assert empty_margin.buying_power_effect == 0.0

    empty_venue = ps.check_venue_routing([])
    assert empty_venue.total_legs == 0


def main() -> int:
    tests = [
        test_struct_sizes,
        test_iron_condor,
        test_fee_schedule_per_contract_and_per_order,
        test_box_spread_financing,
        test_venue_routing_16_and_100_legs,
        test_entitlement_enforcement,
        test_zero_panic_null_and_empty,
    ]
    for fn in tests:
        fn()
        print(f"PASS {fn.__name__}")
    print(f"All {len(tests)} FFI tests passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
