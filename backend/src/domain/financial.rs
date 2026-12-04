//! Base financial model of a location: the app's own estimate, with the sector assumptions
//! returned alongside the result.
//!
//! - Fixed cost = rent (Locatan rent, or 6.5% yield on the sale price per m²) + operating costs.
//! - Revenue = catchment population × income × sector spending share × capture share
//!   (competition, cannibalization, flooding) × footfall, capped by sales per m².
//! - Isolated places (difficult access, tiny municipality or footfall < 20) cannot cover their
//!   fixed costs, so their ROI is negative.

use serde::{Deserialize, Serialize};

use crate::{
    domain::footfall::{LocationMetrics, MIN_POPULATION},
    domain::scoring::FloodLevel,
};

/// Sector benchmarks for one average location in Spain.
#[derive(Serialize, Clone, Copy, Debug)]
pub struct Assumptions {
    pub premises_m2: f64,
    /// Staff, utilities, maintenance… (€/year), excluding rent.
    pub operating_costs_eur: f64,
    /// Initial investment (fit-out, equipment) in €.
    pub initial_investment_eur: f64,
    /// Share of household income spent in this sector.
    pub spending_share: f64,
    pub gross_margin: f64,
    /// Catchment radius (km).
    pub catchment_km: f64,
    /// Yearly sales a location cannot exceed, per m² (€).
    pub max_revenue_per_m2: f64,
}

pub fn assumptions(sector: &str) -> Assumptions {
    let a = |premises_m2,
             operating_costs_eur,
             initial_investment_eur,
             spending_share,
             gross_margin,
             catchment_km,
             max_revenue_per_m2| Assumptions {
        premises_m2,
        operating_costs_eur,
        initial_investment_eur,
        spending_share,
        gross_margin,
        catchment_km,
        max_revenue_per_m2,
    };
    match sector {
        "supermercados" => a(1000.0, 520_000.0, 1_200_000.0, 0.13, 0.24, 1.0, 4_000.0),
        "automocion" => a(400.0, 180_000.0, 220_000.0, 0.02, 0.45, 3.0, 1_500.0),
        "cafeterias" => a(100.0, 120_000.0, 110_000.0, 0.035, 0.68, 0.5, 2_600.0),
        "gimnasios" => a(700.0, 230_000.0, 550_000.0, 0.012, 0.85, 2.0, 900.0),
        "clinicas" => a(200.0, 260_000.0, 300_000.0, 0.025, 0.65, 2.0, 2_500.0),
        _ => a(2000.0, 450_000.0, 900_000.0, 0.006, 0.22, 15.0, 1_500.0), // logistics / agri
    }
}

/// Gross yield used to turn a sale price per m² into a yearly rent.
const RENT_YIELD: f64 = 0.065;
/// Commercial premises rent vs residential rent (Locatan's rent estimate is residential).
const COMMERCIAL_RENT_PREMIUM: f64 = 1.4;
/// Extra residents per km² attributed to footfall (centres are denser than the municipal mean).
const FOOTFALL_DENSITY_KM2: f64 = 9_000.0;
/// Isolated rule: gross profit is capped at this share of the fixed costs.
const ISOLATED_PROFIT_CAP: f64 = 0.7;

#[derive(Serialize, Clone, Debug)]
pub struct Financials {
    pub annual_fixed_cost_eur: f64,
    pub rent_eur: f64,
    pub estimated_revenue_eur: f64,
    pub gross_profit_eur: f64,
    pub annual_profit_eur: f64,
    pub initial_investment_eur: f64,
    pub roi_annual_pct: f64,
    /// None when the investment is never recovered (or takes over 20 years).
    pub payback_months: Option<f64>,
    pub catchment_population: f64,
    pub capture_share: f64,
    pub isolated_rule: bool,
    pub assumptions: Assumptions,
    pub rent_source: &'static str,
    pub note: &'static str,
}

pub struct FinancialInputs<'a> {
    pub sector: &'a str,
    pub income_per_capita: f64,
    pub municipal_density_km2: f64,
    pub municipality_population: Option<f64>,
    pub price_m2: Option<f64>,
    pub rent_m2_month: Option<f64>,
    pub competitors_1km: usize,
    pub flood: FloodLevel,
    pub location: &'a LocationMetrics,
}

