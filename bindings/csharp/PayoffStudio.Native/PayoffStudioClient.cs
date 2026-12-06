using System.Runtime.InteropServices;

namespace PayoffStudio.Native;

internal static unsafe partial class NativeMethods
{
    private const string LibName = "payoff_ffi";

    [LibraryImport(LibName)]
    internal static partial nint payoff_engine_new();

    [LibraryImport(LibName)]
    internal static partial void payoff_engine_free(nint handle);

    [LibraryImport(LibName)]
    internal static partial PayoffEntitlementPolicyC payoff_policy_preset(byte tier);

    [LibraryImport(LibName)]
    internal static partial int payoff_sweep_expiration(
        nint handle,
        PayoffCompactLegC* legs,
        nuint legCount,
        double totalFees,
        byte domainMode,
        PayoffEntitlementPolicyC* policy,
        PayoffSummaryC* outSummary);

    [LibraryImport(LibName)]
    internal static partial int payoff_compute_chart_geometry(
        PayoffCompactLegC* legs,
        nuint legCount,
        PayoffConfigC* cfg,
        PayoffViewportC* viewport,
        PayoffEntitlementPolicyC* policy,
        PayoffPoint2DC* outPolyline,
        nuint polylineCap,
        PayoffPoint2DC* outProfitVerts,
        nuint profitVertsCap,
        uint* outProfitPolyLens,
        nuint profitPolyCap,
        PayoffPoint2DC* outLossVerts,
        nuint lossVertsCap,
        uint* outLossPolyLens,
        nuint lossPolyCap,
        PayoffPoint2DC* outBeMarkers,
        nuint beCap,
        PayoffGeometryStatsC* outStats);

    [LibraryImport(LibName)]
    internal static partial int payoff_compute_margin_isolated(
        PayoffCompactLegC* legs,
        nuint legCount,
        PayoffConfigC* cfg,
        PayoffEntitlementPolicyC* policy,
        double* outRegTMargin,
        double* outPortfolioMargin,
        double* outBuyingPowerEffect);

    [LibraryImport(LibName)]
    internal static partial int payoff_check_venue_routing(
        PayoffCompactLegC* legs,
        nuint legCount,
        byte isFutures,
        PayoffEntitlementPolicyC* policy,
        PayoffVenueSummaryC* outVenue);

    [LibraryImport(LibName)]
    internal static partial int payoff_engine_analyze(
        nint handle,
        PayoffCompactLegC* legs,
        nuint legCount,
        PayoffConfigC* cfg,
        PayoffEntitlementPolicyC* policy,
        PayoffSummaryC* outSummary);
}

/// <summary>
/// Exception thrown when a <c>payoff_ffi</c> native call returns a non-zero <see cref="PayoffStatus"/> code.
/// </summary>
public sealed class PayoffNativeException : InvalidOperationException
{
    public PayoffStatus Status { get; }

    public PayoffNativeException(PayoffStatus status, string operation)
        : base($"{operation} failed with status {status} ({(int)status}).")
    {
        Status = status;
    }
}

/// <summary>
/// SafeHandle-managed wrapper around a reusable native <c>PayoffEngineHandle</c> scratch workspace.
/// Reusing one instance per worker/UI thread guarantees zero Rust heap allocations on expiration sweeps.
/// </summary>
public sealed class PayoffEngineHandle : SafeHandle
{
    public PayoffEngineHandle()
        : base(IntPtr.Zero, ownsHandle: true)
    {
        nint ptr = NativeMethods.payoff_engine_new();
        if (ptr == IntPtr.Zero)
        {
            throw new OutOfMemoryException("payoff_engine_new returned NULL.");
        }
        SetHandle(ptr);
    }

    public override bool IsInvalid => handle == IntPtr.Zero;

    protected override bool ReleaseHandle()
    {
        NativeMethods.payoff_engine_free(handle);
        return true;
    }

