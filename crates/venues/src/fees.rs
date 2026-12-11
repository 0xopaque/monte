//! Each instrument's default fees: what a simulation charges unless its spec
//! overrides them, and what a live venue whose fills do not report their fee
//! (HelloTrade) charges unless its config does.
//!
//! A default is the venue's lowest-volume tier, with no token, referral,
//! staking, or market-maker program discount: what a new account pays. Venues
//! revise their schedules, so each entry says where it came from and when it
//! was read. Where a venue sets fees per market and this cannot tell which
//! market pays what, the default is the common case and the entry says so.
//! A venue with no fee confirmed has no default, so a simulation must give one.

use crate::{
    binance, bitget, bybit, cdc, coinbase, crystal, gate, hellotrade, hyperliquid, kraken, kucoin,
    kuru, kuru2, lighter, okx, perpl, univ3, univ4,
};
use monte_execution::FeeBps;

/// Lighter's default fees by account tier
/// (`docs.lighter.xyz/developers/reference/account-types`, 2026-12):
/// - Premium (no LIT staked): 0.4 bps maker / 2.8 bps taker.
/// - Standard: 0 / 0 bps.
/// - Plus: 1.5 / 1.5 bps (0.015%).
pub const LIGHTER_PREMIUM_FEE_BPS: FeeBps = FeeBps::from_const_bps(0.4, 2.8);
pub const LIGHTER_STANDARD_FEE_BPS: FeeBps = FeeBps::from_const_bps(0.0, 0.0);
pub const LIGHTER_PLUS_FEE_BPS: FeeBps = FeeBps::from_const_bps(1.5, 1.5);

/// Binance's regular-user USDⓈ-M TradFi perpetual rates, 0 bps maker / 4 bps
/// taker (binance.com/en/support/announcement, "Binance Futures Updates
/// Trading Fee Discount for TradFi Perps", 2026-11-04): a promotion "until
/// further notice", so give fees in the simulation spec to model another.
pub const BINANCE_TRADFI_FEE_BPS: FeeBps = FeeBps::from_const_bps(0.0, 4.0);

const fn bps(maker: f64, taker: f64) -> Option<FeeBps> {
    Some(FeeBps::from_const_bps(maker, taker))
}

/// `instrument`'s default fees, or `None` where there is no fee to default
/// to: a venue that is not a trading venue (Databento), or one this does not
/// know.
pub fn default_fee_bps(instrument: &str) -> Option<FeeBps> {
    let instrument = monte_core::canonical_id(instrument);
    let (venue, symbol) = instrument.split_once('.')?;
    let perp = monte_core::is_perp_symbol(symbol);
    match venue {
        // binance.com/en/fee/schedule (VIP 0) and the USDⓈ-M FAQ, 2026-11.
        binance::VENUE if perp => bps(2.0, 5.0),
        binance::VENUE => bps(10.0, 10.0),
        // Bitget VIP 0 spot and USDT-M perpetual rates (bitget.com/fee), 2026-12.
        bitget::VENUE if perp => bps(2.0, 6.0),
        bitget::VENUE => bps(10.0, 10.0),
        // Bybit's non-VIP spot and USDT perpetual rates, 2026-11.
        bybit::VENUE if perp => bps(2.0, 5.5),
        bybit::VENUE => bps(10.0, 10.0),
        // Crypto.com Exchange Level 1 (no CRO balance) spot (crypto.com/exchange/document/fees-limits)
        // and derivatives rates, 2026-12.
        cdc::VENUE if perp => bps(2.0, 4.0),
        cdc::VENUE => bps(25.0, 50.0),
        // Gate's VIP 0 spot and USDT perpetual rates (gate.com/fee), 2026-12.
        gate::VENUE if perp => bps(2.0, 5.0),
        gate::VENUE => bps(10.0, 10.0),
        // KuCoin's VIP 0 Class A spot and futures rates (kucoin.com/vip/privilege), 2026-12.
        kucoin::VENUE if perp => bps(2.0, 6.0),
        kucoin::VENUE => bps(10.0, 10.0),
        // OKX's regular-user Lv1 rates, 2026-11.
        okx::VENUE if perp => bps(2.0, 5.0),
        okx::VENUE => bps(8.0, 10.0),
        // Coinbase Advanced's US entry tier from 2026-09-16, as reported;
        // Coinbase's own page could not be read.
        coinbase::VENUE => bps(50.0, 90.0),
        // Kraken Pro tier 1, from 2026-07-09
        // (blog.kraken.com/product/pro/new-kraken-pro-fee-tiers).
        kraken::VENUE => bps(40.0, 80.0),
        hyperliquid::VENUE => hyperliquid_fees(symbol, perp),
        // Default to Premium (no LIT staked); Standard and Plus are selected
        // via simulator `account_type` (see LIGHTER_*_FEE_BPS above).
        lighter::VENUE => Some(LIGHTER_PREMIUM_FEE_BPS),
        // Tier 0 (docs.kuru.io/matching-engine/fees), 2026-11. A market may
        // cap fees lower; the account's tier sets them under the cap.
        kuru::definition::CURRENT_VENUE | kuru2::definition::VENUE => bps(1.0, 2.0),
        // Standard pairs, with a 0.5 bps maker rebate
        // (docs.crystal.exchange/spot-trading/fees.md), 2026-11. Stable
        // pairs pay 0 / 1: give those in the simulation spec.
        crystal::definition::VENUE => bps(-0.5, 3.5),
        // Tier 1, under $5M over 14 days (docs.perpl.xyz/exchange/fees),
        // 2026-11.
        perpl::definition::VENUE => bps(0.45, 3.45),
        // Tier 0, charged on every fill at execution; higher tiers are
        // rebated the next day.
        hellotrade::market::VENUE => bps(0.0, 2.0),
        // Uniswap v3 and v4 pools encode their LP fee in pips as the symbol
        // suffix (`<chain>.<BASE><QUOTE>_<pips>`). Swappers pay the fee; LPs
        // earn it as a negative maker fee (rebate), before any protocol cut.
        univ3::definition::VENUE | univ4::definition::VENUE => clmm_pool_fees(symbol),
        _ => None,
    }
}

