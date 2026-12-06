# Options Payoff Studio — Mathematical Specification

**Author**: Umer Farooq Baig ([GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb))

---

## 1. Exact $O(K \log K)$ Sweep-Line Kink Algebra (`sweep.rs`)

For an arbitrary portfolio of $N_{\text{opt}}$ option legs and $N_{\text{und}}$ linear underlying legs (equities or futures), naive expiration valuation requires $O(N \cdot G)$ work across $G$ spot grid samples and cannot guarantee exact vertex alignment at strikes, zero-crossings, or flat segments. `payoff-core` replaces grid sampling with an exact $O(K \log K)$ piecewise-linear sweep-line over the $K \le N_{\text{opt}}$ option strike discontinuities, using pre-allocated `PayoffScratch` buffers (`kinks`, `vertices`, `breakevens`) for **0-byte heap allocation** on repeated evaluations.

### 1.1 Leg Scaling, Corporate-Action Strikes, and Fee Deduction

Given `package_quantity` $Q = \max(1, \text{pkg\_qty})$, leg side sign $s_i \in \{+1, -1\}$ (`Side::Long = 0` $\mapsto +1$, `Side::Short = 1` $\mapsto -1$), multiplier $M_i$ (default `100.0` for options, `1.0` for underlyings), and effective fill price $P_i^{\text{eff}}$ under `FillPolicy` (`NaturalBidAsk`, `Mid`, `SpreadFraction(f)`, or `CustomEntry`):

- **Option legs** (`is_option != 0`): unsigned scale $u_i = \text{ratio}_i \cdot Q \cdot M_i$, signed weight $w_i = s_i u_i$. With corporate-action `cash_in_lieu` $c_i$ (`cash_in_lieu_per_unit` $= c_i / M_i$), the effective strike is:
  $$K_{\text{eff}, i} = \begin{cases} \max\left(0, K_i - \dfrac{c_i}{M_i}\right), & \text{PriceDomainMode::NonNegativeSpot} \\[6pt] K_i - \dfrac{c_i}{M_i}, & \text{PriceDomainMode::UnboundedSigned} \end{cases}$$
- **Underlying legs** (`is_option == 0`): unsigned scale $u_i = |\text{units}_i| \cdot Q \cdot M_i$, signed weight $w_i = s_i u_i$.
- **Total execution & clearing fees** (`StrategyPosition::total_fees`, governed by `FeeModel`):
  $$\begin{aligned}
  C_{\text{unit}} &= \left(\sum_{i \in \text{opt}} \text{ratio}_i \cdot Q\right) \max(0, F_{\text{opt}}) + \left(\sum_{j \in \text{und}} |\text{units}_j| \cdot Q\right) \max(0, F_{\text{und}}) \\
  C_{\text{order}} &= N_{\text{orders}} \cdot \max(0, F_{\text{order}}) \\
  F_{\text{total}} &= \begin{cases}
  0, & \text{FeeModel::None} \\
  C_{\text{unit}}, & \text{FeeModel::PerContract} \\
  C_{\text{order}}, & \text{FeeModel::PerOrder} \\
  C_{\text{unit}} + C_{\text{order}}, & \text{FeeModel::PerContractAndOrder}
  \end{cases}
  \end{aligned}$$
  where $N_{\text{orders}} = \text{order\_count}$ models single-ticket Complex Order Book spreads ($N_{\text{orders}} = 1$), separately legged tickets ($N_{\text{orders}} = N_{\text{legs}}$), or round-trip open/close ticket counts. Non-finite or negative rates clamp to `0`, and when both `option_legs` and `underlying_legs` are empty, $F_{\text{total}} = 0$.
  Deducting $F_{\text{total}}$ from both $y_0$ and $\text{CF}_{\text{net}}$ shifts the entire expiration and $T+n$ P&L curves downward by $F_{\text{total}}$ and automatically moves every analytical breakeven by $\Delta P / |m_{\text{seg}}|$ (inward for net-credit spreads, outward for net-debit positions).

### 1.2 Unified Affine Baseline $(y_0, m_0)$ and Unified $+\,w_i$ Kink Representation

Initialize the leftmost affine baseline $P(S) = y_0 + m_0 S$ on $(-\infty, K_1]$ and `net_cash_flow`:
$$y_0 \leftarrow -F_{\text{total}}, \qquad m_0 \leftarrow 0, \qquad \text{CF}_{\text{net}} \leftarrow -F_{\text{total}}$$

