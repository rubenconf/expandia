//! Recognizes "where should I open…?" requests locally (Spanish, Catalan or English), with an
//! optional town and sector, and the area to search.

use super::{
    reference,
    sectors::{self, Sector},
};

/// Search radius around a town centre (km): its urban core, within these bounds.
const MIN_SEARCH_KM: f64 = 1.5;
const MAX_SEARCH_KM: f64 = 4.0;
/// Search radius around the selected point when no municipality is named.
const AROUND_POINT_KM: f64 = 2.0;

pub struct SearchIntent {
    /// Named town; None searches around the selected point.
    pub town: Option<&'static Town>,
    pub sector: &'static Sector,
    pub here: Option<(f64, f64)>,
}

/// Lowercase, accents removed, everything that is not a letter or digit becomes a space.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push(' ');
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

/// Word prefixes that always mean "recommend me a place".
const STRONG: &[&str] = &[
    "recomien",
    "recomend",
    "recoman",
    "recommend",
    "suggest",
    "sugier",
    "suger",
    "aconsej",
    "busca",
    "buscar",
    "buscame",
    "encuentr",
    "troba",
    "find",
    "localiz",
];
/// Phrases that mean it too.
const PHRASES: &[&str] = &[
    " mejor sitio",
    " mejor zona",
    " mejor lugar",
    " mejores zonas",
    " mejores sitios",
    " millor lloc",
    " millor zona",
    " best place",
    " best spot",
    " best area",
    " best location",
    " algun sitio",
    " algun lugar",
    " alguna zona",
    " sitio para",
    " lugar para",
    " zona para",
    " lloc per",
    " place to",
    " spot for",
    " spot to",
    " where to ",
];
/// "Where…" only counts together with an opening verb (so "where is the nearest competitor?"
/// stays a question about the point).
const WHERE: &[&str] = &[" donde ", " on ", " where "];
/// "Here / this place": the question is about the selected point ("should I open a café
/// here?"), unless it says "around here" (then it is a search around the point).
const DEICTIC: &[&str] = &[
    " aqui ",
    " here ",
    " aca ",
    " este sitio ",
    " este lugar ",
    " este punto ",
    " esta ubicacion ",
    " this place ",
    " this spot ",
    " this location ",
    " this site ",
    " aquest lloc ",
    " aquest punt ",
    " is this ",
    " es este ",
    " es esta ",
    " es aquest ",
    " es aquesta ",
];
const AROUND: &[&str] = &[
    " por aqui ",
    " por aca ",
    " cerca ",
    " around here ",
    " near here ",
    " nearby ",
    " per aqui ",
    " a prop ",
    " around ",
    " alrededor ",
    " voltant ",
];
const OPEN_VERBS: &[&str] = &[
    "abrir", "montar", "poner", "ubicar", "instalar", "open", "start", "obrir", "muntar", "posar",
];

/// Sector keywords (word prefixes, normalized).
const SECTOR_WORDS: &[(&str, &[&str])] = &[
    ("gimnasios", &["gimnas", "gym", "fitness", "crossfit"]),
    ("cafeterias", &["cafe", "coffee", "cafeter"]),
    (
        "supermercados",
        &[
            "supermerc",
            "supermarket",
            "grocery",
            "alimentaci",
            "colmado",
        ],
    ),
    (
        "automocion",
        &["taller", "mecanic", "automoc", "garage", "garaje", "repair"],
    ),
    (
        "clinicas",
        &["clinic", "dental", "dentist", "medic", "fisio", "consulta"],
    ),
    (
        "logistica_agro",
        &["logisti", "almacen", "warehouse", "magatzem", "agro"],
    ),
];

fn has_word_prefix(text: &str, prefixes: &[&str]) -> bool {
    text.split(' ')
        .any(|w| prefixes.iter().any(|p| w.starts_with(p)))
}

/// A town the search can target.
pub struct Town {
    pub name: String,
    pub lat: f64,
    pub lng: f64,
    pub population: Option<u32>,
    /// Normalized names that refer to it (full name, and a short alias such as "sant cugat"
    /// for "Sant Cugat del Vallès" or "hospitalet" for "l'Hospitalet de Llobregat").
    keys: Vec<String>,
    /// Only matched when written capitalized mid-sentence or after a location preposition
    /// (OSM towns), so "a bar" or "what sort of" never pick the villages Bar or Sort.
    strict: bool,
}

