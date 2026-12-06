"""Zero-dependency ctypes bindings for options-payoff-studio (libpayoff_ffi)."""

from __future__ import annotations

import ctypes
import ctypes.util
import os
import sys
from dataclasses import dataclass
from enum import IntEnum, IntFlag
from pathlib import Path
from typing import Sequence

__all__ = [
    "PAYOFF_OK",
    "PAYOFF_ERR_NULL_PTR",
    "PAYOFF_ERR_INVALID_INPUT",
    "PAYOFF_ERR_BUFFER_TOO_SMALL",
    "PAYOFF_ERR_ENTITLEMENT_DENIED",
    "PAYOFF_ERR_PANIC",
    "PAYOFF_TIER_DMA_BASIC",
    "PAYOFF_TIER_ELECTRONIC_COB",
    "PAYOFF_TIER_FLOOR_INSTITUTIONAL",
    "PAYOFF_TIER_CUSTOM",
    "PAYOFF_VENUE_ELIGIBLE",
    "PAYOFF_VENUE_FLOOR_REQUIRED",
    "PAYOFF_VENUE_INELIGIBLE",
    "PAYOFF_VENUE_ASSET_MISMATCH",
    "PayoffStatus",
    "PayoffSeatTier",
    "PayoffCapability",
    "PayoffVenueStatus",
    "OptionRight",
    "PositionSide",
    "DomainMode",
    "UnderlyingClass",
    "MarginMode",
    "FeeModel",
    "FeeSchedule",
    "PayoffFfiError",
    "PayoffCompactLegC",
    "PayoffEntitlementPolicyC",
    "PayoffConfigC",
    "PayoffSummaryC",
    "PayoffPoint2DC",
    "PayoffViewportC",
    "PayoffGeometryStatsC",
    "PayoffVenueSummaryC",
    "ChartGeometryResult",
    "MarginResult",
    "load_library",
    "policy_preset",
    "PayoffEngine",
    "sweep_expiration",
    "compute_chart_geometry",
    "compute_margin",
    "check_venue_routing",
    "analyze",
]

PAYOFF_OK = 0
PAYOFF_ERR_NULL_PTR = -1
PAYOFF_ERR_INVALID_INPUT = -2
PAYOFF_ERR_BUFFER_TOO_SMALL = -3
PAYOFF_ERR_ENTITLEMENT_DENIED = -4
PAYOFF_ERR_PANIC = -99

PAYOFF_TIER_DMA_BASIC = 0
PAYOFF_TIER_ELECTRONIC_COB = 1
PAYOFF_TIER_FLOOR_INSTITUTIONAL = 2
PAYOFF_TIER_CUSTOM = 3

PAYOFF_VENUE_ELIGIBLE = 0
PAYOFF_VENUE_FLOOR_REQUIRED = 1
PAYOFF_VENUE_INELIGIBLE = 2
PAYOFF_VENUE_ASSET_MISMATCH = 3


class PayoffStatus(IntEnum):
    OK = 0
    ERR_NULL_PTR = -1
    ERR_INVALID_INPUT = -2
    ERR_BUFFER_TOO_SMALL = -3
    ERR_ENTITLEMENT_DENIED = -4
    ERR_PANIC = -99


class PayoffSeatTier(IntEnum):
    DMA_BASIC = 0
    ELECTRONIC_COB = 1
    FLOOR_INSTITUTIONAL = 2
    CUSTOM = 3


class PayoffCapability(IntFlag):
    EXPIRATION_SWEEP = 1 << 0
    BREAKEVENS_EXTREMA = 1 << 1
    CHART_GEOMETRY = 1 << 2
    PRE_EXPIRY_TN = 1 << 3
    MULTI_EXPIRY = 1 << 4
    GREEKS_FIRST_ORDER = 1 << 5
    GREEKS_HIGHER_ORDER = 1 << 6
    PROBABILITY_VAR = 1 << 7
    MARGIN_REG_T = 1 << 8
    MARGIN_PM_TIMS = 1 << 9
    VENUE_ROUTING = 1 << 10
    FLOOR_PAR_QOO = 1 << 11
    BOX_FINANCING = 1 << 12
    WHAT_IF_OVERLAY = 1 << 13
    NEGATIVE_SPOT = 1 << 14
    INTEROP_BRIDGE = 1 << 15
    ALL = 0xFFFFFFFF