Every leg updates $(y_0, m_0)$, $\text{CF}_{\text{net}}$, and the kink array (`KinkNode { strike, delta_slope }`) using the piecewise-linear decomposition $(K_{\text{eff}} - S)^+ = (K_{\text{eff}} - S) + (S - K_{\text{eff}})^+$ for puts:

| Leg Type | `net_cash_flow` Contribution | $y_0$ Shift | $m_0$ Shift | Emitted `KinkNode` |
| :--- | :--- | :--- | :--- | :--- |
| **Call** (`right = 0`) | $-w_i P_i^{\text{eff}}$ | $-w_i P_i^{\text{eff}}$ | $0$ | $(K_{\text{eff}, i},\; +w_i)$ |
| **Put** (`right = 1`) | $-w_i P_i^{\text{eff}}$ | $+w_i (K_{\text{eff}, i} - P_i^{\text{eff}})$ | $-w_i$ | $(K_{\text{eff}, i},\; +w_i)$ |
| **Equity** (`is_future = 0`) | $-w_i P_i^{\text{eff}}$ | $-w_i P_i^{\text{eff}}$ | $+w_i$ | None |
| **Future** (`is_future = 1`) | $0$ (variation margin only) | $-w_i P_i^{\text{eff}}$ | $+w_i$ | None |

Notice the algebraic unification: **both Calls and Puts emit $\Delta m = +w_i$** at $K_{\text{eff}, i}$, while Puts shift $(y_0, m_0)$ by $(+w_i(K_{\text{eff},i} - P_i^{\text{eff}}), -w_i)$ beforehand. For futures (`is_future = 1`), upfront cash outlay is zero (`net_cash_flow` excludes $-w_i P_i^{\text{eff}}$) while linear variation margin P&L $w_i (S - P_i^{\text{eff}})$ is preserved exactly in $(y_0, m_0)$.

### 1.3 Sorting, Coalescing, and $O(\log K)$ Point Evaluation

1. **In-place sort**: `scratch.kinks.sort_unstable_by(|a, b| a.strike.total_cmp(&b.strike))` ($O(K \log K)$, zero heap allocation for `Copy` `KinkNode` elements).
2. **In-place kink coalescing**: adjacent kinks satisfying $|K_j - K_i| \le \text{KINK\_EPS}$ ($\text{KINK\_EPS} = 10^{-9}$) sum their `delta_slope` values into a single node; nodes with $|\sum \Delta m| \le \text{SLOPE\_EPS}$ ($\text{SLOPE\_EPS} = 10^{-12}$) are elided (e.g., synthetic box spreads or offsetting butterfly wings cancel to flat slope).
3. **Domain folding and sweep**:
   - Under `NonNegativeSpot`, any kinks with $K \le 10^{-9}$ are folded into $S = 0$ via $y_0 \mathrel{+}= \Delta m \cdot (-K)$, $m_{\text{cur}} \mathrel{+}= \Delta m$, emitting the anchor `CurveVertex { spot: 0.0, pnl: y0, slope_right: cur_slope }`. Each remaining kink $K_i$ advances $y_i = y_{i-1} + m_{\text{cur}}(K_i - K_{i-1})$ and $m_{\text{cur}} \mathrel{+}= \Delta m_i$.
   - Under `UnboundedSigned`, the first kink $K_1$ is initialized directly from the affine baseline $y_1 = y_0 + m_0 K_1$, preserving negative-spot support (e.g., WTI crude futures/options).
   - If zero kinks remain (pure linear equity/future or flat synthetic box), a single vertex at $S = 0$ with `(y0, cur_slope)` is emitted.
4. **Binary-search query (`evaluate_vertices_at`)**: for any $S$, if $S \le v_0.\text{spot}$ then $P(S) = v_0.\text{pnl} + m_{\text{left}}(S - v_0.\text{spot})$; otherwise binary search locates the enclosing vertex $v_{\text{idx}}$ and returns $v_{\text{idx}}.\text{pnl} + v_{\text{idx}}.\text{slope\_right}(S - v_{\text{idx}}.\text{spot})$ in $O(\log K)$ time.

---

