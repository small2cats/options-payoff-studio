using System.Runtime.InteropServices;

namespace PayoffStudio.Native;

/// <summary>
/// Status codes returned by all zero-panic <c>payoff_ffi</c> C ABI functions.
/// </summary>
public enum PayoffStatus : int
{
    Ok = 0,
    ErrNullPtr = -1,
    ErrInvalidInput = -2,
    ErrBufferTooSmall = -3,
    ErrEntitlementDenied = -4,
    ErrPanic = -99,
}

/// <summary>
/// Seat entitlement tiers matching <c>schemas/platform-entitlements.v1.json</c>.
/// </summary>
public enum PayoffSeatTier : byte
{
    DmaBasic = 0,
    ElectronicCob = 1,
    FloorInstitutional = 2,
    Custom = 3,
}

/// <summary>
/// Granular capability bitflags for modular isolation and RBAC permission gating.
/// </summary>
[Flags]
public enum PayoffCapability : uint
{
    None = 0u,
    ExpirationSweep = 1u << 0,
    BreakevensExtrema = 1u << 1,
    ChartGeometry = 1u << 2,
    PreExpiryTn = 1u << 3,
    MultiExpiry = 1u << 4,
    GreeksFirstOrder = 1u << 5,
    GreeksHigherOrder = 1u << 6,
    ProbabilityVar = 1u << 7,
    MarginRegT = 1u << 8,
    MarginPmTims = 1u << 9,
    VenueRouting = 1u << 10,
    FloorParQoo = 1u << 11,
    BoxFinancing = 1u << 12,
    WhatIfOverlay = 1u << 13,
    NegativeSpot = 1u << 14,
    InteropBridge = 1u << 15,
    All = 0xFFFFFFFFu,
}

/// <summary>
/// Venue routing eligibility status codes returned in <see cref="PayoffVenueSummaryC"/>.
/// </summary>
public enum PayoffVenueStatus : byte
{
    Eligible = 0,
    FloorRequired = 1,
    Ineligible = 2,
    AssetMismatch = 3,
}

/// <summary>Option contract right (<c>PayoffCompactLegC.right</c>).</summary>
public enum PayoffOptionRight : byte
{
    Call = 0,
    Put = 1,
}

/// <summary>Position direction (<c>PayoffCompactLegC.side</c>).</summary>
public enum PayoffSide : byte
{
    Long = 0,
    Short = 1,
}

/// <summary>Underlying price domain mode (<c>PayoffConfigC.domain_mode</c>).</summary>
public enum PayoffDomainMode : byte
{
    NonNegativeSpot = 0,
    UnboundedSigned = 1,
}

/// <summary>Underlying asset class for margin and venue routing (<c>PayoffConfigC.underlying_class</c>).</summary>
public enum PayoffUnderlyingClass : byte
{
    EquityOrEtf = 0,
    BroadIndex = 1,
    Futures = 2,
}

/// <summary>Margin calculation mode (<c>PayoffConfigC.margin_mode</c>).</summary>
public enum PayoffMarginMode : byte
{
    StrategyBasedRegT = 0,
    PortfolioMarginTims = 1,
}

public enum PayoffFeeModel : byte
{
    None = 0,
    PerContract = 1,
    PerOrder = 2,
    PerContractAndOrder = 3,
}

/// <summary>
/// Configurable per-contract and per-order execution &amp; clearing fee calculator.
/// Pass the computed total into <see cref="PayoffConfigC.TotalFees"/> or <see cref="PayoffStudioClient.SweepExpiration"/>.
/// </summary>
public readonly record struct PayoffFeeSchedule(
    PayoffFeeModel Model = PayoffFeeModel.PerContractAndOrder,
    double PerOptionContract = 0.0,
    double PerOrderFee = 0.0,
    uint OrderCount = 1,
    double PerShareOrFuture = 0.0)
{
    public double ComputeTotalFees(int optionContracts, double underlyingUnits = 0.0)
    {
        double optPart = Math.Max(0, optionContracts) * (double.IsFinite(PerOptionContract) ? Math.Max(0.0, PerOptionContract) : 0.0);
        double undPart = Math.Abs(underlyingUnits) * (double.IsFinite(PerShareOrFuture) ? Math.Max(0.0, PerShareOrFuture) : 0.0);
        double ordPart = OrderCount * (double.IsFinite(PerOrderFee) ? Math.Max(0.0, PerOrderFee) : 0.0);
        return Model switch
        {
            PayoffFeeModel.None => 0.0,
            PayoffFeeModel.PerContract => optPart + undPart,
            PayoffFeeModel.PerOrder => ordPart,
            _ => optPart + undPart + ordPart,
        };
    }
}

