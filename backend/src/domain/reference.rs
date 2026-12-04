//! Approximate reference values for real municipalities (Catalonia, with detail around Lleida,
//! and the main Spanish cities), used when Locatan has no socioeconomic value for a point.
//! Rounded orders of magnitude from INE (Padrón, ADRH) and MITMA; always flagged `estimated`.

#[derive(Clone, Copy)]
pub struct Municipality {
    pub name: &'static str,
    pub lat: f64,
    pub lng: f64,
    pub population: u32,
    pub area_km2: f64,
    /// Net income per person (€/year).
    pub income_eur: u32,
    /// Average price per m² (€).
    pub price_m2_eur: u32,
}

pub const REFERENCE_SOURCE: &str =
    "Approximate municipal reference (INE Padrón and ADRH, MITMA) — estimated value";

macro_rules! m {
    ($name:expr, $lat:expr, $lng:expr, $population:expr, $area:expr, $income:expr, $price:expr) => {
        Municipality {
            name: $name,
            lat: $lat,
            lng: $lng,
            population: $population,
            area_km2: $area,
            income_eur: $income,
            price_m2_eur: $price,
        }
    };
}

#[rustfmt::skip]
pub const MUNICIPALITIES: &[Municipality] = &[
    // Lleida area
    m!("Lleida", 41.6176, 0.6200, 140_000, 212.0, 14_800, 1_550),
    m!("Alcarràs", 41.5640, 0.5250, 9_900, 105.0, 13_000, 1_000),
    m!("Alpicat", 41.6660, 0.5570, 6_700, 15.0, 16_500, 1_350),
    m!("Torrefarrera", 41.6730, 0.6060, 4_900, 23.0, 16_000, 1_300),
    m!("Rosselló", 41.6940, 0.5960, 3_200, 12.0, 15_500, 1_200),
    m!("Almacelles", 41.7320, 0.4400, 6_900, 42.0, 13_500, 950),
    m!("Alguaire", 41.7360, 0.5840, 3_000, 50.0, 13_800, 900),
    m!("Benavent de Segrià", 41.7020, 0.6440, 1_700, 17.0, 14_500, 1_000),
    m!("Vilanova de la Barca", 41.6890, 0.7280, 1_200, 13.0, 13_500, 900),
    m!("Corbins", 41.6880, 0.6950, 1_400, 30.0, 14_000, 900),
    m!("Alcoletge", 41.6440, 0.6970, 3_400, 21.0, 14_800, 1_100),
    m!("Albatàrrec", 41.5650, 0.6020, 2_200, 9.0, 15_000, 1_150),
    m!("Artesa de Lleida", 41.5480, 0.7020, 1_600, 11.0, 14_000, 950),
    m!("Puigverd de Lleida", 41.5440, 0.7300, 1_400, 16.0, 14_000, 950),
    m!("Torres de Segre", 41.5360, 0.5150, 2_200, 46.0, 13_000, 850),
    m!("Aitona", 41.4960, 0.4580, 2_500, 70.0, 12_500, 800),
    m!("Seròs", 41.4640, 0.4110, 1_800, 85.0, 12_500, 750),
    m!("Alfarràs", 41.8290, 0.5730, 2_900, 18.0, 13_500, 850),
    m!("Bell-lloc d'Urgell", 41.6270, 0.7860, 2_600, 35.0, 14_500, 1_000),
    m!("Mollerussa", 41.6310, 0.8950, 15_500, 7.0, 14_000, 1_200),
    m!("Juneda", 41.5480, 0.8260, 3_500, 29.0, 14_000, 900),
    m!("Les Borges Blanques", 41.5220, 0.8690, 6_100, 46.0, 14_000, 950),
    m!("Bellpuig", 41.6250, 1.0110, 5_000, 35.0, 14_000, 950),
    m!("Balaguer", 41.7900, 0.8100, 17_500, 58.0, 13_500, 1_100),
    m!("Tàrrega", 41.6470, 1.1400, 17_800, 48.0, 14_000, 1_050),
    m!("Agramunt", 41.7870, 1.0970, 5_600, 80.0, 14_000, 900),
    m!("Artesa de Segre", 41.8950, 1.0480, 3_500, 176.0, 13_500, 850),
    m!("Cervera", 41.6700, 1.2710, 9_500, 55.0, 14_500, 1_000),
    m!("Guissona", 41.7840, 1.2890, 7_600, 13.0, 13_000, 1_000),
    m!("La Seu d'Urgell", 42.3580, 1.4610, 12_500, 7.0, 14_500, 1_600),
    m!("Fraga", 41.5220, 0.3490, 15_000, 437.0, 13_500, 1_000),
    // Rest of Catalonia
    m!("Barcelona", 41.3874, 2.1686, 1_660_000, 101.0, 21_000, 4_900),
    m!("L'Hospitalet de Llobregat", 41.3597, 2.0997, 274_000, 12.4, 13_500, 2_700),
    m!("Badalona", 41.4500, 2.2470, 223_000, 21.0, 14_500, 2_900),
    m!("Terrassa", 41.5610, 2.0080, 225_000, 70.0, 14_500, 2_000),
    m!("Sabadell", 41.5486, 2.1074, 217_000, 37.8, 15_500, 2_300),
    m!("Mataró", 41.5381, 2.4445, 129_000, 22.5, 14_500, 2_500),
    m!("Santa Coloma de Gramenet", 41.4515, 2.2080, 120_000, 7.0, 12_000, 2_400),
    m!("Cornellà de Llobregat", 41.3550, 2.0700, 89_000, 7.0, 14_000, 2_700),
    m!("Sant Cugat del Vallès", 41.4720, 2.0860, 93_000, 48.0, 25_000, 4_500),
    m!("Granollers", 41.6080, 2.2870, 62_000, 14.9, 15_500, 2_400),
    m!("Manresa", 41.7280, 1.8240, 78_000, 41.7, 14_000, 1_300),
    m!("Vic", 41.9301, 2.2549, 47_000, 30.6, 15_000, 1_900),
    m!("Igualada", 41.5790, 1.6170, 40_000, 8.0, 14_500, 1_500),
    m!("Vilanova i la Geltrú", 41.2240, 1.7250, 68_000, 34.0, 15_500, 2_700),
    m!("Girona", 41.9794, 2.8214, 103_000, 39.0, 16_500, 2_500),
    m!("Figueres", 42.2670, 2.9610, 47_000, 19.0, 13_000, 1_600),
    m!("Blanes", 41.6740, 2.7900, 41_000, 18.0, 13_000, 2_300),
    m!("Tarragona", 41.1189, 1.2445, 136_000, 65.0, 16_000, 1_900),
    m!("Reus", 41.1560, 1.1060, 106_000, 53.0, 14_500, 1_450),
    m!("Valls", 41.2860, 1.2500, 25_000, 55.0, 14_000, 1_200),
    m!("Tortosa", 40.8125, 0.5216, 33_000, 218.0, 13_500, 1_000),
    m!("Amposta", 40.7130, 0.5810, 21_000, 138.0, 13_000, 1_000),
    // Main Spanish cities
    m!("Madrid", 40.4168, -3.7038, 3_330_000, 604.0, 19_500, 5_000),
    m!("Valencia", 39.4699, -0.3763, 800_000, 134.0, 15_000, 2_600),
    m!("Sevilla", 37.3891, -5.9845, 685_000, 141.0, 14_000, 2_300),
    m!("Zaragoza", 41.6488, -0.8891, 680_000, 973.0, 16_000, 2_000),
    m!("Málaga", 36.7213, -4.4214, 580_000, 395.0, 13_500, 3_400),
    m!("Bilbao", 43.2630, -2.9350, 345_000, 41.0, 19_000, 3_300),
    m!("Palma", 39.5696, 2.6502, 420_000, 208.0, 15_500, 4_000),
    m!("Huesca", 42.1401, -0.4089, 53_000, 161.0, 16_000, 1_600),
];

/// Great-circle distance in km.
pub fn distance_km(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    let r = 6371.0;
    let dlat = (lat2 - lat1).to_radians();
    let dlng = (lng2 - lng1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlng / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().asin()
}

/// Nearest reference municipality and its distance (km).
pub fn nearest(lat: f64, lng: f64) -> (&'static Municipality, f64) {
    MUNICIPALITIES
        .iter()
        .map(|m| (m, distance_km(lat, lng, m.lat, m.lng)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("empty municipality table")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_to_lleida_center_is_lleida() {
        let (m, d) = nearest(41.614, 0.6247);
        assert_eq!(m.name, "Lleida");
        assert!(d < 2.0);
    }

    #[test]
    fn table_values_are_sane() {
        for m in MUNICIPALITIES {
            assert!(m.population > 0 && m.area_km2 > 0.0, "{}", m.name);
            assert!((8_000..40_000).contains(&m.income_eur), "{}", m.name);
            assert!((500..8_000).contains(&m.price_m2_eur), "{}", m.name);
        }
    }
}