## 2. Analytical Breakeven Completeness & Flat Ranges (`breakeven.rs`)

Fixed-window tail probing (e.g., `max_strike + 1000`) fails on high-priced underlyings, deep ratio spreads, or unbounded negative-price domains. `solve_breakevens_into` solves all exact zeros of the piecewise-linear vertex curve `vertices` analytically with tolerances $\text{PNL\_EPS} = 10^{-8}$, $\text{SLOPE\_EPS} = 10^{-12}$, and $\text{BE\_EPS} = 10^{-7}$:

1. **Open Left Ray $(-\infty, v_0.\text{spot})$ (`UnboundedSigned` only)**:
   When $|m_{\text{left}}| > 10^{-12}$, solve $S^* = v_0.\text{spot} - v_0.\text{pnl} / m_{\text{left}}$. If finite and $S^* < v_0.\text{spot} - 10^{-7}$, emit `BreakevenEvent::Point { spot: S* }`.
2. **Interior Bounded Segments $[a.\text{spot}, b.\text{spot}]$**:
   - **Flat zero segment**: if $|a.\text{pnl}| \le 10^{-8}$ and $|b.\text{pnl}| \le 10^{-8}$, emit `BreakevenEvent::Range { start: a.spot, end: b.spot }`. If $|b.\text{spot} - a.\text{spot}| \le 10^{-7}$, collapse to `Point`. Adjacent `Range` events with $|r_{\text{prev}}.\text{end} - a.\text{spot}| \le 10^{-7}$ (or a preceding `Point` touching $a.\text{spot}$) are **coalesced in place** into a single contiguous `Range`.
   - **Left vertex zero**: if $|a.\text{pnl}| \le 10^{-8}$, emit `Point { spot: a.spot }`.
   - **Strict sign crossing**: if $a.\text{pnl}$ and $b.\text{pnl}$ have opposite signs outside $\pm 10^{-8}$ and $|a.\text{pnl} - b.\text{pnl}| > 10^{-15}$, emit the exact linear root:
     $$S^* = a.\text{spot} + (b.\text{spot} - a.\text{spot})\frac{a.\text{pnl}}{a.\text{pnl} - b.\text{pnl}}$$
3. **Final Vertex Touch**: if $|v_{\text{last}}.\text{pnl}| \le 10^{-8}$, emit `Point { spot: v_last.spot }` (deduplicated against an adjacent `Point` or `Range` within $10^{-7}$).
4. **Open Right Ray $[v_{\text{last}}.\text{spot}, +\infty)$**:
   When $|v_{\text{last}}.\text{slope\_right}| > 10^{-12}$, solve $S^* = v_{\text{last}}.\text{spot} - v_{\text{last}}.\text{pnl} / v_{\text{last}}.\text{slope\_right}$. If finite and $S^* > v_{\text{last}}.\text{spot} + 10^{-7}$, emit `Point { spot: S* }`. Values within $|S^*| < 10^{-11}$ snap to `0.0`.

---

## 3. Dual-Tail Extrema & Zero-Boundary Flags (`extrema.rs`)

Because a continuous piecewise-linear function attains all finite extrema at its vertices (or diverges monotonically along an open tail ray), `compute_extrema` determines global `PayoffExtrema` in a single $O(K)$ pass with $\text{SLOPE\_EPS} = 10^{-12}$:

- **Unboundedness Conditions** ($m_{\text{right}} = v_{\text{last}}.\text{slope\_right}$):
  $$\text{unlimited\_profit} \iff (m_{\text{right}} > 10^{-12}) \;\lor\; (\text{UnboundedSigned} \land m_{\text{left}} < -10^{-12})$$
  $$\text{unlimited\_loss} \iff (m_{\text{right}} < -10^{-12}) \;\lor\; (\text{UnboundedSigned} \land m_{\text{left}} > 10^{-12})$$
- **Bounded Extrema**: if bounded, scan `vertices` for $\arg\max_i v_i.\text{pnl}$ and $\arg\min_i v_i.\text{pnl}$, returning `Extremum::Bounded { pnl, spot, at_zero_boundary }` (snapping $|x| < 10^{-11}$ to `0.0`), where:
  $$\text{at\_zero\_boundary} \iff (\text{domain\_mode} = \text{NonNegativeSpot}) \land (v^*.\text{spot} \le 10^{-9})$$
  This explicitly flags zero-bound peaks/troughs such as Long Call max loss at $S=0$, Long Put max profit at $S=0$, and Short Put max loss at $S=0$.