/// Town names that are also common words: matched only when capitalized.
const COMMON_WORDS: &[&str] = &[
    "carme", "quart", "prats", "roses", "malla", "banat", "valls", "salou", "ponts", "flix",
];
/// Words before a place name: "en Girona", "in Reus", "near Vic", "cerca de Salt"…
const PREPOSITIONS: &[&str] = &[" en ", " in ", " at ", " near ", " cerca de ", " prop de "];
const ARTICLES: &[&str] = &["l ", "la ", "el ", "les ", "els ", "lo "];

impl Town {
    /// `strict`: only matched when capitalized or after a location preposition (OSM towns).
    pub fn new(name: &str, lat: f64, lng: f64, population: Option<u32>, strict: bool) -> Self {
        Self {
            name: name.to_string(),
            lat,
            lng,
            population,
            keys: keys_for(name),
            strict,
        }
    }

    /// Whether `name` (e.g. a Locatan municipality name) refers to this town.
    pub fn is_named(&self, name: &str) -> bool {
        let theirs = keys_for(name);
        self.keys.iter().any(|k| theirs.contains(k))
    }
}

fn keys_for(name: &str) -> Vec<String> {
    let full = normalize(name);
    let mut keys = vec![full.clone()];
    // Short alias: without the leading article and the " de / del / d' / i " qualifier.
    let mut short = full.trim().to_string();
    for a in ARTICLES {
        if let Some(rest) = short.strip_prefix(a) {
            short = rest.to_string();
            break;
        }
    }
    for sep in [" del ", " de ", " d ", " i ", " sa "] {
        if let Some(i) = short.find(sep) {
            short.truncate(i);
        }
    }
    let short = format!(" {} ", short.trim());
    // Long enough to be unambiguous ("sant cugat", "hospitalet"), never a lone short word.
    if short != full && short.trim().len() >= 6 {
        keys.push(short);
    }
    keys
}

/// Is `key` (normalized, padded) written capitalized mid-sentence in the original message?
fn capitalized_in(message: &str, key: &str) -> bool {
    let first = key.split_whitespace().next().unwrap_or("");
    message
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .skip(1)
        .any(|w| {
            w.chars().next().is_some_and(char::is_uppercase)
                && normalize(w.rsplit('\'').next().unwrap_or(w)).trim() == first
        })
}

/// The town named in the message (longest match first, then the most populated), if any.
fn named_town<'a>(towns: &'a [Town], message: &str, text: &str) -> Option<&'a Town> {
    towns
        .iter()
        .filter_map(|town| {
            town.keys
                .iter()
                .filter(|k| text.contains(k.as_str()))
                .filter(|k| {
                    if !town.strict {
                        return true;
                    }
                    let word = k.trim();
                    let capital = capitalized_in(message, k);
                    if word.len() <= 4 || COMMON_WORDS.contains(&word) {
                        return capital;
                    }
                    capital
                        || PREPOSITIONS
                            .iter()
                            .any(|p| text.contains(&format!("{}{}", p.trim_end(), k)))
                })
                .map(|k| k.len())
                .max()
                .map(|len| (town, len))
        })
        .max_by_key(|(t, len)| (*len, t.population.unwrap_or(0)))
        .map(|(t, _)| t)
}

/// Approximate urban core radius (km) from the population.
fn core_radius_km(population: Option<u32>) -> f64 {
    population.map_or(0.0, |p| (0.35 + (p as f64).sqrt() / 300.0).min(9.0))
}

/// Whether the message asks to search for a place. With a selected point (`here`): when it asks
/// for a recommendation or names another town. Without one: when it names a known town.
pub fn detect(
    message: &str,
    default_sector: &'static Sector,
    here: Option<(f64, f64)>,
    towns: &'static [Town],
) -> Option<SearchIntent> {
    let t = normalize(message);
    if t.trim().is_empty() {
        return None;
    }
    let town = named_town(towns, message, &t);
    let asks = has_word_prefix(&t, STRONG)
        || PHRASES.iter().any(|p| t.contains(p))
        || (WHERE.iter().any(|w| t.contains(w)) && has_word_prefix(&t, OPEN_VERBS));
    // "Should I open a café here?" asks about the selected point, not for a search.
    let about_point = here.is_some()
        && town.is_none()
        && DEICTIC.iter().any(|d| t.contains(d))
        && !AROUND.iter().any(|a| t.contains(a));
    let search = match here {
        _ if about_point => false,
        // A town named that is not where the selected point is also means "search there".
        Some((lat, lng)) => {
            asks || town.is_some_and(|m| {
                reference::distance_km(lat, lng, m.lat, m.lng)
                    > core_radius_km(m.population).max(MIN_SEARCH_KM) + 1.0
            })
        }
        None => town.is_some(),
    };
    search.then(|| SearchIntent {
        town,
        sector: sector_in(message).unwrap_or(default_sector),
        here,
    })
}