/// A Binance market's default fees, from its definition: a TradFi perpetual
/// pays [`BINANCE_TRADFI_FEE_BPS`], which its symbol alone cannot tell.
pub fn binance_fee_bps(definition: &binance::MarketDefinition) -> Option<FeeBps> {
    if definition.tradfi {
        Some(BINANCE_TRADFI_FEE_BPS)
    } else {
        default_fee_bps(&definition.instrument)
    }
}

/// `instrument`'s default fees, given the market definition its recording
/// carries, if any, as raw JSON: [`default_fee_bps`], unless the definition
/// says the market pays a schedule its symbol cannot tell (a Binance TradFi
/// perpetual).
pub fn recorded_fee_bps(
    instrument: &str,
    definition: Option<&serde_json::Value>,
) -> Option<FeeBps> {
    let canonical = monte_core::canonical_id(instrument);
    let binance_tradfi = canonical
        .split_once('.')
        .is_some_and(|(venue, _)| venue == binance::VENUE)
        && definition.is_some_and(|definition| definition["tradfi"] == true);
    if binance_tradfi {
        Some(BINANCE_TRADFI_FEE_BPS)
    } else {
        default_fee_bps(instrument)
    }
}

/// Parse the `_<pips>` suffix from a UNIV3/UNIV4 symbol (`143.MONUSDC_500`).
fn clmm_pool_fees(symbol: &str) -> Option<FeeBps> {
    let (_, pips_str) = symbol.rsplit_once('_')?;
    let pips: u32 = pips_str.parse().ok()?;
    if pips >= univ4::PIPS_DENOMINATOR {
        return None;
    }
    let fee_bps = f64::from(pips) / 100.0;
    FeeBps::new(-fee_bps, fee_bps).ok()
}