---

## 4. Pre-Expiration ($T+0$, $T+k$) & Multi-Expiration Valuation (`theoretical.rs`)

### 4.1 Generalized BSM, Schroder Escrowed Dividends, and Bachelier Fallback

For remaining time to expiry $\tau = \max(0, T_i - t_{\text{elapsed}})$, interpolated zero-curve rate $r = \text{rate\_at}(\tau) + \Delta r$, continuous dividend yield $q$, shifted volatility $\sigma = \max(10^{-4}, \sigma_i + \Delta\sigma)$, and parity sign $\eta = +1$ (Call) or $-1$ (Put):

1. **At Expiry ($\tau \le 10^{-12}$)**: returns intrinsic $(\eta(S_{\text{raw}} - K))^+$, with step delta $\eta$, $0.5\eta$ at-the-money, or $0$.
2. **Bachelier Normal Fallback ($S_{\text{raw}} \le 10^{-12}$ or $K \le 10^{-12}$)**:
   For `UnboundedSigned` futures/spread domains with non-positive spot or strike, `bsm_greeks` switches to Bachelier normal pricing with $\sigma_N = \max(10^{-4}, \sigma \cdot \max(|S_{\text{raw}}|, |K|, 10.0))$ and $d = (S_{\text{raw}} - K) / (\sigma_N \sqrt{\tau})$:
   $$V_{\text{Bach}} = e^{-r\tau}\left[\eta(S_{\text{raw}} - K)\Phi(\eta d) + \sigma_N\sqrt{\tau}\,\phi(d)\right]$$
   with closed-form normal `delta`, `gamma`, `vega`, `theta`, and `rho = -tau * V_Bach`.
3. **Schroder Escrowed Discrete Dividends**:
   All scheduled dividends $D_j$ with $t_j \in (t_{\text{elapsed}} + 10^{-9},\; t_{\text{elapsed}} + \tau + 10^{-9}]$ are discounted to the valuation slice:
   $$\text{PV}_{\text{div}} = \sum_j D_j e^{-r (t_j - t_{\text{elapsed}})}, \qquad S = \max(10^{-12},\; S_{\text{raw}} - \text{PV}_{\text{div}})$$
4. **Generalized BSM & 11 Analytical Greeks**:
   With cost-of-carry $b = r - q$, $d_1 = \frac{\ln(S/K) + (b + \tfrac{1}{2}\sigma^2)\tau}{\sigma\sqrt{\tau}}$, and $d_2 = d_1 - \sigma\sqrt{\tau}$:
   - **1st Order**: `theoretical_value`, `delta`, `vega`, `theta`, `rho`
   - **2nd Order**: `gamma`, `vanna` ($-e^{-q\tau}\phi(d_1)d_2/\sigma$), `volga` ($\mathcal{V} d_1 d_2 / \sigma$), `charm`
   - **3rd Order**: `speed`, `zomma`, `color`
   - **Portfolio Scaling** (`leg_greeks`): `vega`, `rho`, `vanna`, `zomma` scale by $0.01$ (per 1% move); `volga` scales by $0.0001$; `theta`, `charm`, `color` divide by `DayCountConvention::days_per_year()` (`Act365` $= 365$, `Act252` $= 252$, `IntradayMarketMinutes` $= 252 \times 390$).

### 4.2 Bjerksund-Stensland (2002) American Approximation & Genz Bivariate Normal CDF

For American options (`ExerciseStyle::American` with $\tau > 10^{-12}, \sigma > 10^{-12}, S_{\text{raw}} > 10^{-12}, K > 10^{-12}$):