    /// <summary>
    /// Runs an exact O(K log K) expiration sweep-line using this handle's pre-allocated scratch buffers.
    /// </summary>
    public PayoffSummaryC SweepExpiration(
        ReadOnlySpan<PayoffCompactLegC> legs,
        double totalFees,
        PayoffDomainMode domainMode,
        in PayoffEntitlementPolicyC policy)
        => PayoffStudioClient.SweepExpiration(this, legs, totalFees, domainMode, in policy);

    /// <summary>
    /// Runs full policy-governed analysis (sweep, Reg-T/TIMS margin, and POP/EV/VaR/CVaR).
    /// </summary>
    public PayoffSummaryC Analyze(
        ReadOnlySpan<PayoffCompactLegC> legs,
        in PayoffConfigC config,
        in PayoffEntitlementPolicyC policy)
        => PayoffStudioClient.Analyze(this, legs, in config, in policy);
}

/// <summary>
/// High-level, zero-copy .NET 8 wrapper over <c>libpayoff_ffi</c> for WPF / WinForms desktop OMS integration.
/// </summary>
/// <remarks>
/// <para>
/// Example WPF <c>DrawingContext</c> rendering from <c>payoff_compute_chart_geometry</c>:
/// </para>
/// <code>
/// // 1. Query required vertex/polygon counts (pass empty spans) or reuse pre-sized scratch arrays:
/// var status = PayoffStudioClient.TryComputeChartGeometry(
///     legs, in cfg, in viewport, in policy,
///     polyline, profitVerts, profitPolyLens, lossVerts, lossPolyLens, beMarkers, out var stats);
///
/// // 2. Inside OnRender(DrawingContext dc) in a WPF desktop OMS:
/// static void DrawShadedPolygons(
///     DrawingContext dc, Brush fill,
///     ReadOnlySpan&lt;PayoffPoint2DC&gt; verts, ReadOnlySpan&lt;uint&gt; polyLens, int polyCount)
/// {
///     int cursor = 0;
///     for (int p = 0; p &lt; polyCount; p++)
///     {
///         int len = (int)polyLens[p];
///         if (len &lt; 3) { cursor += len; continue; }
///         var geom = new StreamGeometry();
///         using (StreamGeometryContext ctx = geom.Open())
///         {
///             ctx.BeginFigure(new Point(verts[cursor].X, verts[cursor].Y), isFilled: true, isClosed: true);
///             for (int i = 1; i &lt; len; i++)
///                 ctx.LineTo(new Point(verts[cursor + i].X, verts[cursor + i].Y), isStroked: false, isSmoothJoin: false);
///         }
///         geom.Freeze();
///         dc.DrawGeometry(fill, null, geom);
///         cursor += len;
///     }
/// }
///
/// DrawShadedPolygons(dc, profitBrush, profitVerts, profitPolyLens, (int)stats.ProfitPolygonCount);
/// DrawShadedPolygons(dc, lossBrush, lossVerts, lossPolyLens, (int)stats.LossPolygonCount);
/// </code>
/// </remarks>
public static class PayoffStudioClient
{
    /// <summary>
    /// Returns a preset entitlement policy for the requested seat tier.
    /// </summary>
    public static PayoffEntitlementPolicyC PolicyPreset(PayoffSeatTier tier)
        => NativeMethods.payoff_policy_preset((byte)tier);

    /// <summary>
    /// Isolated Feature 1: Exact O(K log K) expiration sweep-line, breakevens, and extrema.
    /// </summary>
    public static unsafe PayoffSummaryC SweepExpiration(
        PayoffEngineHandle handle,
        ReadOnlySpan<PayoffCompactLegC> legs,
        double totalFees,
        PayoffDomainMode domainMode,
        in PayoffEntitlementPolicyC policy)
    {
        ArgumentNullException.ThrowIfNull(handle);
        PayoffSummaryC summary = default;
        bool addedRef = false;
        try
        {
            handle.DangerousAddRef(ref addedRef);
            fixed (PayoffCompactLegC* pLegs = legs)
            fixed (PayoffEntitlementPolicyC* pPolicy = &policy)
            {
                int rc = NativeMethods.payoff_sweep_expiration(
                    handle.DangerousGetHandle(),
                    pLegs,
                    (nuint)legs.Length,
                    totalFees,
                    (byte)domainMode,
                    pPolicy,
                    &summary);
                ThrowIfError(rc, nameof(NativeMethods.payoff_sweep_expiration));
            }
            return summary;
        }
        finally
        {
            if (addedRef)
            {
                handle.DangerousRelease();
            }
        }
    }

