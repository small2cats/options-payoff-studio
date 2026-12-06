use clap::{Parser, Subcommand, ValueEnum};
use payoff_core::entitlements::{SeatTier, payoff_cap};
use payoff_core::geometry::ViewportRect;
use payoff_core::models::{BreakevenEvent, Extremum, StrategyPosition};
use payoff_core::presets::StrategyPreset;
use payoff_core::{
    EntitlementPolicy, InteropPayloadV1, analyze_strategy, analyze_venue_isolated, compose_preset,
    compute_geometry_isolated, compute_margin_isolated, compute_risk_isolated, demo_market_chain,
    export_interop_v1, import_interop_v1, sweep_expiration_isolated,
};
use std::fs;
use std::process;

#[derive(Copy, Clone, ValueEnum)]
enum CliTier {
    DmaBasic,
    ElectronicCob,
    FloorInstitutional,
}

#[derive(Parser)]
#[command(
    name = "payoff-cli",
    version,
    about = "Modular CLI for exact O(K log K) N-leg payoff sweeps, margin, venue routing, interop, and SVG charts"
)]
struct Cli {
    /// Seat entitlement tier enforced across subcommands
    #[arg(long, value_enum, default_value_t = CliTier::FloorInstitutional)]
    tier: CliTier,
    /// Optional explicit max legs cap override
    #[arg(long)]
    max_legs: Option<u16>,
    /// Optional comma-separated isolated capability allowlist (forces Custom tier)
    #[arg(long)]
    caps: Option<String>,
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compose a named preset (`IronCondor`, `Cboe16LegCobStrip`, `Floor99LegVolStrip`, etc.)
    Compose {
        #[arg(long, default_value = "SPY")]
        symbol: String,
        #[arg(long, default_value = "IronCondor")]
        preset: String,
        #[arg(long)]
        anchor_strike: Option<f64>,
        #[arg(long, default_value_t = 0)]
        expiry_idx: usize,
    },
    /// Isolated Feature: exact expiration sweep-line P&L, breakevens, and extrema
    Sweep {
        #[arg(long)]
        input: String,
    },
    /// Isolated Feature: CBOE Reg-T & TIMS Portfolio Margin analysis
    Margin {
        #[arg(long)]
        input: String,
    },
    /// Isolated Feature: Exchange venue compliance & ratio validator (Cboe 16/100, BOX 12/QOO, ISE, PHLX, CME)
    VenueCheck {
        #[arg(long)]
        input: String,
    },
    /// Isolated Feature: analytical POP, Expected Value, VaR/CVaR, and risk alerts
    Probability {
        #[arg(long)]
        input: String,
    },
    /// Full policy-governed strategy analysis JSON
    Analyze {
        #[arg(long)]
        input: String,
        #[arg(long)]
        comparison: Option<String>,
    },
    /// Convert options-greeks-engine `payoff-studio-interop.v1.json` <-> `StrategyPosition`
    InteropImport {
        #[arg(long)]
        input: String,
        #[arg(long)]
        export_back: bool,
    },
    /// Render standalone dark institutional SVG payoff diagram
    Svg {
        #[arg(long)]
        input: String,
        #[arg(long)]
        out: String,
        #[arg(long, default_value_t = 920.0)]
        width: f64,
        #[arg(long, default_value_t = 420.0)]
        height: f64,
    },
}

fn build_policy(cli: &Cli) -> EntitlementPolicy {
    let mut pol = match cli.tier {
        CliTier::DmaBasic => EntitlementPolicy::dma_basic(),
        CliTier::ElectronicCob => EntitlementPolicy::electronic_cob(),
        CliTier::FloorInstitutional => EntitlementPolicy::floor_institutional(),
    };
    if let Some(m) = cli.max_legs {
        pol.max_legs = m;
    }
    if let Some(ref csv) = cli.caps {
        pol.tier = SeatTier::Custom;
        pol.payoff_capabilities = csv
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        pol.payoff_mask = payoff_cap::mask_from_names(&pol.payoff_capabilities);
    }
    pol
}