- **Call** (`american_call_2002(S, X, t, r, b, sigma)`): if $b \ge r$, early exercise is suboptimal and European BSM is exact. Otherwise, define the two-stage exercise horizon $t_1 = \tfrac{1}{2}(\sqrt{5} - 1)t$ and remaining time $\tau_{\text{rem}} = t - t_1$:
  $$\beta = \left(\frac{1}{2} - \frac{b}{\sigma^2}\right) + \sqrt{\left(\frac{b}{\sigma^2} - \frac{1}{2}\right)^2 + \frac{2r}{\sigma^2}}, \qquad B_\infty = \frac{\beta}{\beta - 1} X, \qquad B_0 = \max\left(X, \frac{r}{r - b} X\right)$$
  $$h_1 = -\left(b\,\tau_{\text{rem}} + 2\sigma\sqrt{\tau_{\text{rem}}}\right)\frac{X^2}{(B_\infty - B_0)B_0}, \qquad h_2 = -\left(b\,t + 2\sigma\sqrt{t}\right)\frac{X^2}{(B_\infty - B_0)B_0}$$
  $$I_1 = B_0 + (B_\infty - B_0)(1 - e^{h_1}), \qquad I_2 = B_0 + (B_\infty - B_0)(1 - e^{h_2})$$
  If $S \ge I_2$, value is $S - X$; else the closed-form combination of $\phi(S, t_1, \gamma, H, I_2)$ and $\psi(S, t, \gamma, H, I_2, I_1, t_1)$ is floored by $\max(V_{\text{Eur}}, \max(0, S - X))$.
- **Put via Put-Call Transformation**:
  $$P_{\text{Am}}(S, K, t, r, b, \sigma) = C_{\text{Am}}(K, S, t, r - b, -b, \sigma)$$
- **Bivariate Normal CDF $M(a, b, \rho)$ (`bivariate_norm_cdf`)**: implements Genz (2004) 10-point Gauss-Legendre quadrature (`X10`, `W10`) with split regimes for $|\rho| < 0.925$ and high-correlation tails $|\rho| \ge 0.925$.
- **American Greeks (`leg_greeks`)**: central finite differences on `option_theoretical_price` with adaptive step sizes $h_S = \max(10^{-4}, 10^{-3} S)$, $h_\sigma = \max(10^{-6}, \min(10^{-3}, 0.25\sigma))$, $h_r = 10^{-4}$, and $h_t = \max(10^{-7}, \min(10^{-4}, 10^{-3}\tau))$.

### 4.3 Multi-Expiration Front-Expiry Slice (`analyze_front_expiration`)

For Calendar, Diagonal, Double Diagonal, PMCC, and Jelly Roll positions (`distinct_expirations_count() > 1`), evaluation slices the portfolio at $t_{\text{elapsed}} = T_{\text{front}}$:

1. **Curve Sampling (`sample_theoretical_curve`)**: samples 96 uniform grid points across $[x_{\min}, x_{\max}]$ **plus** exact strike and spot injections (deduplicated within $10^{-7}$) so front-expiry expiring legs retain crisp kinks while back-month legs remain BSM/BS2002 valued.
2. **Brent Root Polishing (`brent_with_endpoints`)**: every sign change on the sampled front-expiry curve is bracket-refined via Brent's method (`tol = 1e-7`, `max_iter = 40`).
3. **Golden-Section Peak/Trough Search (`golden_extremum`)**: around sampled local maxima and minima, 24 iterations of golden-section search ($\varphi = 0.6180339887498949$) locate continuous peak/trough coordinates, alongside far-tail slope probing at $2.5 \cdot \max(x_{\max}, 2 S_0)$ to classify `Extremum::Unlimited` vs. `Bounded` (including $S=0$ boundary checks).

---

## 5. Analytical Probability, Tail Risk & Early Exercise Alerts (`analytics.rs`)

### 5.1 Closed-Form Lognormal Segment Integrals (`analytical_lognormal_metrics`)

When `NonNegativeSpot` holds with $S_0 > 10^{-6}$ and single expiration, terminal spot $S_T$ follows geometric Brownian motion under blended volatility $\sigma$ (multiplier/ratio-weighted average of leg IVs, fallback `historical_volatility.max(0.05)`, shifted and clamped to $[0.005, 5.0]$) over $T = \max(1/365, T_{\text{front}})$:
$$\text{sd} = \max(10^{-6}, \sigma\sqrt{T}), \qquad \mu = \ln S_0 + \left(r - q - \frac{1}{2}\sigma^2\right)T, \qquad F_0 = S_0 e^{(r-q)T}, \qquad z(x) = \frac{\ln x - \mu}{\text{sd}}$$

On each piecewise-linear payoff segment $[a, b]$ (including the open right tail $[v_{\text{last}}.\text{spot}, +\infty)$) where $P(S) = (y_a - m a) + m S$:

