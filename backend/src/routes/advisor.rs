//! The Gemini advisor: answers a question about the selected point (or searches for the best
//! spots in a town) from the app's own analysis, and saves each answer to the user's history.
//!
//! Gemini only explains. The context it receives is ground truth, its ROI may differ from the
//! base model by at most ±12 points and its verdict is never better than the base rules allow.
//! When Gemini is unavailable the base model answers on its own.

use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    expansion::{analyze_point, clean_brand, sector_by_id, PointAnalysis},
    prompts::{
        base_explanation, competition_vs_usual, flood_text, point_context, point_prompt,
        question_prompt, response_schema, round, search_prompt, verdict_label,
    },
    search,
};
use crate::{
    auth::AuthUser,
    domain::financial::{guard_ai, Verdict},
    domain::intent::{self, SearchIntent},
    domain::sectors::Sector,
    error::AppError,
    sources::history::{now_ms, Turn},
    sources::towns,
    AppState,
};

const MAX_MESSAGE_CHARS: usize = 1_000;

#[derive(Deserialize)]
pub struct AskRequest {
    /// The selected point, if any.
    lat: Option<f64>,
    lng: Option<f64>,
    sector: String,
    brand: Option<String>,
    /// Empty asks for the full report of the point.
    #[serde(default)]
    message: String,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    question: Option<String>,
    answer: String,
    /// false for questions unrelated to the location or business expansion.
    in_scope: bool,
    /// No point selected and no town named: the answer asks for one.
    needs_location: bool,
    verdict: Option<Verdict>,
    roi: Option<f64>,
    payback_months: Option<f64>,
    footfall: Option<u8>,
    nearest_competitor: Option<String>,
    explanation: String,
    /// Whether Gemini wrote the answer (false = base model only).
    ai: bool,
    ai_error: Option<String>,
    analysis: Option<PointAnalysis>,
    search: Option<SearchSummary>,
    candidates: Vec<Candidate>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchSummary {
    town: Option<String>,
    sector: &'static str,
    sector_id: &'static str,
    lat: f64,
    lng: f64,
    radius_km: f64,
    cells_scored: usize,
    cells_pending: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    lat: f64,
    lng: f64,
    score: u8,
    verdict: Verdict,
    roi: f64,
    payback_months: Option<f64>,
    footfall: u8,
    competitors_1km: usize,
    nearest_competitor: String,
}

/// POST /api/advisor
pub async fn ask(
    AuthUser(claims): AuthUser,
    State(state): State<AppState>,
    Json(req): Json<AskRequest>,
) -> Result<Json<Answer>, AppError> {
    state.paid_calls.check(&claims.sub)?;
    let sector = sector_by_id(&req.sector)?;
    let brand = clean_brand(req.brand.as_deref());
    let message: String = req.message.trim().chars().take(MAX_MESSAGE_CHARS).collect();
    let here = req.lat.zip(req.lng);

    let (answer, at) = if let Some(intent) = intent::detect(&message, sector, here, towns::all()) {
        // The profile brand only applies to its own sector.
        let brand = brand.filter(|_| intent.sector.id == sector.id);
        search_answer(&state, intent, &message, brand.as_deref()).await?
    } else if let Some((lat, lng)) = here {
        let p = analyze_point(&state, lat, lng, sector, brand.as_deref()).await?;
        (point_answer(&state, p, &message).await, (lat, lng))
    } else {
        return Ok(Json(needs_location(&message, sector)));
    };

    let turn = Turn {
        at: now_ms(),
        question: if message.is_empty() {
            "Full report".into()
        } else {
            message
        },
        answer: [answer.answer.as_str(), answer.explanation.as_str()]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        sector: answer
            .search
            .as_ref()
            .map_or(sector.label, |s| s.sector)
            .to_string(),
        verdict: answer.verdict.map(|v| v.as_str().to_string()),
        roi: answer.roi,
        footfall: answer.footfall.map(i32::from),
        lat: Some(at.0),
        lng: Some(at.1),
    };
    if let Err(e) = state.history.add(&claims.sub, &turn).await {
        tracing::warn!("Could not save the chat history: {e}");
    }
    Ok(Json(answer))
}

/// Months to recover the investment from the annual ROI (None = not within 20 years).
fn payback_months(roi: f64) -> Option<f64> {
    (roi > 0.0)
        .then(|| (1200.0 / roi).round())
        .filter(|m| *m <= 240.0)
}

fn guard(p: &PointAnalysis, roi: f64, verdict: Option<Verdict>) -> (f64, Verdict) {
    guard_ai(
        p.financial.roi_annual_pct,
        roi,
        verdict,
        p.location.difficult_access,
        p.score.flood,
    )
}

struct Reply {
    answer: String,
    in_scope: bool,
    verdict: Option<Verdict>,
    roi: Option<f64>,
    explanation: String,
}

async fn ask_gemini(state: &AppState, system: &str, message: &str) -> Result<Reply, AppError> {
    let v = state
        .gemini
        .json(system, &question_prompt(message), response_schema())
        .await?;
    let text = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
    Ok(Reply {
        answer: text("answer"),
        in_scope: v["inScope"].as_bool().unwrap_or(true),
        verdict: v["verdict"].as_str().and_then(Verdict::parse),
        roi: v["roi"].as_f64(),
        explanation: text("explanation"),
    })
}

fn summary(p: &PointAnalysis, answer: Answer) -> Answer {
    Answer {
        footfall: Some(p.location.footfall_index),
        nearest_competitor: Some(p.location.nearest_competitor_text.clone()),
        analysis: Some(p.clone()),
        ..answer
    }
}

async fn point_answer(state: &AppState, p: PointAnalysis, message: &str) -> Answer {
    let reply = ask_gemini(state, &point_prompt(&point_context(&p)), message).await;
    let base_roi = p.financial.roi_annual_pct;
    let (answer, in_scope, roi, verdict, explanation, ai_error) = match reply {
        Ok(r) if r.in_scope => {
            let (roi, verdict) = guard(&p, r.roi.unwrap_or(base_roi), r.verdict);
            (r.answer, true, roi, verdict, r.explanation, None)
        }
        // Off-topic questions never change the location's figures.
        Ok(r) => (
            r.answer,
            false,
            base_roi,
            p.financial_verdict,
            String::new(),
            None,
        ),
        Err(e) => {
            let answer = if message.is_empty() {
                String::new()
            } else {
                format!(
                    "Gemini is not available right now. Base model for this point: {}, annual \
                     ROI {base_roi:+.1}%, footfall {}/100, nearest competitor {}, {}.",
                    verdict_label(p.financial_verdict),
                    p.location.footfall_index,
                    p.location.nearest_competitor_text,
                    flood_text(p.score.flood)
                )
            };
            (
                answer,
                true,
                base_roi,
                p.financial_verdict,
                String::new(),
                Some(e.to_string()),
            )
        }
    };
    let explanation = if explanation.is_empty() && in_scope {
        base_explanation(&p)
    } else {
        explanation
    };
    summary(
        &p,
        Answer {
            question: (!message.is_empty()).then(|| message.to_string()),
            answer,
            in_scope,
            verdict: Some(verdict),
            roi: Some(roi),
            payback_months: payback_months(roi),
            explanation,
            ai: ai_error.is_none(),
            ai_error,
            ..Answer::default()
        },
    )
}

async fn search_answer(
    state: &AppState,
    intent: SearchIntent,
    message: &str,
    brand: Option<&str>,
) -> Result<(Answer, (f64, f64)), AppError> {
    let sector = intent.sector;
    let area = intent::area_of(&intent);
    let place = intent
        .town
        .map_or("the area around the selected point".into(), |t| {
            t.name.clone()
        });
    let found = search::find_candidates(state, area, sector, brand, intent.town).await?;
    let summary_of_search = SearchSummary {
        town: intent.town.map(|t| t.name.clone()),
        sector: sector.label,
        sector_id: sector.id,
        lat: area.0,
        lng: area.1,
        radius_km: area.2,
        cells_scored: found.cells_scored,
        cells_pending: found.cells_pending,
    };
    let question = Some(message.to_string());

    let Some(best) = found.candidates.first() else {
        let answer = if found.cells_pending > 0 {
            format!(
                "I could not evaluate {place} yet: {} of its cells are still loading. Ask again \
                 in a minute.",
                found.cells_pending
            )
        } else {
            format!(
                "I found no spot in {place} for {} with enough commercial activity, good access \
                 and outside the high-probability flood zone.",
                sector.label
            )
        };
        let answer = Answer {
            question,
            answer,
            in_scope: true,
            search: Some(summary_of_search),
            ..Answer::default()
        };
        return Ok((answer, (area.0, area.1)));
    };

    let context = json!({
        "request": { "place": place, "sector": sector.label, "brand": brand },
        "candidates": found.candidates.iter().enumerate().map(|(i, c)| {
            let mut facts = point_context(c);
            facts["option"] = json!(i + 1);
            facts
        }).collect::<Vec<_>>(),
    });
    // Every option is compared on the same base model, so option 1 keeps its base ROI.
    let base_roi = best.financial.roi_annual_pct;
    let (answer, verdict, explanation, ai_error) =
        match ask_gemini(state, &search_prompt(&context), message).await {
            Ok(r) => (
                r.answer,
                guard(best, base_roi, r.verdict).1,
                r.explanation,
                None,
            ),
            Err(e) => (
                String::new(),
                best.financial_verdict,
                String::new(),
                Some(e.to_string()),
            ),
        };
    let answer = if answer.is_empty() {
        format!(
            "Best spot for {} in {place}: option 1 ({:.5}, {:.5}), score {}/100, footfall {}/100, \
             {}, base ROI {base_roi:+.1}%.",
            sector.label,
            best.lat,
            best.lng,
            best.score.score,
            best.location.footfall_index,
            competition_vs_usual(best),
        )
    } else {
        answer
    };
    let candidates = found
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let roi = c.financial.roi_annual_pct;
            Candidate {
                lat: round(c.lat, 5),
                lng: round(c.lng, 5),
                score: c.score.score,
                verdict: if i == 0 { verdict } else { c.financial_verdict },
                roi,
                payback_months: payback_months(roi),
                footfall: c.location.footfall_index,
                competitors_1km: c.score.competition.competitors_1km,
                nearest_competitor: c.location.nearest_competitor_text.clone(),
            }
        })
        .collect();

    let answer = summary(
        best,
        Answer {
            question,
            answer,
            in_scope: true,
            verdict: Some(verdict),
            roi: Some(base_roi),
            payback_months: payback_months(base_roi),
            explanation: if explanation.is_empty() {
                base_explanation(best)
            } else {
                explanation
            },
            ai: ai_error.is_none(),
            ai_error,
            search: Some(summary_of_search),
            candidates,
            ..Answer::default()
        },
    );
    Ok((answer, (best.lat, best.lng)))
}