class PayoffVenueStatus(IntEnum):
    ELIGIBLE = 0
    FLOOR_REQUIRED = 1
    INELIGIBLE = 2
    ASSET_MISMATCH = 3


class OptionRight(IntEnum):
    CALL = 0
    PUT = 1


class PositionSide(IntEnum):
    LONG = 0
    SHORT = 1


class DomainMode(IntEnum):
    NON_NEGATIVE_SPOT = 0
    UNBOUNDED_SIGNED = 1


class UnderlyingClass(IntEnum):
    EQUITY_OR_ETF = 0
    BROAD_INDEX = 1
    FUTURES = 2


class MarginMode(IntEnum):
    STRATEGY_BASED_REG_T = 0
    PORTFOLIO_MARGIN_TIMS = 1


class FeeModel(IntEnum):
    NONE = 0
    PER_CONTRACT = 1
    PER_ORDER = 2
    PER_CONTRACT_AND_ORDER = 3


@dataclass
class FeeSchedule:
    model: FeeModel = FeeModel.PER_CONTRACT_AND_ORDER
    per_option_contract: float = 0.0
    per_order_fee: float = 0.0
    order_count: int = 1
    per_share_or_future: float = 0.0

    def total_fees(self, option_contracts: float = 0.0, underlying_units: float = 0.0) -> float:
        contract_part = max(0.0, float(option_contracts)) * max(0.0, float(self.per_option_contract)) + max(
            0.0, float(underlying_units)
        ) * max(0.0, float(self.per_share_or_future))
        order_part = max(0, int(self.order_count)) * max(0.0, float(self.per_order_fee))
        if self.model == FeeModel.NONE:
            return 0.0
        if self.model == FeeModel.PER_CONTRACT:
            return contract_part
        if self.model == FeeModel.PER_ORDER:
            return order_part
        return contract_part + order_part

    def total_fees_for_legs(
        self,
        legs: Sequence["PayoffCompactLegC"],
        default_option_multiplier: float = 100.0,
    ) -> float:
        if not legs:
            return 0.0
        opt_contracts = 0.0
        und_units = 0.0
        mult = default_option_multiplier if default_option_multiplier > 0.0 else 100.0
        for leg in legs:
            if leg.is_option:
                opt_contracts += abs(float(leg.scale)) / mult
            else:
                und_units += abs(float(leg.scale))
        return self.total_fees(option_contracts=opt_contracts, underlying_units=und_units)


class PayoffFfiError(RuntimeError):
    """Error raised when a libpayoff_ffi C function returns a non-zero status code."""

    def __init__(self, code: int, operation: str) -> None:
        self.code = int(code)
        try:
            label = PayoffStatus(self.code).name
        except ValueError:
            label = "UNKNOWN"
        super().__init__(f"{operation} failed with status {label} ({self.code})")


class PayoffCompactLegC(ctypes.Structure):
    _fields_ = [
        ("is_option", ctypes.c_uint8),
        ("right", ctypes.c_uint8),
        ("side", ctypes.c_uint8),
        ("is_future", ctypes.c_uint8),
        ("_pad0", ctypes.c_uint32),
        ("strike", ctypes.c_double),
        ("effective_premium", ctypes.c_double),
        ("scale", ctypes.c_double),
        ("cash_in_lieu_per_unit", ctypes.c_double),
    ]

    @classmethod
    def option(
        cls,
        right: int,
        side: int,
        strike: float,
        effective_premium: float,
        scale: float = 100.0,
        cash_in_lieu_per_unit: float = 0.0,
    ) -> "PayoffCompactLegC":
        return cls(
            is_option=1,
            right=int(right),
            side=int(side),
            is_future=0,
            _pad0=0,
            strike=strike,
            effective_premium=effective_premium,
            scale=scale,
            cash_in_lieu_per_unit=cash_in_lieu_per_unit,
        )

    @classmethod
    def equity(
        cls,
        side: int,
        entry_price: float,
        shares: float = 100.0,
        cash_in_lieu_per_unit: float = 0.0,
    ) -> "PayoffCompactLegC":
        return cls(
            is_option=0,
            right=OptionRight.CALL,
            side=int(side),
            is_future=0,
            _pad0=0,
            strike=0.0,
            effective_premium=entry_price,
            scale=shares,
            cash_in_lieu_per_unit=cash_in_lieu_per_unit,
        )

    @classmethod
    def future(
        cls,
        side: int,
        entry_price: float,
        scale: float,
        cash_in_lieu_per_unit: float = 0.0,
    ) -> "PayoffCompactLegC":
        return cls(
            is_option=0,
            right=OptionRight.CALL,
            side=int(side),
            is_future=1,
            _pad0=0,
            strike=0.0,
            effective_premium=entry_price,
            scale=scale,
            cash_in_lieu_per_unit=cash_in_lieu_per_unit,
        )