    /// <summary>
    /// Overload for <see cref="SweepExpiration(PayoffEngineHandle, ReadOnlySpan{PayoffCompactLegC}, double, PayoffDomainMode, in PayoffEntitlementPolicyC)"/>
    /// accepting <see cref="Span{PayoffCompactLegC}"/> and defaulting to <see cref="PayoffSeatTier.FloorInstitutional"/>.
    /// </summary>
    public static PayoffSummaryC SweepExpiration(
        PayoffEngineHandle handle,
        Span<PayoffCompactLegC> legs,
        double totalFees = 0.0,
        PayoffDomainMode domainMode = PayoffDomainMode.NonNegativeSpot)
    {
        PayoffEntitlementPolicyC policy = PolicyPreset(PayoffSeatTier.FloorInstitutional);
        return SweepExpiration(handle, (ReadOnlySpan<PayoffCompactLegC>)legs, totalFees, domainMode, in policy);
    }

    /// <summary>
    /// Isolated Feature 2: Populates caller-owned spans with pre-tessellated chart polyline,
    /// profit/loss polygons, and breakeven markers. Pass empty spans to query required sizes via <paramref name="outStats"/>.
    /// </summary>
    public static unsafe PayoffStatus TryComputeChartGeometry(
        ReadOnlySpan<PayoffCompactLegC> legs,
        in PayoffConfigC config,
        in PayoffViewportC viewport,
        in PayoffEntitlementPolicyC policy,
        Span<PayoffPoint2DC> outPolyline,
        Span<PayoffPoint2DC> outProfitVerts,
        Span<uint> outProfitPolyLens,
        Span<PayoffPoint2DC> outLossVerts,
        Span<uint> outLossPolyLens,
        Span<PayoffPoint2DC> outBreakevenMarkers,
        out PayoffGeometryStatsC outStats)
    {
        PayoffGeometryStatsC stats = default;
        fixed (PayoffCompactLegC* pLegs = legs)
        fixed (PayoffConfigC* pCfg = &config)
        fixed (PayoffViewportC* pVp = &viewport)
        fixed (PayoffEntitlementPolicyC* pPol = &policy)
        fixed (PayoffPoint2DC* pPolyline = outPolyline)
        fixed (PayoffPoint2DC* pProfitVerts = outProfitVerts)
        fixed (uint* pProfitLens = outProfitPolyLens)
        fixed (PayoffPoint2DC* pLossVerts = outLossVerts)
        fixed (uint* pLossLens = outLossPolyLens)
        fixed (PayoffPoint2DC* pBe = outBreakevenMarkers)
        {
            int rc = NativeMethods.payoff_compute_chart_geometry(
                pLegs,
                (nuint)legs.Length,
                pCfg,
                pVp,
                pPol,
                pPolyline,
                (nuint)outPolyline.Length,
                pProfitVerts,
                (nuint)outProfitVerts.Length,
                pProfitLens,
                (nuint)outProfitPolyLens.Length,
                pLossVerts,
                (nuint)outLossVerts.Length,
                pLossLens,
                (nuint)outLossPolyLens.Length,
                pBe,
                (nuint)outBreakevenMarkers.Length,
                &stats);
            outStats = stats;
            return (PayoffStatus)rc;
        }
    }