/// A sector named in the message (None = not mentioned).
pub fn sector_in(message: &str) -> Option<&'static Sector> {
    let t = normalize(message);
    SECTOR_WORDS
        .iter()
        .find(|(_, words)| has_word_prefix(&t, words))
        .and_then(|(id, _)| sectors::by_id(id))
}

/// Search area (lat, lng, radius km).
pub fn area_of(intent: &SearchIntent) -> (f64, f64, f64) {
    match (intent.town, intent.here) {
        (Some(m), _) => (
            m.lat,
            m.lng,
            core_radius_km(m.population).clamp(MIN_SEARCH_KM, MAX_SEARCH_KM),
        ),
        (None, Some((lat, lng))) => (lat, lng, AROUND_POINT_KM),
        (None, None) => unreachable!("detect requires a town or a selected point"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::towns;

    fn cafes() -> &'static Sector {
        sectors::by_id("cafeterias").unwrap()
    }

    const LLEIDA: Option<(f64, f64)> = Some((41.614, 0.6247));

    /// Detection against the real gazetteer.
    fn detect(
        message: &str,
        sector: &'static Sector,
        here: Option<(f64, f64)>,
    ) -> Option<SearchIntent> {
        super::detect(message, sector, here, towns::all())
    }

    fn town(message: &str) -> Option<String> {
        detect(message, cafes(), None).and_then(|i| i.town.map(|t| t.name.clone()))
    }

    #[test]
    fn detects_recommendation_requests() {
        let i = detect(
            "me puedes recomendar algún sitio para montar un gimnasio en barcelona",
            cafes(),
            LLEIDA,
        )
        .unwrap();
        assert_eq!(i.town.map(|t| t.name.as_str()), Some("Barcelona"));
        assert_eq!(i.sector.id, "gimnasios");

        let i = detect(
            "Where should I open a coffee shop in Girona?",
            cafes(),
            LLEIDA,
        )
        .unwrap();
        assert_eq!(i.town.map(|t| t.name.as_str()), Some("Girona"));

        let i = detect(
            "Recommend me a spot for a café around here",
            cafes(),
            LLEIDA,
        )
        .unwrap();
        assert!(i.town.is_none());
        assert!(detect("On puc obrir una botiga per aquí?", cafes(), LLEIDA).is_some());
        assert!(detect("Is a gym in Barcelona a good idea?", cafes(), LLEIDA).is_some());
    }

    #[test]
    fn point_questions_are_not_searches() {
        for q in [
            "Where is the nearest competitor?",
            "¿Dónde está el competidor más cercano?",
            "What is the flood risk here?",
            "¿Me recomiendas abrir una cafetería aquí?",
            "Would you recommend opening a gym here?",
            "Is this a good place for a café in Lleida?",
            "Is this a good spot for a cafe?",
            "¿Es este un buen sitio para una cafetería?",
            "",
        ] {
            assert!(detect(q, cafes(), LLEIDA).is_none(), "{q}");
        }
    }

    #[test]
    fn without_a_point_only_a_town_is_searchable() {
        assert_eq!(town("¿Qué tal Girona?").as_deref(), Some("Girona"));
        let i = detect("best place for a gym in barcelona", cafes(), None).unwrap();
        assert_eq!(i.sector.id, "gimnasios");
        assert_eq!(area_of(&i).2, MAX_SEARCH_KM);
        for q in [
            "recommend me a spot for a gym",
            "What is the capital of France?",
            "hola",
        ] {
            assert!(detect(q, cafes(), None).is_none(), "{q}");
        }
    }

    #[test]
    fn catalan_towns_but_not_common_words() {
        assert_eq!(
            town("best spot for a café in Sant Cugat").as_deref(),
            Some("Sant Cugat del Vallès")
        );
        assert_eq!(
            town("un supermercado en l'Hospitalet").as_deref(),
            Some("L'Hospitalet de Llobregat")
        );
        assert_eq!(town("a gym in Salt").as_deref(), Some("Salt"));
        assert_eq!(town("una clinica a olot"), None);
        assert_eq!(town("una clinica a Olot").as_deref(), Some("Olot"));
        for q in [
            "recommend a bar spot for all of us",
            "what sort of business fits?",
            "add some salt",
        ] {
            assert!(town(q).is_none(), "{q}");
        }
    }

    #[test]
    fn locatan_municipality_names_match_the_town() {
        let t = towns::all()
            .iter()
            .find(|t| t.name.contains("Hospitalet"))
            .unwrap();
        assert!(t.is_named("L'Hospitalet de Llobregat"));
        assert!(!t.is_named("Cornellà de Llobregat"));
    }
}