- **Segment Probability & Exact Expected Value**:
  $$\mathbb{P}(a \le S_T \le b) = \Phi(z(b)) - \Phi(z(a))$$
  $$\mathbb{E}\!\left[P(S_T)\mathbf{1}_{[a,b]}\right] = (y_a - m a)\big[\Phi(z(b)) - \Phi(z(a))\big] + m F_0 \big[\Phi(z(b) - \text{sd}) - \Phi(z(a) - \text{sd})\big]$$
- **Exact Probability of Profit (`POP`)**: `positive_subinterval(a, b, y_a, m)` solves the exact sub-interval $[p_{\text{lo}}, p_{\text{hi}}] \subseteq [a, b]$ where $P(S) > 0$, accumulating $\Phi(z(p_{\text{hi}})) - \Phi(z(p_{\text{lo}}))$.
- **Near-Max Profit / Loss Probabilities**: `threshold_subinterval` integrates probability mass within $\max(0.50, 0.01 \cdot |\text{Max}|)$ of bounded `max_profit` and `max_loss` (`0.0` if `Unlimited`).
- For `UnboundedSigned`, $S_0 \le 10^{-6}$, or multi-expiry positions, `numeric_distribution_metrics` evaluates $N = 256$ stratified quantiles across lognormal or normal $F_0 + (\sigma \max(|S_0|, 25.0)\sqrt{T}) z_i$ using `norm_inv_cdf` (Acklam rational approximation + 1 Halley step).

### 5.2 Tail Risk (`VaR95`, `VaR99`, `CVaR95`, `CVaR99`)

`compute_risk_analytics` performs stratified quantile inversion over $N = 512$ uniform probability midpoints $u_i = (i + 0.5)/512$ via $z_i = \Phi^{-1}(u_i)$, maps each $S_T(z_i)$ to P&L, sorts ascending, and computes at tail $\alpha \in \{0.05, 0.01\}$ with index $k = \lfloor N \alpha \rfloor$:
$$\text{VaR}_{1-\alpha} = \max\!\left(0,\; -\text{PnL}_{(k)}\right), \qquad \text{CVaR}_{1-\alpha} = \max\!\left(\text{VaR}_{1-\alpha},\; -\frac{1}{k+1}\sum_{j=0}^{k} \text{PnL}_{(j)}\right)$$

### 5.3 Structural, Pin & Early Exercise Risk Alerts (`detect_risk_alerts`)

| AlertKind | Trigger Condition | Severity |
| :--- | :--- | :--- |
| `UnboundedTailExposure` | `extrema.max_loss` is `Extremum::Unlimited` | `Warning` |
| `CorporateActionAdjusted` | $|c_i| > 10^{-6}$ or $M_i \notin \{10, 50, 100\}$ | `Info` |
| `StrikePinRisk` | Short leg with $\text{DTE} \le 14\text{d}$ and $|K_{\text{eff}} - S_0|/S_0 \le 1.5\%$ | `Critical` ($\le 3\text{d}$ & $\le 0.5\%$), else `Warning` |
| `ExDividendCallAssignment` | Short American Call, $S_0 > K_{\text{eff}}$, $D_j > P_{\text{Eur}}(S_0 - D_j, K_{\text{eff}}, \tau_{\text{rem}}) + K_{\text{eff}}(1 - e^{-r\tau_{\text{rem}}})$ | `Critical` |
| `DeepItmPutAssignment` | Short American Put, $S_0 < 0.90 K_{\text{eff}}$, $\text{DTE} > 5\text{d}$, $K_{\text{eff}} r T > 1.25 \cdot \max(0, P_{\text{Eur}} - (K_{\text{eff}} - S_0)^+)$ | `Warning` |

---

## 6. CBOE Rule 10.3 Reg-T, TIMS Portfolio Margin (`margin.rs`) & 2D Polygon Clipping (`geometry.rs`)

### 6.1 Strategy-Based Reg-T & CBOE Rule 10.3 Margin