class PayoffEntitlementPolicyC(ctypes.Structure):
    _fields_ = [
        ("capability_mask", ctypes.c_uint32),
        ("max_legs", ctypes.c_uint16),
        ("tier", ctypes.c_uint8),
        ("_pad0", ctypes.c_uint8),
    ]


class PayoffConfigC(ctypes.Structure):
    _fields_ = [
        ("spot", ctypes.c_double),
        ("total_fees", ctypes.c_double),
        ("risk_free_rate", ctypes.c_double),
        ("dividend_yield", ctypes.c_double),
        ("historical_volatility", ctypes.c_double),
        ("time_to_expiry_years", ctypes.c_double),
        ("domain_mode", ctypes.c_uint8),
        ("underlying_class", ctypes.c_uint8),
        ("margin_mode", ctypes.c_uint8),
        ("_pad0", ctypes.c_uint8 * 5),
    ]

    @classmethod
    def default(
        cls,
        spot: float = 100.0,
        total_fees: float = 0.0,
        risk_free_rate: float = 0.045,
        dividend_yield: float = 0.0,
        historical_volatility: float = 0.20,
        time_to_expiry_years: float = 30.0 / 365.0,
        domain_mode: int = DomainMode.NON_NEGATIVE_SPOT,
        underlying_class: int = UnderlyingClass.EQUITY_OR_ETF,
        margin_mode: int = MarginMode.STRATEGY_BASED_REG_T,
    ) -> "PayoffConfigC":
        return cls(
            spot=spot,
            total_fees=total_fees,
            risk_free_rate=risk_free_rate,
            dividend_yield=dividend_yield,
            historical_volatility=historical_volatility,
            time_to_expiry_years=time_to_expiry_years,
            domain_mode=int(domain_mode),
            underlying_class=int(underlying_class),
            margin_mode=int(margin_mode),
        )


class PayoffSummaryC(ctypes.Structure):
    _fields_ = [
        ("net_cash_flow", ctypes.c_double),
        ("left_slope", ctypes.c_double),
        ("right_slope", ctypes.c_double),
        ("pnl_at_zero", ctypes.c_double),
        ("max_profit", ctypes.c_double),
        ("max_loss", ctypes.c_double),
        ("max_profit_unlimited", ctypes.c_uint8),
        ("max_loss_unlimited", ctypes.c_uint8),
        ("breakeven_count", ctypes.c_uint16),
        ("unique_kinks", ctypes.c_uint32),
        ("reg_t_margin", ctypes.c_double),
        ("portfolio_margin", ctypes.c_double),
        ("probability_of_profit", ctypes.c_double),
        ("expected_value", ctypes.c_double),
        ("var_95", ctypes.c_double),
        ("cvar_95", ctypes.c_double),
        ("breakevens", ctypes.c_double * 16),
    ]

    @property
    def breakeven_list(self) -> list[float]:
        n = min(int(self.breakeven_count), 16)
        return [float(self.breakevens[i]) for i in range(n)]


class PayoffPoint2DC(ctypes.Structure):
    _fields_ = [
        ("x", ctypes.c_double),
        ("y", ctypes.c_double),
    ]