/// No point selected and no known town in the message: there is no location to answer about.
fn needs_location(message: &str, profile_sector: &'static Sector) -> Answer {
    let sector = intent::sector_in(message).unwrap_or(profile_sector);
    let noun = match sector.id {
        "gimnasios" => "gym",
        "cafeterias" => "café",
        "supermercados" => "supermarket",
        "automocion" => "car repair shop",
        "clinicas" => "clinic",
        _ => "warehouse",
    };
    let example = format!("\"Where should I open a {noun} in Girona?\"");
    let answer = if message.is_empty() {
        format!("Select a point on the map to get its report, or ask about a town, e.g. {example}.")
    } else {
        format!(
            "I answer with real data about a location, and this question has none. Select a \
             point on the map or name a town, e.g. {example}. I can help with where to open a \
             business and how viable, competitive, busy or flood-prone a location is."
        )
    };
    Answer {
        question: (!message.is_empty()).then(|| message.to_string()),
        answer,
        in_scope: true,
        needs_location: true,
        ..Answer::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::sectors::by_id;

    #[test]
    fn without_a_location_it_asks_for_one() {
        let cafes = by_id("cafeterias").unwrap();
        let a = needs_location("recommend me a spot for a gym", cafes);
        assert!(a.needs_location && a.verdict.is_none());
        assert!(a.answer.contains("Select a point") && a.answer.contains("gym in Girona"));
        assert!(needs_location("", cafes).answer.contains("café in Girona"));
    }

    #[test]
    fn payback_from_roi() {
        assert_eq!(payback_months(20.0), Some(60.0));
        assert_eq!(payback_months(-5.0), None);
        assert_eq!(payback_months(0.1), None);
    }
}