fn read_position(path: &str) -> StrategyPosition {
    let raw = fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("Failed to read {path}: {e}");
        process::exit(2);
    });
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("Invalid StrategyPosition JSON in {path}: {e}");
        process::exit(2);
    })
}

fn format_points(pts: &[payoff_core::Point2D]) -> String {
    pts.iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let cli = Cli::parse();
    let policy = build_policy(&cli);

    let exit_err = |e: payoff_core::PayoffError| -> ! {
        eprintln!("Error: {e}");
        process::exit(3);
    };

    match cli.cmd {
        Command::Compose {
            symbol,
            preset,
            anchor_strike,
            expiry_idx,
        } => {
            let chain = demo_market_chain(&symbol);
            let p = StrategyPreset::from_str_loose(&preset).unwrap_or_else(|| {
                eprintln!("Unknown preset '{preset}'");
                process::exit(2);
            });
            let pos = compose_preset(&chain, p, anchor_strike, expiry_idx).unwrap_or_else(|e| exit_err(e));
            println!("{}", serde_json::to_string_pretty(&pos).unwrap());
        }
        Command::Sweep { input } => {
            let pos = read_position(&input);
            if let Err(e) = policy.validate_position(&pos).and_then(|_| policy.require(payoff_cap::EXPIRATION_SWEEP)) {
                exit_err(e);
            }
            let sw = sweep_expiration_isolated(&pos);
            println!("{}", serde_json::to_string_pretty(&sw).unwrap());
        }
        Command::Margin { input } => {
            let pos = read_position(&input);
            let res = compute_margin_isolated(&pos, &policy).unwrap_or_else(|e| exit_err(e));
            println!("{}", serde_json::to_string_pretty(&res).unwrap());
        }
        Command::VenueCheck { input } => {
            let pos = read_position(&input);
            let res = analyze_venue_isolated(&pos, &policy).unwrap_or_else(|e| exit_err(e));
            println!("{}", serde_json::to_string_pretty(&res).unwrap());
        }
        Command::Probability { input } => {
            let pos = read_position(&input);
            let res = compute_risk_isolated(&pos, &policy).unwrap_or_else(|e| exit_err(e));
            println!("{}", serde_json::to_string_pretty(&res).unwrap());
        }
        Command::Analyze { input, comparison } => {
            let pos = read_position(&input);
            let comp = comparison.as_deref().map(read_position);
            let rep = analyze_strategy(&pos, comp.as_ref(), ViewportRect::default(), &policy)
                .unwrap_or_else(|e| exit_err(e));
            println!("{}", serde_json::to_string_pretty(&rep).unwrap());
        }
        Command::InteropImport { input, export_back } => {
            let raw = fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("Read failed: {e}");
                process::exit(2);
            });
            if export_back {
                let pos: StrategyPosition = serde_json::from_str(&raw).unwrap_or_else(|e| {
                    eprintln!("Invalid position JSON: {e}");
                    process::exit(2);
                });
                let interop = export_interop_v1(&pos, "2026-12-06T00:00:00Z").unwrap_or_else(|e| exit_err(e));
                println!("{}", serde_json::to_string_pretty(&interop).unwrap());
            } else {
                let payload: InteropPayloadV1 = serde_json::from_str(&raw).unwrap_or_else(|e| {
                    eprintln!("Invalid InteropPayloadV1 JSON: {e}");
                    process::exit(2);
                });
                let pos = import_interop_v1(&payload).unwrap_or_else(|e| exit_err(e));
                println!("{}", serde_json::to_string_pretty(&pos).unwrap());
            }
        }
        Command::Svg {
            input,
            out,
            width,
            height,
        } => {
            let pos = read_position(&input);
            if let Err(e) = policy.validate_position(&pos).and_then(|_| policy.require(payoff_cap::CHART_GEOMETRY)) {
                exit_err(e);
            }
            let vp = ViewportRect {
                width,
                height,
                pad_left: 68.0,
                pad_right: 24.0,
                pad_top: 44.0,
                pad_bottom: 38.0,
            };
            let rep = analyze_strategy(&pos, None, vp, &policy).unwrap_or_else(|e| exit_err(e));
            let geom = rep.chart_geometry.unwrap_or_else(|| compute_geometry_isolated(&pos, vp));
            let title = rep
                .venue_report
                .as_ref()
                .map(|v| v.recognized_strategy.as_str())
                .unwrap_or("Payoff Profile");
            let max_p_txt = match rep.extrema.as_ref().map(|e| e.max_profit) {
                Some(Extremum::Unlimited) => "Unlimited".to_string(),
                Some(Extremum::Bounded { pnl, .. }) => format!("${pnl:.0}"),
                None => "--".into(),
            };
            let max_l_txt = match rep.extrema.as_ref().map(|e| e.max_loss) {
                Some(Extremum::Unlimited) => "Unlimited".to_string(),
                Some(Extremum::Bounded { pnl, .. }) => format!("${pnl:.0}"),
                None => "--".into(),
            };
            let be_txt: String = rep
                .breakevens
                .iter()
                .map(|b| match b {
                    BreakevenEvent::Point { spot } => format!("{spot:.2}"),
                    BreakevenEvent::Range { start, end } => format!("{start:.1}..{end:.1}"),
                })
                .collect::<Vec<_>>()
                .join(", ");

            let mut svg = String::with_capacity(4096);
            svg.push_str(&format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n"
            ));
            svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#070A12\" rx=\"8\"/>\n");
            svg.push_str(&format!(
                "<text x=\"68\" y=\"26\" fill=\"#E2E8F0\" font-family=\"ui-monospace,monospace\" font-size=\"13\" font-weight=\"700\">{} · {} ({} legs) | Net ${:.0} | MaxP {} | MaxL {} | BE [{}]</text>\n",
                pos.symbol, title, pos.option_legs.len() + pos.underlying_legs.len(), rep.net_cash_flow, max_p_txt, max_l_txt, be_txt
            ));
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{:.2}\" x2=\"{}\" y2=\"{:.2}\" stroke=\"#475569\" stroke-dasharray=\"4 4\" stroke-width=\"1\"/>\n",
                vp.pad_left, geom.zero_line_y, width - vp.pad_right, geom.zero_line_y
            ));
            if let Some(sx) = geom.spot_line_x {
                svg.push_str(&format!(
                    "<line x1=\"{sx:.2}\" y1=\"{}\" x2=\"{sx:.2}\" y2=\"{}\" stroke=\"#F59E0B\" stroke-dasharray=\"3 3\" stroke-width=\"1\"/>\n",
                    vp.pad_top, height - vp.pad_bottom
                ));
            }
            for poly in &geom.profit_polygons {
                svg.push_str(&format!(
                    "<polygon points=\"{}\" fill=\"#10B981\" fill-opacity=\"0.22\"/>\n",
                    format_points(poly)
                ));
            }
            for poly in &geom.loss_polygons {
                svg.push_str(&format!(
                    "<polygon points=\"{}\" fill=\"#F43F5E\" fill-opacity=\"0.22\"/>\n",
                    format_points(poly)
                ));
            }
            if !geom.t0_polyline.is_empty() {
                svg.push_str(&format!(
                    "<polyline fill=\"none\" stroke=\"#06B6D4\" stroke-width=\"1.6\" stroke-dasharray=\"4 3\" points=\"{}\"/>\n",
                    format_points(&geom.t0_polyline)
                ));
            }
            svg.push_str(&format!(
                "<polyline fill=\"none\" stroke=\"#E2E8F0\" stroke-width=\"2.2\" points=\"{}\"/>\n",
                format_points(&geom.expiration_polyline)
            ));
            for m in &geom.breakeven_markers {
                svg.push_str(&format!(
                    "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"4.2\" fill=\"#F59E0B\" stroke=\"#070A12\" stroke-width=\"1.5\"/>\n",
                    m.x, m.y
                ));
            }
            svg.push_str("</svg>\n");
            fs::write(&out, svg).unwrap_or_else(|e| {
                eprintln!("Failed to write SVG {out}: {e}");
                process::exit(2);
            });
            println!("Wrote SVG diagram to {out}");
        }
    }
}