class PayoffViewportC(ctypes.Structure):
    _fields_ = [
        ("width", ctypes.c_double),
        ("height", ctypes.c_double),
        ("pad_left", ctypes.c_double),
        ("pad_right", ctypes.c_double),
        ("pad_top", ctypes.c_double),
        ("pad_bottom", ctypes.c_double),
    ]

    @classmethod
    def default(
        cls,
        width: float = 800.0,
        height: float = 360.0,
        pad_left: float = 64.0,
        pad_right: float = 20.0,
        pad_top: float = 24.0,
        pad_bottom: float = 34.0,
    ) -> "PayoffViewportC":
        return cls(
            width=width,
            height=height,
            pad_left=pad_left,
            pad_right=pad_right,
            pad_top=pad_top,
            pad_bottom=pad_bottom,
        )


class PayoffGeometryStatsC(ctypes.Structure):
    _fields_ = [
        ("x_min", ctypes.c_double),
        ("x_max", ctypes.c_double),
        ("y_min", ctypes.c_double),
        ("y_max", ctypes.c_double),
        ("zero_line_y", ctypes.c_double),
        ("spot_line_x", ctypes.c_double),
        ("has_spot_line", ctypes.c_uint8),
        ("_pad0", ctypes.c_uint8 * 3),
        ("polyline_len", ctypes.c_uint32),
        ("profit_vertex_count", ctypes.c_uint32),
        ("loss_vertex_count", ctypes.c_uint32),
        ("breakeven_marker_count", ctypes.c_uint32),
        ("profit_polygon_count", ctypes.c_uint32),
        ("loss_polygon_count", ctypes.c_uint32),
        ("_pad1", ctypes.c_uint32),
    ]


class PayoffVenueSummaryC(ctypes.Structure):
    _fields_ = [
        ("total_legs", ctypes.c_uint32),
        ("gcd_factor", ctypes.c_uint32),
        ("cboe_cob_status", ctypes.c_uint8),
        ("cboe_floor_status", ctypes.c_uint8),
        ("box_cob_status", ctypes.c_uint8),
        ("box_qoo_status", ctypes.c_uint8),
        ("nyse_pillar_status", ctypes.c_uint8),
        ("nasdaq_ise_status", ctypes.c_uint8),
        ("nasdaq_phlx_status", ctypes.c_uint8),
        ("cme_uds_status", ctypes.c_uint8),
        ("is_box_spread", ctypes.c_uint8),
        ("_pad0", ctypes.c_uint8 * 7),
        ("box_implied_rate", ctypes.c_double),
        ("box_spread_bps", ctypes.c_double),
    ]


@dataclass(slots=True)
class ChartGeometryResult:
    stats: PayoffGeometryStatsC
    polyline: list[tuple[float, float]]
    profit_polygons: list[list[tuple[float, float]]]
    loss_polygons: list[list[tuple[float, float]]]
    breakeven_markers: list[tuple[float, float]]


@dataclass(slots=True)
class MarginResult:
    reg_t_margin: float
    portfolio_margin: float
    buying_power_effect: float


def _default_lib_filename() -> str:
    if sys.platform == "win32":
        return "payoff_ffi.dll"
    if sys.platform == "darwin":
        return "libpayoff_ffi.dylib"
    return "libpayoff_ffi.so"


def _find_library_path(explicit_path: str | os.PathLike[str] | None = None) -> str:
    if explicit_path is not None:
        return os.fspath(explicit_path)

    env_path = os.environ.get("PAYOFF_FFI_LIB")
    if env_path:
        return env_path

    lib_name = _default_lib_filename()
    repo_root = Path(__file__).resolve().parents[2]
    candidates = [
        Path(__file__).resolve().parent / lib_name,
        repo_root / "target" / "release" / lib_name,
        repo_root / "target" / "debug" / lib_name,
    ]
    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)

    found = ctypes.util.find_library("payoff_ffi")
    if found:
        return found

    raise FileNotFoundError(
        f"Unable to locate {lib_name}. Build with `cargo build --release -p payoff-ffi` "
        "or set PAYOFF_FFI_LIB."
    )


