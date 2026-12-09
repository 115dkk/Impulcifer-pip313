//! Harman in-room loudspeaker bass shelf (ADR 0021).
/// Upper end of the Harman bass shelf; above it the shelf is 0 dB.
pub const HARMAN_BASS_TOP: f64 = 300.0;
/// `data/harman-in-room-loudspeaker-target.csv` minus
/// `data/harman-in-room-loudspeaker-target-wo-bass.csv`, every CSV frequency
/// up to and including 300 Hz, (Hz, dB).
pub const HARMAN_BASS_SHELF: [(f64, f64); 201] = [
    (10.0, 6.63),
    (11.0, 6.65),
    (12.0, 6.66),
    (13.0, 6.68),
    (14.0, 6.70),
    (15.0, 6.71),
    (16.0, 6.72),
    (17.0, 6.74),
    (18.0, 6.75),
    (19.0, 6.76),
    (20.0, 6.77),
    (21.0, 6.78),
    (22.0, 6.79),
    (23.0, 6.79),
    (24.0, 6.80),
    (25.0, 6.80),
    (26.0, 6.81),
    (27.0, 6.81),
    (28.0, 6.81),
    (29.0, 6.81),
    (30.0, 6.81),
    (31.0, 6.81),
    (32.0, 6.81),
    (33.0, 6.81),
    (34.0, 6.80),
    (35.0, 6.80),
    (36.0, 6.79),
    (37.0, 6.79),
    (38.0, 6.78),
    (39.0, 6.77),
    (40.0, 6.77),
    (41.0, 6.76),
    (42.0, 6.76),
    (43.0, 6.75),
    (44.0, 6.74),
    (45.0, 6.73),
    (46.0, 6.71),
    (47.0, 6.70),
    (48.0, 6.68),
    (49.0, 6.66),
    (50.0, 6.64),
    (51.0, 6.62),
    (52.0, 6.60),
    (53.0, 6.57),
    (54.0, 6.54),
    (55.0, 6.51),
    (56.0, 6.48),
    (57.0, 6.45),
    (58.0, 6.42),
    (59.0, 6.38),
    (60.0, 6.35),
    (61.0, 6.31),
    (62.0, 6.27),
    (63.0, 6.22),
    (64.0, 6.18),
    (65.0, 6.14),
    (66.0, 6.09),
    (67.0, 6.04),
    (68.0, 5.99),
    (69.0, 5.94),
    (70.0, 5.88),
    (71.0, 5.83),
    (72.0, 5.77),
    (73.0, 5.71),
    (74.0, 5.65),
    (75.0, 5.59),
    (76.0, 5.53),
    (77.0, 5.47),
    (78.0, 5.40),
    (79.0, 5.34),
    (80.0, 5.27),
    (81.0, 5.20),
    (82.0, 5.13),
    (83.0, 5.05),
    (84.0, 4.98),
    (85.0, 4.90),
    (86.0, 4.83),
    (87.0, 4.76),
    (88.0, 4.68),
    (89.0, 4.61),
    (90.0, 4.53),
    (91.0, 4.45),
    (92.0, 4.38),
    (93.0, 4.30),
    (94.0, 4.22),
    (95.0, 4.15),
    (96.0, 4.07),
    (97.0, 3.99),
    (98.0, 3.91),
    (99.0, 3.83),
    (100.0, 3.75),
    (101.0, 3.68),
    (102.0, 3.60),
    (104.0, 3.52),
    (105.0, 3.44),
    (106.0, 3.36),
    (107.0, 3.29),
    (108.0, 3.21),
    (109.0, 3.13),
    (110.0, 3.06),
    (111.0, 2.98),
    (112.0, 2.90),
    (113.0, 2.83),
    (114.0, 2.75),
    (115.0, 2.68),
    (117.0, 2.61),
    (118.0, 2.54),
    (119.0, 2.47),
    (120.0, 2.40),
    (121.0, 2.32),
    (123.0, 2.25),
    (124.0, 2.19),
    (125.0, 2.12),
    (126.0, 2.05),
    (128.0, 1.99),
    (129.0, 1.93),
    (130.0, 1.86),
    (131.0, 1.80),
    (133.0, 1.75),
    (134.0, 1.69),
    (135.0, 1.63),
    (137.0, 1.58),
    (138.0, 1.52),
    (140.0, 1.47),
    (141.0, 1.41),
    (142.0, 1.36),
    (144.0, 1.31),
    (145.0, 1.26),
    (147.0, 1.21),
    (148.0, 1.17),
    (150.0, 1.12),
    (151.0, 1.08),
    (153.0, 1.04),
    (154.0, 1.00),
    (156.0, 0.96),
    (157.0, 0.92),
    (159.0, 0.88),
    (160.0, 0.85),
    (162.0, 0.81),
    (164.0, 0.78),
    (165.0, 0.75),
    (167.0, 0.71),
    (169.0, 0.68),
    (170.0, 0.66),
    (172.0, 0.63),
    (174.0, 0.60),
    (175.0, 0.58),
    (177.0, 0.55),
    (179.0, 0.53),
    (181.0, 0.51),
    (183.0, 0.48),
    (184.0, 0.46),
    (186.0, 0.44),
    (188.0, 0.42),
    (190.0, 0.40),
    (192.0, 0.38),
    (194.0, 0.36),
    (196.0, 0.34),
    (198.0, 0.33),
    (200.0, 0.31),
    (202.0, 0.30),
    (204.0, 0.28),
    (206.0, 0.27),
    (208.0, 0.25),
    (210.0, 0.24),
    (212.0, 0.22),
    (214.0, 0.21),
    (216.0, 0.20),
    (218.0, 0.19),
    (221.0, 0.18),
    (223.0, 0.17),
    (225.0, 0.16),
    (227.0, 0.15),
    (229.0, 0.13),
    (232.0, 0.12),
    (234.0, 0.12),
    (236.0, 0.11),
    (239.0, 0.10),
    (241.0, 0.09),
    (244.0, 0.08),
    (246.0, 0.08),
    (248.0, 0.07),
    (251.0, 0.06),
    (253.0, 0.06),
    (256.0, 0.05),
    (259.0, 0.05),
    (261.0, 0.04),
    (264.0, 0.03),
    (266.0, 0.03),
    (269.0, 0.02),
    (272.0, 0.02),
    (274.0, 0.02),
    (277.0, 0.01),
    (280.0, 0.01),
    (283.0, 0.01),
    (286.0, 0.01),
    (288.0, 0.01),
    (291.0, 0.00),
    (294.0, 0.00),
    (297.0, 0.00),
    (300.0, 0.00),
];

