#![forbid(unsafe_code)]

use impulcifer_types::config::{ConfigError, EXTENSION_FIELD_NAMES, FIELD_NAMES, ProcessingConfig};
use serde_json::json;

fn invalid_field(config: &ProcessingConfig) -> String {
    match config.validate_room_options().unwrap_err() {
        ConfigError::Invalid { field, .. } => field,
    }
}

#[test]
fn vbass_target_defaults_and_validation() {
    let defaults = ProcessingConfig::default();
    assert_eq!(defaults.vbass_target, "standard");
    assert!(EXTENSION_FIELD_NAMES.contains(&"vbass_target"));
    assert!(!FIELD_NAMES.contains(&"vbass_target"));

    for mode in ["auto", "manual"] {
        ProcessingConfig {
            vbass_mode: mode.into(),
            vbass_target: "harman".into(),
            ..defaults.clone()
        }
        .validate_room_options()
        .unwrap();
    }

    assert_eq!(
        invalid_field(&ProcessingConfig {
            vbass_mode: "legacy".into(),
            vbass_target: "harman".into(),
            ..defaults.clone()
        }),
        "vbass_target"
    );
    assert_eq!(
        invalid_field(&ProcessingConfig {
            vbass_target: "flat".into(),
            ..defaults
        }),
        "vbass_target"
    );

    let configured =
        ProcessingConfig::from_kwargs(json!({"vbass_target":"harman"}).as_object().unwrap())
            .unwrap();
    assert_eq!(configured.vbass_target, "harman");
}