- **Underlying legs**: Equities require $50\%$ of $\max(S_0, P_{\text{entry}}) \cdot \text{units} \cdot M$; Futures require $10\%$ notional.
- **Short Option Coverage**: Short calls pair first with net long equity shares (`avail_eq_cover_calls`), then with any long call of equal or greater expiry ($T_{\text{long}} + 10^{-6} \ge T_{\text{short}}$); short puts pair symmetrically with net short shares and same-or-later long puts.
- **Defined-Risk Positions** (no uncovered shorts): if pure options with bounded `max_loss`, margin is $\max(-\text{max\_loss}, \text{net\_debit})$; with underlyings, $\max(0, \text{eq\_margin} + \text{fut\_margin} + \text{net\_debit})$.
- **Uncovered Short Options (CBOE Rule 10.3)**: with broad-based parameter $p = 15\%$ (`BroadIndex`, `Futures`) or $p = 20\%$ (`EquityOrEtf`):
  $$\text{Req}_{\text{Call}} = \sum_{\text{uncov C}} \Big[\text{prem} + \max\big(p S_0 - (K_{\text{eff}} - S_0)^+,\; 0.10 S_0\big)\Big] \cdot \text{rem}$$
  $$\text{Req}_{\text{Put}} = \sum_{\text{uncov P}} \Big[\text{prem} + \max\big(p S_0 - (S_0 - K_{\text{eff}})^+,\; 0.10 K_{\text{eff}}\big)\Big] \cdot \text{rem}$$
  For two-sided uncovered structures (Straddle / Strangle), Rule 10.3 takes the **greater side requirement plus the premium of the opposite side**:
  $$\text{NakedTotal} = \max(\text{Req}_{\text{Call}}, \text{Req}_{\text{Put}}) + \text{Prem}_{\text{other}}$$
  adding equity margin, futures margin, and `net_debit` when paired long spreads exist.

### 6.2 TIMS Portfolio Margin Shock Grid

`compute_portfolio_margin` re-prices the entire portfolio via `evaluate_theoretical_pnl_at(position, S_shock, 0.0) - base_pnl` across asset-class shock grids:

- `EquityOrEtf`: $\{-15\%, -12\%, -9\%, -6\%, -3\%, 0\%, +3\%, +6\%, +9\%, +12\%, +15\%\}$ (11 points)
- `BroadIndex`: $\{-8\%, -6.4\%, -4.8\%, -3.2\%, -1.6\%, 0\%, +1.5\%, +3\%, +4.5\%, +6\%\}$ (10 points)
- `Futures`: $\{-10\%, -8\%, -6\%, -4\%, -2\%, 0\%, +2\%, +4\%, +6\%, +8\%, +10\%\}$ (11 points)

If `base_spot <= 1e-6`, additive shocks $S_0 + 50 \cdot \text{sh}$ are used. The TIMS requirement is floored by the house contract minimum and 85% debit floor:
$$\text{PM}_{\text{req}} = \max\!\left(\max_{\text{sh}}(-\Delta\text{PnL}_{\text{sh}}),\;\; \sum_{l \in \text{Short}} 0.375 \cdot M_l \cdot \text{ratio}_l \cdot Q,\;\; 0.85 \cdot \max(0, -\text{CF}_{\text{net}})\right)$$

### 6.3 2D Viewport Mapping & Exact Polygon Clipping Against $y = 0$ (`geometry.rs`)

`build_chart_geometry` resolves `[x_min, x_max]` (covering spot, effective strikes, underlying entries, and non-outlier breakevens $\pm 18\%$ span padding, clamped to $x \ge 0$ for `NonNegativeSpot` unless overridden), merges `vertices` with exact `BreakevenEvent::Point` roots, pads `[y_min, y_max]` by $12\%$ including $y = 0$, and generates `1-2-5` decade axis ticks (`nice_step`).

`tessellate_signed_polygons` walks consecutive domain pairs $(a, b)$ and splits strictly against $y = 0$:
- When $a_y$ and $b_y$ have opposite signs beyond $\pm 10^{-8}$, the exact zero crossing $x_z = a_x + \frac{a_y}{a_y - b_y}(b_x - a_x)$ closes the outgoing polygon at $(x_z, y_{\text{zero}})$ and opens the incoming polygon from $(x_z, y_{\text{zero}})$.
- On flush, each active polygon appends $(x_{\text{last}}, y_{\text{zero}})$ and $(x_{\text{first}}, y_{\text{zero}})$ to form closed screen-space `profit_polygons` and `loss_polygons` ready for direct fill calls.