pub fn estimate(i: &FinancialInputs) -> Financials {
    let a = assumptions(i.sector);
    let (rent, rent_source) = match (i.rent_m2_month, i.price_m2) {
        (Some(r), _) => (
            a.premises_m2 * r * 12.0 * COMMERCIAL_RENT_PREMIUM,
            "Locatan rent estimate × commercial premium",
        ),
        (None, Some(p)) => (
            a.premises_m2 * p * RENT_YIELD,
            "Locatan sale price per m² × 6.5% yield",
        ),
        (None, None) => (
            a.premises_m2 * 8.0 * 12.0,
            "Default rent (8 €/m²/month): no data",
        ),
    };
    let fixed = a.operating_costs_eur + rent;

    let footfall = i.location.footfall_index as f64 / 100.0;
    let density = i.municipal_density_km2 + footfall * FOOTFALL_DENSITY_KM2;
    let area = std::f64::consts::PI * a.catchment_km * a.catchment_km;
    let mut catchment = density * area;
    if let Some(p) = i.municipality_population {
        catchment = catchment.min(p * 1.2);
    }
    let competitors = i.competitors_1km as f64 * (a.catchment_km * a.catchment_km).max(0.25);
    let mut capture = 1.0 / (1.0 + 0.6 * competitors);
    if i.location.cannibalization {
        capture *= 0.5;
    }
    capture *= match i.flood {
        FloodLevel::T10 => 0.7,
        FloodLevel::T100 => 0.9,
        _ => 1.0,
    };
    let footfall_factor = 0.4 + 0.6 * footfall;
    let mut revenue =
        (catchment * i.income_per_capita * a.spending_share * capture * footfall_factor)
            .min(a.premises_m2 * a.max_revenue_per_m2);

    let isolated = i.location.difficult_access
        || i.location.footfall_index < 20
        || i.municipality_population
            .is_some_and(|p| p < MIN_POPULATION);
    if isolated {
        revenue = revenue.min(ISOLATED_PROFIT_CAP * fixed / a.gross_margin);
    }
    let gross = revenue * a.gross_margin;
    let profit = gross - fixed;
    let roi = 100.0 * profit / a.initial_investment_eur;
    let payback = (profit > 0.0)
        .then(|| 12.0 * a.initial_investment_eur / profit)
        .filter(|m| *m <= 240.0);

    Financials {
        annual_fixed_cost_eur: fixed.round(),
        rent_eur: rent.round(),
        estimated_revenue_eur: revenue.round(),
        gross_profit_eur: gross.round(),
        annual_profit_eur: profit.round(),
        initial_investment_eur: a.initial_investment_eur,
        roi_annual_pct: (roi * 10.0).round() / 10.0,
        payback_months: payback.map(|m| m.round()),
        catchment_population: catchment.round(),
        capture_share: capture,
        isolated_rule: isolated,
        assumptions: a,
        rent_source,
        note: "ExpandIA estimate with sector benchmarks (assumptions), not official data.",
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    NotRecommended,
    ViableWithCaution,
    HighProfitability,
}

impl Verdict {
    pub const ALL: [Verdict; 3] = [
        Verdict::NotRecommended,
        Verdict::ViableWithCaution,
        Verdict::HighProfitability,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::NotRecommended => "NOT_RECOMMENDED",
            Verdict::ViableWithCaution => "VIABLE_WITH_CAUTION",
            Verdict::HighProfitability => "HIGH_PROFITABILITY",
        }
    }

    pub fn parse(s: &str) -> Option<Verdict> {
        Verdict::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

/// Never recommended with a negative ROI, difficult access or a T10 flood zone.
pub fn verdict(roi_pct: f64, difficult_access: bool, flood: FloodLevel) -> Verdict {
    if roi_pct < 0.0 || difficult_access || flood == FloodLevel::T10 {
        Verdict::NotRecommended
    } else if roi_pct >= 20.0 && flood != FloodLevel::T100 {
        Verdict::HighProfitability
    } else {
        Verdict::ViableWithCaution
    }
}

/// Most an AI-adjusted ROI may differ from the base model, in percentage points.
pub const MAX_AI_ROI_ADJUSTMENT: f64 = 12.0;

/// Guardrail for an AI-proposed ROI and verdict: the ROI stays within ±12 points of the base
/// model (and negative when the base is) and the verdict is never better than the rules allow.
pub fn guard_ai(
    base_roi: f64,
    proposed_roi: f64,
    proposed: Option<Verdict>,
    difficult_access: bool,
    flood: FloodLevel,
) -> (f64, Verdict) {
    let mut roi = proposed_roi.clamp(
        base_roi - MAX_AI_ROI_ADJUSTMENT,
        base_roi + MAX_AI_ROI_ADJUSTMENT,
    );
    if base_roi < 0.0 {
        roi = roi.min(-1.0);
    }
    let roi = (roi * 10.0).round() / 10.0;
    let allowed = verdict(roi, difficult_access, flood);
    (roi, proposed.map_or(allowed, |v| v.min(allowed)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::footfall::{location_metrics, FootfallIndex};

    const SECTORS: [&str; 6] = [
        "supermercados",
        "automocion",
        "cafeterias",
        "gimnasios",
        "clinicas",
        "logistica_agro",
    ];

    fn loc(footfall: u8, difficult: bool) -> LocationMetrics {
        let mut m = location_metrics(41.6, 0.6, &FootfallIndex::default(), None, None, Some(&[]));
        m.footfall_index = footfall;
        m.difficult_access = difficult;
        m
    }

    fn inputs<'a>(
        sector: &'a str,
        l: &'a LocationMetrics,
        competitors: usize,
        pop: f64,
    ) -> FinancialInputs<'a> {
        FinancialInputs {
            sector,
            income_per_capita: 15_000.0,
            municipal_density_km2: 690.0,
            municipality_population: Some(pop),
            price_m2: Some(1564.0),
            rent_m2_month: Some(7.0),
            competitors_1km: competitors,
            flood: FloodLevel::None,
            location: l,
        }
    }

    #[test]
    fn busy_city_location_is_profitable() {
        let l = loc(85, false);
        let f = estimate(&inputs("supermercados", &l, 3, 146_000.0));
        assert!(f.roi_annual_pct > 0.0, "{}", f.roi_annual_pct);
        assert!(f.payback_months.is_some());
    }

    #[test]
    fn competition_lowers_roi() {
        let l = loc(60, false);
        let f = estimate(&inputs("supermercados", &l, 21, 146_000.0));
        assert!(
            f.roi_annual_pct < estimate(&inputs("supermercados", &l, 3, 146_000.0)).roi_annual_pct
        );
    }

    #[test]
    fn isolated_locations_lose_money() {
        for sector in SECTORS {
            let l = loc(8, true);
            let f = estimate(&inputs(sector, &l, 0, 600.0));
            assert!(f.isolated_rule);
            assert!(f.roi_annual_pct < 0.0, "{sector}: {}", f.roi_annual_pct);
            assert!(f.payback_months.is_none());
            assert_eq!(
                verdict(f.roi_annual_pct, true, FloodLevel::None),
                Verdict::NotRecommended
            );
        }
    }

    /// A perfect spot (busy, rich, no competitors) still has a realistic ROI.
    #[test]
    fn best_case_roi_is_realistic() {
        let l = loc(100, false);
        for sector in SECTORS {
            let mut i = inputs(sector, &l, 0, 1_600_000.0);
            i.income_per_capita = 30_000.0;
            i.municipal_density_km2 = 16_000.0;
            let f = estimate(&i);
            assert!(f.roi_annual_pct <= 60.0, "{sector}: {}", f.roi_annual_pct);
        }
    }

    #[test]
    fn verdict_rules() {
        use Verdict::*;
        assert_eq!(verdict(25.0, false, FloodLevel::None), HighProfitability);
        assert_eq!(verdict(25.0, false, FloodLevel::T100), ViableWithCaution);
        assert_eq!(verdict(25.0, false, FloodLevel::T10), NotRecommended);
        assert_eq!(verdict(5.0, false, FloodLevel::None), ViableWithCaution);
        assert_eq!(verdict(-3.0, false, FloodLevel::None), NotRecommended);
        assert!(HighProfitability > ViableWithCaution);
    }

    #[test]
    fn ai_roi_and_verdict_are_guarded() {
        use FloodLevel::{None as Dry, T10, T100};
        use Verdict::*;
        // ROI clamped to ±12 points of the base, rounded to one decimal.
        assert_eq!(
            guard_ai(15.0, 80.0, None, false, Dry),
            (27.0, HighProfitability)
        );
        assert_eq!(guard_ai(15.0, -40.0, None, false, Dry).0, 3.0);
        assert_eq!(guard_ai(15.0, 16.04, None, false, Dry).0, 16.0);
        // A negative base stays negative, however optimistic the AI is.
        assert_eq!(
            guard_ai(-5.0, 6.0, Some(HighProfitability), false, Dry),
            (-1.0, NotRecommended)
        );
        // The verdict is never better than the rules for the guarded ROI.
        assert_eq!(
            guard_ai(30.0, 30.0, Some(HighProfitability), false, T100).1,
            ViableWithCaution
        );
        assert_eq!(
            guard_ai(30.0, 30.0, Some(HighProfitability), false, T10).1,
            NotRecommended
        );
        assert_eq!(
            guard_ai(30.0, 30.0, Some(HighProfitability), true, Dry).1,
            NotRecommended
        );
        // A more cautious AI verdict is kept.
        assert_eq!(
            guard_ai(30.0, 30.0, Some(ViableWithCaution), false, Dry).1,
            ViableWithCaution
        );
    }
}