/// Shelf at `frequency`: log-frequency linear interpolation of the table,
/// clamped to the first value below 10 Hz and to the 300 Hz value above 300 Hz.
pub fn harman_bass_shelf_db(frequency: f64) -> f64 {
    if frequency <= HARMAN_BASS_SHELF[0].0 {
        return HARMAN_BASS_SHELF[0].1;
    }
    if frequency >= HARMAN_BASS_TOP {
        return HARMAN_BASS_SHELF[HARMAN_BASS_SHELF.len() - 1].1;
    }
    let upper = HARMAN_BASS_SHELF.partition_point(|(f, _)| *f < frequency);
    let (lower_f, lower_db) = HARMAN_BASS_SHELF[upper - 1];
    let (upper_f, upper_db) = HARMAN_BASS_SHELF[upper];
    let t = (frequency / lower_f).log2() / (upper_f / lower_f).log2();
    lower_db + t * (upper_db - lower_db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(name: &str) -> Vec<(f64, f64)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data")
            .join(name);
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .skip(1)
            .map(|line| {
                let (frequency, raw) = line.split_once(',').unwrap();
                (frequency.parse().unwrap(), raw.parse().unwrap())
            })
            .collect()
    }

    #[test]
    fn harman_bass_shelf_matches_the_bundled_targets() {
        let full = csv("harman-in-room-loudspeaker-target.csv");
        let without_bass = csv("harman-in-room-loudspeaker-target-wo-bass.csv");
        assert_eq!(full.len(), without_bass.len());
        let mut table = HARMAN_BASS_SHELF.iter();
        for ((full_frequency, full_db), (plain_frequency, plain_db)) in
            full.iter().zip(&without_bass)
        {
            assert_eq!(full_frequency, plain_frequency);
            let difference = full_db - plain_db;
            if *full_frequency <= HARMAN_BASS_TOP {
                let (table_frequency, table_db) = table.next().unwrap();
                assert_eq!(table_frequency, full_frequency);
                assert!((table_db - difference).abs() <= 1e-9);
            } else {
                assert!(difference.abs() <= 0.01 + 1e-9);
            }
        }
        assert!(table.next().is_none());
        assert!(harman_bass_shelf_db(HARMAN_BASS_TOP).abs() <= 1e-9);
    }
}