def _configure_library(lib: ctypes.CDLL) -> ctypes.CDLL:
    lib.payoff_engine_new.argtypes = []
    lib.payoff_engine_new.restype = ctypes.c_void_p

    lib.payoff_engine_free.argtypes = [ctypes.c_void_p]
    lib.payoff_engine_free.restype = None

    lib.payoff_policy_preset.argtypes = [ctypes.c_uint8]
    lib.payoff_policy_preset.restype = PayoffEntitlementPolicyC

    lib.payoff_sweep_expiration.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(PayoffCompactLegC),
        ctypes.c_size_t,
        ctypes.c_double,
        ctypes.c_uint8,
        ctypes.POINTER(PayoffEntitlementPolicyC),
        ctypes.POINTER(PayoffSummaryC),
    ]
    lib.payoff_sweep_expiration.restype = ctypes.c_int32

    lib.payoff_compute_chart_geometry.argtypes = [
        ctypes.POINTER(PayoffCompactLegC),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffConfigC),
        ctypes.POINTER(PayoffViewportC),
        ctypes.POINTER(PayoffEntitlementPolicyC),
        ctypes.POINTER(PayoffPoint2DC),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffPoint2DC),
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_uint32),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffPoint2DC),
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_uint32),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffPoint2DC),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffGeometryStatsC),
    ]
    lib.payoff_compute_chart_geometry.restype = ctypes.c_int32

    lib.payoff_compute_margin_isolated.argtypes = [
        ctypes.POINTER(PayoffCompactLegC),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffConfigC),
        ctypes.POINTER(PayoffEntitlementPolicyC),
        ctypes.POINTER(ctypes.c_double),
        ctypes.POINTER(ctypes.c_double),
        ctypes.POINTER(ctypes.c_double),
    ]
    lib.payoff_compute_margin_isolated.restype = ctypes.c_int32

    lib.payoff_check_venue_routing.argtypes = [
        ctypes.POINTER(PayoffCompactLegC),
        ctypes.c_size_t,
        ctypes.c_uint8,
        ctypes.POINTER(PayoffEntitlementPolicyC),
        ctypes.POINTER(PayoffVenueSummaryC),
    ]
    lib.payoff_check_venue_routing.restype = ctypes.c_int32

    lib.payoff_engine_analyze.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(PayoffCompactLegC),
        ctypes.c_size_t,
        ctypes.POINTER(PayoffConfigC),
        ctypes.POINTER(PayoffEntitlementPolicyC),
        ctypes.POINTER(PayoffSummaryC),
    ]
    lib.payoff_engine_analyze.restype = ctypes.c_int32

    return lib


_LIB: ctypes.CDLL | None = None


def load_library(path: str | os.PathLike[str] | None = None) -> ctypes.CDLL:
    global _LIB
    if path is None and _LIB is not None:
        return _LIB
    lib_path = _find_library_path(path)
    lib = _configure_library(ctypes.CDLL(lib_path))
    if path is None:
        _LIB = lib
    return lib


def _to_c_legs(legs: Sequence[PayoffCompactLegC] | ctypes.Array | None):
    if legs is None:
        return None, 0
    if isinstance(legs, ctypes.Array) and legs._type_ is PayoffCompactLegC:
        return legs, len(legs)
    seq = list(legs)
    n = len(seq)
    if n == 0:
        return None, 0
    arr = (PayoffCompactLegC * n)(*seq)
    return arr, n


def _policy_ptr(policy: PayoffEntitlementPolicyC | None):
    return ctypes.byref(policy) if policy is not None else None


def _check_status(rc: int, operation: str) -> None:
    if rc != PAYOFF_OK:
        raise PayoffFfiError(rc, operation)


def policy_preset(tier: int = PayoffSeatTier.FLOOR_INSTITUTIONAL) -> PayoffEntitlementPolicyC:
    lib = load_library()
    return lib.payoff_policy_preset(int(tier))