    /// <summary>
    /// Queries geometry stats and fills caller-owned spans, throwing <see cref="PayoffNativeException"/> on failure.
    /// </summary>
    public static void ComputeChartGeometry(
        Span<PayoffCompactLegC> legs,
        in PayoffConfigC config,
        in PayoffViewportC viewport,
        in PayoffEntitlementPolicyC policy,
        Span<PayoffPoint2DC> outPolyline,
        Span<PayoffPoint2DC> outProfitVerts,
        Span<uint> outProfitPolyLens,
        Span<PayoffPoint2DC> outLossVerts,
        Span<uint> outLossPolyLens,
        Span<PayoffPoint2DC> outBreakevenMarkers,
        out PayoffGeometryStatsC outStats)
    {
        PayoffStatus status = TryComputeChartGeometry(
            legs,
            in config,
            in viewport,
            in policy,
            outPolyline,
            outProfitVerts,
            outProfitPolyLens,
            outLossVerts,
            outLossPolyLens,
            outBreakevenMarkers,
            out outStats);
        ThrowIfError((int)status, nameof(NativeMethods.payoff_compute_chart_geometry));
    }

    /// <summary>
    /// Isolated Feature 3: Computes CBOE Reg-T and TIMS Portfolio Margin plus buying power effect.
    /// </summary>
    public static unsafe void ComputeMarginIsolated(
        ReadOnlySpan<PayoffCompactLegC> legs,
        in PayoffConfigC config,
        in PayoffEntitlementPolicyC policy,
        out double regTMargin,
        out double portfolioMargin,
        out double buyingPowerEffect)
    {
        double regT = 0.0;
        double pm = 0.0;
        double bpe = 0.0;
        fixed (PayoffCompactLegC* pLegs = legs)
        fixed (PayoffConfigC* pCfg = &config)
        fixed (PayoffEntitlementPolicyC* pPol = &policy)
        {
            int rc = NativeMethods.payoff_compute_margin_isolated(
                pLegs,
                (nuint)legs.Length,
                pCfg,
                pPol,
                &regT,
                &pm,
                &bpe);
            ThrowIfError(rc, nameof(NativeMethods.payoff_compute_margin_isolated));
        }
        regTMargin = regT;
        portfolioMargin = pm;
        buyingPowerEffect = bpe;
    }

    /// <summary>
    /// Isolated Feature 4: Evaluates multi-venue complex order eligibility and box-spread implied financing.
    /// </summary>
    public static unsafe PayoffVenueSummaryC CheckVenueRouting(
        ReadOnlySpan<PayoffCompactLegC> legs,
        bool isFutures,
        in PayoffEntitlementPolicyC policy)
    {
        PayoffVenueSummaryC venue = default;
        fixed (PayoffCompactLegC* pLegs = legs)
        fixed (PayoffEntitlementPolicyC* pPol = &policy)
        {
            int rc = NativeMethods.payoff_check_venue_routing(
                pLegs,
                (nuint)legs.Length,
                isFutures ? (byte)1 : (byte)0,
                pPol,
                &venue);
            ThrowIfError(rc, nameof(NativeMethods.payoff_check_venue_routing));
        }
        return venue;
    }

    /// <summary>
    /// Full policy-governed analysis combining expiration sweep, Reg-T/TIMS margin, and analytical POP/EV/VaR/CVaR.
    /// </summary>
    public static unsafe PayoffSummaryC Analyze(
        PayoffEngineHandle handle,
        ReadOnlySpan<PayoffCompactLegC> legs,
        in PayoffConfigC config,
        in PayoffEntitlementPolicyC policy)
    {
        ArgumentNullException.ThrowIfNull(handle);
        PayoffSummaryC summary = default;
        bool addedRef = false;
        try
        {
            handle.DangerousAddRef(ref addedRef);
            fixed (PayoffCompactLegC* pLegs = legs)
            fixed (PayoffConfigC* pCfg = &config)
            fixed (PayoffEntitlementPolicyC* pPol = &policy)
            {
                int rc = NativeMethods.payoff_engine_analyze(
                    handle.DangerousGetHandle(),
                    pLegs,
                    (nuint)legs.Length,
                    pCfg,
                    pPol,
                    &summary);
                ThrowIfError(rc, nameof(NativeMethods.payoff_engine_analyze));
            }
            return summary;
        }
        finally
        {
            if (addedRef)
            {
                handle.DangerousRelease();
            }
        }
    }

    private static void ThrowIfError(int code, string operation)
    {
        if (code != PayoffNativeConstants.PAYOFF_OK)
        {
            throw new PayoffNativeException((PayoffStatus)code, operation);
        }
    }
}
