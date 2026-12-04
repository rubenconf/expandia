//! Business sectors: the OpenStreetMap tags of their competitors, well-known brands for the
//! onboarding search box and the weights of the five viability factors.

use serde::Serialize;

/// Factor weights (sum 1). Flood risk also multiplies the final score.
#[derive(Serialize, Clone, Copy, Debug)]
pub struct Weights {
    pub income: f64,
    pub population: f64,
    pub price: f64,
    pub flood: f64,
    pub competition: f64,
}

#[derive(Serialize, Clone, Copy, Debug)]
pub struct Sector {
    pub id: &'static str,
    pub label: &'static str,
    /// `key=value` OSM tags of a competitor.
    #[serde(skip)]
    pub osm_tags: &'static [(&'static str, &'static str)],
    pub brands: &'static [&'static str],
    pub weights: Weights,
    /// Competitors within 1 km that halve the competition factor when activity is unknown.
    #[serde(skip)]
    pub saturation: f64,
    /// An own location closer than this (km) cannibalizes the area.
    pub cannibalization_km: f64,
    /// Usual competitors per POI within 1 km, calibrated on the Lleida area.
    #[serde(skip)]
    pub competitors_per_poi: f64,
    /// Dependence on passing trade, 0 (logistics) to 1 (supermarkets).
    #[serde(skip)]
    pub footfall: f64,
}

pub const SECTORS: &[Sector] = &[
    Sector {
        id: "supermercados",
        label: "Supermarkets",
        osm_tags: &[("shop", "supermarket"), ("shop", "convenience")],
        brands: &[
            "Mercadona",
            "Lidl",
            "Aldi",
            "Carrefour",
            "Dia",
            "Bonpreu",
            "Esclat",
            "Caprabo",
            "Consum",
            "Condis",
            "Spar",
            "Eroski",
            "Alcampo",
            "Plusfresc",
            "Ametller Origen",
        ],
        weights: Weights {
            income: 0.15,
            population: 0.25,
            price: 0.1,
            flood: 0.15,
            competition: 0.35,
        },
        saturation: 3.0,
        cannibalization_km: 1.5,
        competitors_per_poi: 0.145,
        footfall: 1.0,
    },
    Sector {
        id: "automocion",
        label: "Car repair / Automotive",
        osm_tags: &[
            ("shop", "car_repair"),
            ("shop", "tyres"),
            ("shop", "car_parts"),
        ],
        brands: &[
            "Norauto",
            "Midas",
            "Feu Vert",
            "Euromaster",
            "Speedy",
            "Confortauto",
            "Point S",
        ],
        weights: Weights {
            income: 0.1,
            population: 0.15,
            price: 0.2,
            flood: 0.2,
            competition: 0.35,
        },
        saturation: 4.0,
        cannibalization_km: 3.0,
        competitors_per_poi: 0.069,
        footfall: 0.5,
    },
    Sector {
        id: "cafeterias",
        label: "Cafés",
        osm_tags: &[("amenity", "cafe")],
        brands: &[
            "Starbucks",
            "Granier",
            "Viena",
            "Tim Hortons",
            "Costa Coffee",
            "365",
            "Santagloria",
            "Panaria",
            "Rodilla",
        ],
        weights: Weights {
            income: 0.2,
            population: 0.25,
            price: 0.05,
            flood: 0.1,
            competition: 0.4,
        },
        saturation: 8.0,
        cannibalization_km: 0.6,
        competitors_per_poi: 0.146,
        footfall: 1.0,
    },
    Sector {
        id: "gimnasios",
        label: "Gyms",
        osm_tags: &[("leisure", "fitness_centre"), ("leisure", "sports_centre")],
        brands: &[
            "Basic-Fit",
            "Anytime Fitness",
            "McFit",
            "Fitness Park",
            "DiR",
            "Synergym",
            "VivaGym",
            "Holmes Place",
            "Altafit",
        ],
        weights: Weights {
            income: 0.2,
            population: 0.25,
            price: 0.1,
            flood: 0.1,
            competition: 0.35,
        },
        saturation: 3.0,
        cannibalization_km: 2.0,
        competitors_per_poi: 0.076,
        footfall: 0.9,
    },
    Sector {
        id: "clinicas",
        label: "Clinics",
        osm_tags: &[
            ("amenity", "clinic"),
            ("amenity", "dentist"),
            ("healthcare", "clinic"),
        ],
        brands: &[
            "Vitaldent",
            "Sanitas",
            "Quirónsalud",
            "Adeslas",
            "Clínica Baviera",
            "Dentalcam",
        ],
        weights: Weights {
            income: 0.25,
            population: 0.2,
            price: 0.05,
            flood: 0.15,
            competition: 0.35,
        },
        saturation: 5.0,
        cannibalization_km: 2.0,
        competitors_per_poi: 0.096,
        footfall: 0.8,
    },
    Sector {
        id: "logistica_agro",
        label: "Logistics / Agri",
        osm_tags: &[
            ("shop", "agrarian"),
            ("shop", "farm"),
            ("office", "logistics"),
            ("office", "courier"),
            ("amenity", "post_depot"),
        ],
        brands: &[
            "SEUR",
            "MRW",
            "GLS",
            "DHL",
            "Correos Express",
            "Nacex",
            "Agroserveis",
        ],
        weights: Weights {
            income: 0.05,
            population: 0.05,
            price: 0.4,
            flood: 0.3,
            competition: 0.2,
        },
        saturation: 4.0,
        cannibalization_km: 8.0,
        competitors_per_poi: 0.004,
        footfall: 0.0,
    },
];

pub fn by_id(id: &str) -> Option<&'static Sector> {
    SECTORS.iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_sum_to_one() {
        for s in SECTORS {
            let w = s.weights;
            let sum = w.income + w.population + w.price + w.flood + w.competition;
            assert!((sum - 1.0).abs() < 1e-9, "{}: {sum}", s.id);
        }
    }

    #[test]
    fn ids_are_unique_and_found() {
        for s in SECTORS {
            assert_eq!(by_id(s.id).unwrap().label, s.label);
        }
        assert!(by_id("nope").is_none());
    }
}
