use std::collections::VecDeque;

/// Sample layout a WASAPI stream moves. Shared mode is always `Float32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleFormat {
    Float32,
    Int32,
    Int24In32,
    Int24,
    Int16,
}

impl SampleFormat {
    /// Exclusive-mode search order.
    pub const EXCLUSIVE_ORDER: [SampleFormat; 5] = [
        Self::Float32,
        Self::Int32,
        Self::Int24In32,
        Self::Int24,
        Self::Int16,
    ];

    pub fn container_bits(self) -> u16 {
        match self {
            Self::Float32 | Self::Int32 | Self::Int24In32 => 32,
            Self::Int24 => 24,
            Self::Int16 => 16,
        }
    }

    pub fn valid_bits(self) -> u16 {
        match self {
            Self::Float32 | Self::Int32 => 32,
            Self::Int24In32 | Self::Int24 => 24,
            Self::Int16 => 16,
        }
    }

    pub fn bytes(self) -> usize {
        usize::from(self.container_bits() / 8)
    }

    pub fn is_float(self) -> bool {
        self == Self::Float32
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Float32 => "float32",
            Self::Int32 => "int32",
            Self::Int24In32 => "int24 in 32-bit container",
            Self::Int24 => "packed int24",
            Self::Int16 => "int16",
        }
    }

    /// Appends `samples` as little-endian transport bytes.
    pub fn encode_into(self, samples: &[f32], out: &mut Vec<u8>) {
        if self == Self::Float32 {
            out.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
            return;
        }

        // Test sweeps use deterministic quantisation without dither so recordings reproduce.
        let valid_bits = self.valid_bits();
        let scale = (1_u64 << (valid_bits - 1)) as f64;
        let minimum = -(1_i64 << (valid_bits - 1));
        let maximum = (1_i64 << (valid_bits - 1)) - 1;
        for &sample in samples {
            let quantized = (f64::from(sample) * scale)
                .round()
                .clamp(minimum as f64, maximum as f64) as i64;
            match self {
                Self::Float32 => unreachable!(),
                Self::Int32 => out.extend_from_slice(&(quantized as i32).to_le_bytes()),
                Self::Int24In32 => {
                    out.extend_from_slice(&((quantized << 8) as i32).to_le_bytes());
                }
                Self::Int24 => {
                    out.extend_from_slice(&(quantized as i32).to_le_bytes()[..3]);
                }
                Self::Int16 => out.extend_from_slice(&(quantized as i16).to_le_bytes()),
            }
        }
    }

    /// Appends one f32 per sample of `bytes` (whose length must be a multiple of `bytes()`).
    pub fn decode_into(self, bytes: &[u8], out: &mut VecDeque<f32>) {
        assert!(
            bytes.len().is_multiple_of(self.bytes()),
            "sample bytes must contain whole samples"
        );
        match self {
            Self::Float32 => out.extend(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&chunk| f32::from_le_bytes(chunk)),
            ),
            Self::Int32 | Self::Int24In32 => {
                out.extend(
                    bytes.as_chunks::<4>().0.iter().map(|&chunk| {
                        (f64::from(i32::from_le_bytes(chunk)) / 2_f64.powi(31)) as f32
                    }),
                )
            }
            Self::Int24 => out.extend(bytes.as_chunks::<3>().0.iter().map(|&[b0, b1, b2]| {
                let value = i32::from_le_bytes([0, b0, b1, b2]) >> 8;
                (f64::from(value) / 2_f64.powi(23)) as f32
            })),
            Self::Int16 => {
                out.extend(
                    bytes.as_chunks::<2>().0.iter().map(|&chunk| {
                        (f64::from(i16::from_le_bytes(chunk)) / 2_f64.powi(15)) as f32
                    }),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(format: SampleFormat, samples: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::new();
        format.encode_into(samples, &mut bytes);
        bytes
    }

    #[test]
    fn sample_format_properties_and_exclusive_order() {
        assert_eq!(
            SampleFormat::EXCLUSIVE_ORDER,
            [
                SampleFormat::Float32,
                SampleFormat::Int32,
                SampleFormat::Int24In32,
                SampleFormat::Int24,
                SampleFormat::Int16,
            ]
        );
        let expected = [
            (SampleFormat::Float32, 32, 32, 4, true, "float32"),
            (SampleFormat::Int32, 32, 32, 4, false, "int32"),
            (
                SampleFormat::Int24In32,
                32,
                24,
                4,
                false,
                "int24 in 32-bit container",
            ),
            (SampleFormat::Int24, 24, 24, 3, false, "packed int24"),
            (SampleFormat::Int16, 16, 16, 2, false, "int16"),
        ];
        for (format, container, valid, bytes, is_float, name) in expected {
            assert_eq!(format.container_bits(), container);
            assert_eq!(format.valid_bits(), valid);
            assert_eq!(format.bytes(), bytes);
            assert_eq!(format.is_float(), is_float);
            assert_eq!(format.name(), name);
        }
    }

    #[test]
    fn sample_format_float32_is_a_bit_copy() {
        let samples = [0.0, -0.0, 1.5, f32::from_bits(0x7fc0_1234), f32::INFINITY];
        let expected = samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect::<Vec<_>>();
        let bytes = encoded(SampleFormat::Float32, &samples);
        assert_eq!(bytes, expected);
        let mut decoded = VecDeque::new();
        SampleFormat::Float32.decode_into(&bytes, &mut decoded);
        assert_eq!(
            decoded
                .iter()
                .map(|sample| sample.to_bits())
                .collect::<Vec<_>>(),
            samples
                .iter()
                .map(|sample| sample.to_bits())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn sample_format_integer_encoding_clamps_rounds_and_places_bits() {
        let samples = [1.0, -1.0, 0.5, -0.5, f32::NAN, 2.0, -2.0];
        let int32 = encoded(SampleFormat::Int32, &samples);
        assert_eq!(
            int32
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&bytes| i32::from_le_bytes(bytes))
                .collect::<Vec<_>>(),
            [
                i32::MAX,
                i32::MIN,
                1 << 30,
                -(1 << 30),
                0,
                i32::MAX,
                i32::MIN
            ]
        );
        let padded = encoded(SampleFormat::Int24In32, &samples);
        assert_eq!(
            padded
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&bytes| i32::from_le_bytes(bytes))
                .collect::<Vec<_>>(),
            [
                0x7fff_ff00,
                i32::MIN,
                0x4000_0000,
                -0x4000_0000,
                0,
                0x7fff_ff00,
                i32::MIN,
            ]
        );
        assert!(
            padded
                .as_chunks::<4>()
                .0
                .iter()
                .all(|sample| sample[0] == 0)
        );
        assert_eq!(
            encoded(SampleFormat::Int24, &[1.0, -1.0, 0.5]),
            [0xff, 0xff, 0x7f, 0x00, 0x00, 0x80, 0x00, 0x00, 0x40]
        );
        let int16 = encoded(SampleFormat::Int16, &samples);
        assert_eq!(
            int16
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&bytes| i16::from_le_bytes(bytes))
                .collect::<Vec<_>>(),
            [
                i16::MAX,
                i16::MIN,
                1 << 14,
                -(1 << 14),
                0,
                i16::MAX,
                i16::MIN
            ]
        );
        assert_eq!(
            i32::from_le_bytes(
                encoded(SampleFormat::Int32, &[2_f32.powi(-32)])
                    .try_into()
                    .unwrap()
            ),
            1
        );
        assert_eq!(
            &encoded(SampleFormat::Int24, &[2_f32.powi(-24), -2_f32.powi(-24)]),
            &[1, 0, 0, 0xff, 0xff, 0xff]
        );
        assert_eq!(
            i16::from_le_bytes(
                encoded(SampleFormat::Int16, &[2_f32.powi(-16)])
                    .try_into()
                    .unwrap()
            ),
            1
        );
    }

    #[test]
    fn sample_format_integer_decoding_uses_container_scale() {
        let mut decoded = VecDeque::new();
        SampleFormat::Int32.decode_into(&i32::MIN.to_le_bytes(), &mut decoded);
        SampleFormat::Int24In32.decode_into(&0x4000_0080_i32.to_le_bytes(), &mut decoded);
        SampleFormat::Int24.decode_into(&[0x00, 0x00, 0x80], &mut decoded);
        SampleFormat::Int16.decode_into(&i16::MAX.to_le_bytes(), &mut decoded);
        assert_eq!(decoded[0], -1.0);
        assert_eq!(
            decoded[1],
            (f64::from(0x4000_0080_i32) / 2_f64.powi(31)) as f32
        );
        assert_eq!(decoded[2], -1.0);
        assert_eq!(decoded[3], f32::from(i16::MAX) / 32768.0);
    }

    #[test]
    fn sample_format_integer_codes_round_trip_exactly() {
        let padded_codes = [
            i32::MIN,
            -0x4000_0100,
            -256,
            0,
            256,
            0x1234_5600,
            0x7fff_ff00,
        ];
        let padded_bytes = padded_codes
            .iter()
            .flat_map(|code| code.to_le_bytes())
            .collect::<Vec<_>>();
        let packed_codes = [-8_388_608_i32, -4_194_305, -1, 0, 1, 1_193_046, 8_388_607];
        let packed_bytes = packed_codes
            .iter()
            .flat_map(|code| code.to_le_bytes()[..3].to_vec())
            .collect::<Vec<_>>();
        let int16_codes = [i16::MIN, -16_385, -1, 0, 1, 12_345, i16::MAX];
        let int16_bytes = int16_codes
            .iter()
            .flat_map(|code| code.to_le_bytes())
            .collect::<Vec<_>>();
        for (format, bytes) in [
            (SampleFormat::Int24In32, padded_bytes),
            (SampleFormat::Int24, packed_bytes),
            (SampleFormat::Int16, int16_bytes),
        ] {
            let mut decoded = VecDeque::new();
            format.decode_into(&bytes, &mut decoded);
            assert_eq!(
                encoded(format, decoded.make_contiguous()),
                bytes,
                "{format:?}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "whole samples")]
    fn sample_format_decode_rejects_partial_samples() {
        SampleFormat::Int24.decode_into(&[0, 1], &mut VecDeque::new());
    }
}