class PayoffEngine:
    """Context-managed reusable scratch workspace for zero-allocation expiration sweeps."""

    def __init__(self, lib_path: str | os.PathLike[str] | None = None) -> None:
        self._lib = load_library(lib_path)
        self._handle: int | None = self._lib.payoff_engine_new()
        if not self._handle:
            raise MemoryError("payoff_engine_new returned NULL")

    def close(self) -> None:
        if getattr(self, "_handle", None):
            self._lib.payoff_engine_free(self._handle)
            self._handle = None

    def __del__(self) -> None:
        self.close()

    def __enter__(self) -> "PayoffEngine":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def _require_handle(self) -> int:
        if not self._handle:
            raise RuntimeError("PayoffEngine handle is closed")
        return self._handle

    def sweep_expiration(
        self,
        legs: Sequence[PayoffCompactLegC] | ctypes.Array,
        total_fees: float = 0.0,
        domain_mode: int = DomainMode.NON_NEGATIVE_SPOT,
        policy: PayoffEntitlementPolicyC | None = None,
    ) -> PayoffSummaryC:
        leg_arr, leg_count = _to_c_legs(legs)
        out = PayoffSummaryC()
        rc = self._lib.payoff_sweep_expiration(
            self._require_handle(),
            leg_arr,
            leg_count,
            total_fees,
            int(domain_mode),
            _policy_ptr(policy),
            ctypes.byref(out),
        )
        _check_status(rc, "payoff_sweep_expiration")
        return out

    def analyze(
        self,
        legs: Sequence[PayoffCompactLegC] | ctypes.Array,
        cfg: PayoffConfigC | None = None,
        policy: PayoffEntitlementPolicyC | None = None,
    ) -> PayoffSummaryC:
        leg_arr, leg_count = _to_c_legs(legs)
        config = cfg if cfg is not None else PayoffConfigC.default()
        out = PayoffSummaryC()
        rc = self._lib.payoff_engine_analyze(
            self._require_handle(),
            leg_arr,
            leg_count,
            ctypes.byref(config),
            _policy_ptr(policy),
            ctypes.byref(out),
        )
        _check_status(rc, "payoff_engine_analyze")
        return out


def sweep_expiration(
    legs: Sequence[PayoffCompactLegC] | ctypes.Array,
    total_fees: float = 0.0,
    domain_mode: int = DomainMode.NON_NEGATIVE_SPOT,
    policy: PayoffEntitlementPolicyC | None = None,
    engine: PayoffEngine | None = None,
) -> PayoffSummaryC:
    if engine is not None:
        return engine.sweep_expiration(legs, total_fees=total_fees, domain_mode=domain_mode, policy=policy)
    with PayoffEngine() as tmp_engine:
        return tmp_engine.sweep_expiration(legs, total_fees=total_fees, domain_mode=domain_mode, policy=policy)


def _unpack_polygons(verts: ctypes.Array, lens: ctypes.Array) -> list[list[tuple[float, float]]]:
    polys: list[list[tuple[float, float]]] = []
    cursor = 0
    for poly_len in lens:
        n = int(poly_len)
        polys.append([(float(verts[cursor + i].x), float(verts[cursor + i].y)) for i in range(n)])
        cursor += n
    return polys