/// Tier 0 (hyperliquid.gitbook.io/hyperliquid-docs/trading/fees), 2026-11.
/// A builder dex's perps (`XYZ.TSLAUSDCP`) pay twice the main dex's at the
/// standard fee scale; one in growth mode pays a tenth of that, which this
/// cannot tell, so give its fees in the simulation spec.
fn hyperliquid_fees(symbol: &str, perp: bool) -> Option<FeeBps> {
    let builder_dex = symbol.contains('.');
    match (perp, builder_dex) {
        (true, true) => bps(3.0, 9.0),
        (true, false) => bps(1.5, 4.5),
        (false, _) => bps(4.0, 7.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fees(instrument: &str) -> Option<(f64, f64)> {
        default_fee_bps(instrument).map(|fees| (fees.maker_bps(), fees.taker_bps()))
    }

    /// Spot and perps on one venue pay different fees, told apart by
    /// `is_perp_symbol`, GBP-quoted spot included.
    #[test]
    fn spot_and_perps_pay_their_own_venue_s_fees() {
        for (instrument, expected) in [
            ("BINANCE.BTCUSDT", (10.0, 10.0)),
            ("BINANCE.BTCUSDTP", (2.0, 5.0)),
            ("BINANCE.BTCGBP", (10.0, 10.0)),
            ("BITGET.BTCUSDT", (10.0, 10.0)),
            ("BITGET.BTCUSDTP", (2.0, 6.0)),
            ("BYBIT.BTCUSDT", (10.0, 10.0)),
            ("CDC.BTCUSD", (25.0, 50.0)),
            ("CDC.BTCUSDP", (2.0, 4.0)),
            ("BYBIT.BTCUSDTP", (2.0, 5.5)),
            ("BYBIT.ETHGBP", (10.0, 10.0)),
            ("GATE.BTCUSDT", (10.0, 10.0)),
            ("GATE.BTCUSDTP", (2.0, 5.0)),
            ("KUCOIN.BTCUSDT", (10.0, 10.0)),
            ("KUCOIN.BTCUSDTP", (2.0, 6.0)),
            ("OKX.BTCUSDT", (8.0, 10.0)),
            ("OKX.BTCUSDTP", (2.0, 5.0)),
            ("COINBASE.BTCUSD", (50.0, 90.0)),
            ("KRAKEN.BTCUSD", (40.0, 80.0)),
            ("HYPERLIQUID.BTCUSDCP", (1.5, 4.5)),
            ("HYPERLIQUID.HYPEUSDC", (4.0, 7.0)),
            ("HYPERLIQUID.XYZ.TSLAUSDCP", (3.0, 9.0)),
            ("LIGHTER.BTCUSDCP", (0.4, 2.8)),
            ("KURU2.MONUSDC", (1.0, 2.0)),
            ("CRYSTAL.MONUSDC", (-0.5, 3.5)),
            ("PERPL.MONAUSDP", (0.45, 3.45)),
            ("HELLOTRADE.BTCUSDCP", (0.0, 2.0)),
            ("UNIV3.143.MONUSDC_3000", (-30.0, 30.0)),
            ("UNIV4.143.MONUSDC_500", (-5.0, 5.0)),
        ] {
            assert_eq!(fees(instrument), Some(expected), "{instrument}");
        }
    }

    /// A Binance TradFi perpetual pays its own schedule, 0 / 4 bps, which its
    /// definition tells and its symbol does not; a crypto perpetual still
    /// pays 2 / 5 bps.
    #[test]
    fn a_binance_tradfi_perpetual_pays_its_own_fees() {
        let definition = |symbol: &str, tradfi: bool| binance::MarketDefinition {
            schema_version: binance::DEFINITION_SCHEMA_VERSION,
            instrument: format!("BINANCE.{symbol}P"),
            category: binance::Category::Perp,
            symbol: symbol.to_owned(),
            base: symbol.trim_end_matches("USDT").to_owned(),
            quote: "USDT".to_owned(),
            tick_size: "0.01".to_owned(),
            step_size: "0.001".to_owned(),
            min_qty: None,
            min_notional: None,
            tradfi,
        };
        let pair = |fees: Option<FeeBps>| fees.map(|fees| (fees.maker_bps(), fees.taker_bps()));
        let nvda = definition("NVDAUSDT", true);
        let btc = definition("BTCUSDT", false);
        assert_eq!(pair(binance_fee_bps(&nvda)), Some((0.0, 4.0)));
        assert_eq!(pair(binance_fee_bps(&btc)), Some((2.0, 5.0)));

        // The same, read from each market's recorded header.
        let header =
            |definition: &binance::MarketDefinition| serde_json::to_value(definition).unwrap();
        assert_eq!(
            pair(recorded_fee_bps("BINANCE.NVDAUSDTP", Some(&header(&nvda)))),
            Some((0.0, 4.0))
        );
        assert_eq!(
            pair(recorded_fee_bps("BINANCE.BTCUSDTP", Some(&header(&btc)))),
            Some((2.0, 5.0))
        );
        // Without a recording, the symbol is all there is.
        assert_eq!(pair(recorded_fee_bps("BINANCE.NVDAUSDTP", None)), Some((2.0, 5.0)));
        // The flag means nothing on another venue.
        assert_eq!(
            pair(recorded_fee_bps("OKX.BTCUSDTP", Some(&serde_json::json!({"tradfi": true})))),
            Some((2.0, 5.0))
        );
    }

    /// KURU1 recordings, archived under `KURU`, still simulate.
    #[test]
    fn a_retired_venue_name_reads_as_its_current_one() {
        assert_eq!(fees("KURU.MONUSDC"), Some((1.0, 2.0)));
        assert_eq!(fees("KURU1.MONUSDC"), Some((1.0, 2.0)));
    }

    #[test]
    fn non_trading_and_unknown_venues_have_no_default() {
        for instrument in [
            "DB.EQUSM.AAPL",
            "NOWHERE.BTCUSD",
            "BTCUSD",
            "UNIV3.143.MONUSDC_10000",
        ] {
            assert_eq!(fees(instrument), None, "{instrument}");
        }
    }
}