/// <summary>
/// C ABI constant definitions mirroring <c>payoff_studio.h</c>.
/// </summary>
public static class PayoffNativeConstants
{
    public const int PAYOFF_OK = 0;
    public const int PAYOFF_ERR_NULL_PTR = -1;
    public const int PAYOFF_ERR_INVALID_INPUT = -2;
    public const int PAYOFF_ERR_BUFFER_TOO_SMALL = -3;
    public const int PAYOFF_ERR_ENTITLEMENT_DENIED = -4;
    public const int PAYOFF_ERR_PANIC = -99;

    public const byte PAYOFF_TIER_DMA_BASIC = 0;
    public const byte PAYOFF_TIER_ELECTRONIC_COB = 1;
    public const byte PAYOFF_TIER_FLOOR_INSTITUTIONAL = 2;
    public const byte PAYOFF_TIER_CUSTOM = 3;

    public const byte PAYOFF_VENUE_ELIGIBLE = 0;
    public const byte PAYOFF_VENUE_FLOOR_REQUIRED = 1;
    public const byte PAYOFF_VENUE_INELIGIBLE = 2;
    public const byte PAYOFF_VENUE_ASSET_MISMATCH = 3;

    public const int MaxSummaryBreakevens = 16;
}

/// <summary>
/// Blittable 40-byte compact leg specification matching <c>PayoffCompactLegC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffCompactLegC
{
    public byte IsOption;
    public PayoffOptionRight Right;
    public PayoffSide Side;
    public byte IsFuture;
    private uint _pad0;
    public double Strike;
    public double EffectivePremium;
    public double Scale;
    public double CashInLieuPerUnit;

    public static PayoffCompactLegC Option(
        PayoffOptionRight right,
        PayoffSide side,
        double strike,
        double effectivePremium,
        double scale = 100.0,
        double cashInLieuPerUnit = 0.0) => new()
    {
        IsOption = 1,
        Right = right,
        Side = side,
        IsFuture = 0,
        _pad0 = 0,
        Strike = strike,
        EffectivePremium = effectivePremium,
        Scale = scale,
        CashInLieuPerUnit = cashInLieuPerUnit,
    };

    public static PayoffCompactLegC Equity(
        PayoffSide side,
        double entryPrice,
        double shares = 100.0,
        double cashInLieuPerUnit = 0.0) => new()
    {
        IsOption = 0,
        Right = PayoffOptionRight.Call,
        Side = side,
        IsFuture = 0,
        _pad0 = 0,
        Strike = 0.0,
        EffectivePremium = entryPrice,
        Scale = shares,
        CashInLieuPerUnit = cashInLieuPerUnit,
    };

    public static PayoffCompactLegC Future(
        PayoffSide side,
        double entryPrice,
        double scale,
        double cashInLieuPerUnit = 0.0) => new()
    {
        IsOption = 0,
        Right = PayoffOptionRight.Call,
        Side = side,
        IsFuture = 1,
        _pad0 = 0,
        Strike = 0.0,
        EffectivePremium = entryPrice,
        Scale = scale,
        CashInLieuPerUnit = cashInLieuPerUnit,
    };
}

/// <summary>
/// Blittable 8-byte seat entitlement policy matching <c>PayoffEntitlementPolicyC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffEntitlementPolicyC
{
    public PayoffCapability CapabilityMask;
    public ushort MaxLegs;
    public PayoffSeatTier Tier;
    private byte _pad0;

    public PayoffEntitlementPolicyC(PayoffCapability capabilityMask, ushort maxLegs, PayoffSeatTier tier)
    {
        CapabilityMask = capabilityMask;
        MaxLegs = maxLegs;
        Tier = tier;
        _pad0 = 0;
    }
}

/// <summary>
/// Blittable 56-byte analysis configuration matching <c>PayoffConfigC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffConfigC
{
    public double Spot;
    public double TotalFees;
    public double RiskFreeRate;
    public double DividendYield;
    public double HistoricalVolatility;
    public double TimeToExpiryYears;
    public PayoffDomainMode DomainMode;
    public PayoffUnderlyingClass UnderlyingClass;
    public PayoffMarginMode MarginMode;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;

    public static PayoffConfigC Default(
        double spot = 100.0,
        double totalFees = 0.0,
        double riskFreeRate = 0.045,
        double dividendYield = 0.0,
        double historicalVolatility = 0.20,
        double timeToExpiryYears = 30.0 / 365.0,
        PayoffDomainMode domainMode = PayoffDomainMode.NonNegativeSpot,
        PayoffUnderlyingClass underlyingClass = PayoffUnderlyingClass.EquityOrEtf,
        PayoffMarginMode marginMode = PayoffMarginMode.StrategyBasedRegT) => new()
    {
        Spot = spot,
        TotalFees = totalFees,
        RiskFreeRate = riskFreeRate,
        DividendYield = dividendYield,
        HistoricalVolatility = historicalVolatility,
        TimeToExpiryYears = timeToExpiryYears,
        DomainMode = domainMode,
        UnderlyingClass = underlyingClass,
        MarginMode = marginMode,
        _pad0 = 0,
        _pad1 = 0,
        _pad2 = 0,
        _pad3 = 0,
        _pad4 = 0,
    };
}