def compute_chart_geometry(
    legs: Sequence[PayoffCompactLegC] | ctypes.Array,
    cfg: PayoffConfigC | None = None,
    viewport: PayoffViewportC | None = None,
    policy: PayoffEntitlementPolicyC | None = None,
) -> ChartGeometryResult:
    lib = load_library()
    leg_arr, leg_count = _to_c_legs(legs)
    config = cfg if cfg is not None else PayoffConfigC.default()
    vp = viewport if viewport is not None else PayoffViewportC.default()
    pol_ptr = _policy_ptr(policy)
    stats = PayoffGeometryStatsC()

    # Pass 1: query exact output buffer sizes with null output pointers.
    rc = lib.payoff_compute_chart_geometry(
        leg_arr,
        leg_count,
        ctypes.byref(config),
        ctypes.byref(vp),
        pol_ptr,
        None,
        0,
        None,
        0,
        None,
        0,
        None,
        0,
        None,
        0,
        None,
        0,
        ctypes.byref(stats),
    )
    _check_status(rc, "payoff_compute_chart_geometry")

    polyline_buf = (PayoffPoint2DC * stats.polyline_len)() if stats.polyline_len > 0 else None
    p_verts_buf = (PayoffPoint2DC * stats.profit_vertex_count)() if stats.profit_vertex_count > 0 else None
    p_lens_buf = (ctypes.c_uint32 * stats.profit_polygon_count)() if stats.profit_polygon_count > 0 else None
    l_verts_buf = (PayoffPoint2DC * stats.loss_vertex_count)() if stats.loss_vertex_count > 0 else None
    l_lens_buf = (ctypes.c_uint32 * stats.loss_polygon_count)() if stats.loss_polygon_count > 0 else None
    be_buf = (PayoffPoint2DC * stats.breakeven_marker_count)() if stats.breakeven_marker_count > 0 else None

    # Pass 2: populate exact buffers.
    rc = lib.payoff_compute_chart_geometry(
        leg_arr,
        leg_count,
        ctypes.byref(config),
        ctypes.byref(vp),
        pol_ptr,
        polyline_buf,
        stats.polyline_len,
        p_verts_buf,
        stats.profit_vertex_count,
        p_lens_buf,
        stats.profit_polygon_count,
        l_verts_buf,
        stats.loss_vertex_count,
        l_lens_buf,
        stats.loss_polygon_count,
        be_buf,
        stats.breakeven_marker_count,
        ctypes.byref(stats),
    )
    _check_status(rc, "payoff_compute_chart_geometry")

    polyline = (
        [(float(p.x), float(p.y)) for p in polyline_buf]
        if polyline_buf is not None
        else []
    )
    profit_polygons = (
        _unpack_polygons(p_verts_buf, p_lens_buf)
        if p_verts_buf is not None and p_lens_buf is not None
        else []
    )
    loss_polygons = (
        _unpack_polygons(l_verts_buf, l_lens_buf)
        if l_verts_buf is not None and l_lens_buf is not None
        else []
    )
    be_markers = (
        [(float(p.x), float(p.y)) for p in be_buf]
        if be_buf is not None
        else []
    )

    return ChartGeometryResult(
        stats=stats,
        polyline=polyline,
        profit_polygons=profit_polygons,
        loss_polygons=loss_polygons,
        breakeven_markers=be_markers,
    )


def compute_margin(
    legs: Sequence[PayoffCompactLegC] | ctypes.Array,
    cfg: PayoffConfigC | None = None,
    policy: PayoffEntitlementPolicyC | None = None,
) -> MarginResult:
    lib = load_library()
    leg_arr, leg_count = _to_c_legs(legs)
    config = cfg if cfg is not None else PayoffConfigC.default()
    reg_t = ctypes.c_double()
    pm = ctypes.c_double()
    bpe = ctypes.c_double()
    rc = lib.payoff_compute_margin_isolated(
        leg_arr,
        leg_count,
        ctypes.byref(config),
        _policy_ptr(policy),
        ctypes.byref(reg_t),
        ctypes.byref(pm),
        ctypes.byref(bpe),
    )
    _check_status(rc, "payoff_compute_margin_isolated")
    return MarginResult(
        reg_t_margin=float(reg_t.value),
        portfolio_margin=float(pm.value),
        buying_power_effect=float(bpe.value),
    )


def check_venue_routing(
    legs: Sequence[PayoffCompactLegC] | ctypes.Array,
    is_futures: bool = False,
    policy: PayoffEntitlementPolicyC | None = None,
) -> PayoffVenueSummaryC:
    lib = load_library()
    leg_arr, leg_count = _to_c_legs(legs)
    out = PayoffVenueSummaryC()
    rc = lib.payoff_check_venue_routing(
        leg_arr,
        leg_count,
        1 if is_futures else 0,
        _policy_ptr(policy),
        ctypes.byref(out),
    )
    _check_status(rc, "payoff_check_venue_routing")
    return out


def analyze(
    legs: Sequence[PayoffCompactLegC] | ctypes.Array,
    cfg: PayoffConfigC | None = None,
    policy: PayoffEntitlementPolicyC | None = None,
    engine: PayoffEngine | None = None,
) -> PayoffSummaryC:
    if engine is not None:
        return engine.analyze(legs, cfg=cfg, policy=policy)
    with PayoffEngine() as tmp_engine:
        return tmp_engine.analyze(legs, cfg=cfg, policy=policy)