/// <summary>
/// Blittable 232-byte sweep, margin, and analytical risk summary matching <c>PayoffSummaryC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct PayoffSummaryC
{
    public double NetCashFlow;
    public double LeftSlope;
    public double RightSlope;
    public double PnlAtZero;
    public double MaxProfit;
    public double MaxLoss;
    public byte MaxProfitUnlimited;
    public byte MaxLossUnlimited;
    public ushort BreakevenCount;
    public uint UniqueKinks;
    public double RegTMargin;
    public double PortfolioMargin;
    public double ProbabilityOfProfit;
    public double ExpectedValue;
    public double Var95;
    public double Cvar95;
    public fixed double Breakevens[16];

    public readonly bool IsMaxProfitUnlimited => MaxProfitUnlimited != 0;
    public readonly bool IsMaxLossUnlimited => MaxLossUnlimited != 0;

    public double GetBreakeven(int index)
    {
        if ((uint)index >= PayoffNativeConstants.MaxSummaryBreakevens)
        {
            throw new ArgumentOutOfRangeException(nameof(index));
        }
        return Breakevens[index];
    }

    public double[] GetBreakevens()
    {
        int count = Math.Min((int)BreakevenCount, PayoffNativeConstants.MaxSummaryBreakevens);
        if (count == 0)
        {
            return Array.Empty<double>();
        }
        var result = new double[count];
        for (int i = 0; i < count; i++)
        {
            result[i] = Breakevens[i];
        }
        return result;
    }
}

/// <summary>
/// Blittable 16-byte 2D viewport point matching <c>PayoffPoint2DC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffPoint2DC
{
    public double X;
    public double Y;

    public PayoffPoint2DC(double x, double y)
    {
        X = x;
        Y = y;
    }
}

/// <summary>
/// Blittable 48-byte chart viewport definition matching <c>PayoffViewportC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffViewportC
{
    public double Width;
    public double Height;
    public double PadLeft;
    public double PadRight;
    public double PadTop;
    public double PadBottom;

    public static PayoffViewportC Default(
        double width = 800.0,
        double height = 360.0,
        double padLeft = 64.0,
        double padRight = 20.0,
        double padTop = 24.0,
        double padBottom = 34.0) => new()
    {
        Width = width,
        Height = height,
        PadLeft = padLeft,
        PadRight = padRight,
        PadTop = padTop,
        PadBottom = padBottom,
    };
}

/// <summary>
/// Blittable 80-byte pre-tessellated chart geometry bounds and counts matching <c>PayoffGeometryStatsC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffGeometryStatsC
{
    public double XMin;
    public double XMax;
    public double YMin;
    public double YMax;
    public double ZeroLineY;
    public double SpotLineX;
    public byte HasSpotLine;
    private byte _pad0_0;
    private byte _pad0_1;
    private byte _pad0_2;
    public uint PolylineLen;
    public uint ProfitVertexCount;
    public uint LossVertexCount;
    public uint BreakevenMarkerCount;
    public uint ProfitPolygonCount;
    public uint LossPolygonCount;
    private uint _pad1;

    public readonly bool HasSpot => HasSpotLine != 0;
}

/// <summary>
/// Blittable 40-byte multi-venue eligibility and box-spread financing summary matching <c>PayoffVenueSummaryC</c>.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct PayoffVenueSummaryC
{
    public uint TotalLegs;
    public uint GcdFactor;
    public PayoffVenueStatus CboeCobStatus;
    public PayoffVenueStatus CboeFloorStatus;
    public PayoffVenueStatus BoxCobStatus;
    public PayoffVenueStatus BoxQooStatus;
    public PayoffVenueStatus NysePillarStatus;
    public PayoffVenueStatus NasdaqIseStatus;
    public PayoffVenueStatus NasdaqPhlxStatus;
    public PayoffVenueStatus CmeUdsStatus;
    public byte IsBoxSpread;
    private byte _pad0_0;
    private byte _pad0_1;
    private byte _pad0_2;
    private byte _pad0_3;
    private byte _pad0_4;
    private byte _pad0_5;
    private byte _pad0_6;
    public double BoxImpliedRate;
    public double BoxSpreadBps;

    public readonly bool HasBoxSpread => IsBoxSpread != 0;
}
