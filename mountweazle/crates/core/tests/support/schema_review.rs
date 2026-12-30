// SPDX-License-Identifier: MIT
//! Explicit migration between supported INI schemas.
use super::{Device, LIMITS, ORIGINAL, Writer, complete_change};
use mountweazle_core::{
    record::{MAX_PAYLOAD, PAGE_BYTES},
    settings::{Diagnostics, Schema, migrate, validate},
};
use std::num::NonZeroU32;

fn translate(input: &str, upgrade: bool) -> Option<String> {
    let mut scratch = [0; MAX_PAYLOAD];
    let     target  = if upgrade { Schema::Two } else { Schema::One };
    let     output  = migrate(input, target, &LIMITS, &mut scratch).ok()?;
    Some(String::from_utf8(output.to_vec()).unwrap())
}

#[test]
fn visibility_migration_preserves_all_nine_legacy_combinations() {
    for enabled in [None, Some(false), Some(true)] {
        for letter in [None, Some(false), Some(true)] {
            let mut original = String::from_utf8(ORIGINAL.to_vec()).unwrap();
            original.push_str("[diagnostics]\n; keep this comment\n");

            if let Some(value) = letter {
                original.push_str(&format!("auto_assign_drive_letter={value}\n"));
            }

            if let Some(value) = enabled {
                original.push_str(&format!("enabled={value}\n"));
            }

            original = original.replace('\n', "\r\n");
            let upgraded = translate(&original, true).unwrap();
            assert!(upgraded.contains("; keep this comment\r\n"));
            let new = validate(upgraded.as_bytes(), &LIMITS).unwrap();
            assert_eq!(new.schema, Schema::Two);
            let old = validate(original.as_bytes(), &LIMITS).unwrap();
            assert_eq!(new.diagnostics, old.diagnostics);
            let canonical = translate(&upgraded, false).unwrap();
            let restored  = validate(canonical.as_bytes(), &LIMITS).unwrap();
            assert_eq!(restored.diagnostics,                 old.diagnostics);
            assert_eq!(restored.drives(),                    old.drives());
            assert_eq!(restored.floppy_subclass(),           old.floppy_subclass());
            assert_eq!(translate(&canonical, true).unwrap(), upgraded);
        }
    }
}

#[test]
fn schema_review_rejects_mixed_versions_and_never_truncates() {
    let original = std::str::from_utf8(ORIGINAL).unwrap();
    let current  = translate(original, true).unwrap();
    assert!(translate(&current, true).is_none());
    assert!(translate(original, false).is_none());
    assert!(translate(&current.replace("version=2", "version=3"), false).is_none());

    for extra in [
        "enabled=true",
        "auto_assign_drive_letter=false",
        "visibility=unknown",
        "visibility=AutoLetter\nvisibility=Disabled",
        "unknown=1",
    ] {
        assert!(translate(&format!("{current}[diagnostics]\n{extra}"), false).is_none());
    }

    let prefix = format!("{original}[diagnostics]\nenabled=false\n");
    let full   = format!("{prefix}{}", "\n".repeat(MAX_PAYLOAD - prefix.len()));
    assert!(validate(full.as_bytes(), &LIMITS).is_ok());
    assert!(translate(&full, true).is_none());
    assert!(translate(&format!("{full}\n"), true).is_none());
}

#[test]
fn both_migrations_survive_every_settings_cut() {
    let mut device =  Device::new(4, 41);
    let     page   = &mut device.nor.pages[1];
    let     old    =  format!(
        "{}[diagnostics]\nauto_assign_drive_letter=true",
        std::str::from_utf8(ORIGINAL).unwrap()
    );
    validate(old.as_bytes(), &LIMITS)
        .unwrap()
        .prepare(page, 9)
        .unwrap();
    page[super::MARKER..].fill(0);
    let new = translate(&old, true).unwrap();
    assert!(new.ends_with("visibility=AutoLetter"));
    let restored = translate(&new, false).unwrap();
    assert_eq!(restored, old);
    let mut image  = [0; PAGE_BYTES];
    let mut writer = Writer::new(&mut image, NonZeroU32::new(3).unwrap());

    for (generation, before, after) in [(9, &old, &new), (10, &new, &restored)] {
        writer
            .prepare_bytes(device.slots(), Some(generation), after.as_bytes(), &LIMITS)
            .unwrap();
        complete_change(
            &mut device,
            &mut writer,
            generation + 1,
            before.as_bytes(),
            after.as_bytes(),
        );
    }
}

#[test]
fn version_order_limits_and_backup_envelopes_are_independent() {
    let old    = std::str::from_utf8(ORIGINAL).unwrap();
    let source = format!("[diagnostics]\r\n  enabled = false\r\n# visibility=ignored\r\n{old}");
    let new    = translate(&source, true).unwrap();
    assert!(new.starts_with("[diagnostics]\r\nvisibility=Disabled\r\n# visibility=ignored\r\n"));
    let candidate = validate(new.as_bytes(), &LIMITS).unwrap();
    assert_eq!(candidate.diagnostics, Diagnostics::Disabled);

    for version in [1, 2] {
        let backup   = super::portable_image(version, new.as_bytes());
        let imported = super::snapshot::import(&backup, &LIMITS).unwrap();
        assert_eq!(imported.candidate, candidate);
    }

    let mut scratch = [0; MAX_PAYLOAD + 1];
    let     short   = new.len() - 1;
    assert!(migrate(&source, Schema::Two, &LIMITS, &mut scratch[..short]).is_err());
    assert_eq!(
        migrate(&source, Schema::Two, &LIMITS, &mut scratch[..new.len()]).unwrap(),
        new.as_bytes()
    );
    let prefix = format!("{old}[diagnostics]\nenabled=false\n");
    let full   = format!("{prefix}{}", " ".repeat(MAX_PAYLOAD - prefix.len()));
    assert!(migrate(&full, Schema::Two, &LIMITS, &mut scratch).is_err());

    for invalid in [
        format!("{old}[diagnostics]\nvisibility=Letterless"),
        new.replace("Disabled", "disabled"),
        new.replace("Disabled", "Disabled\nenabled=false"),
        new.replace("Disabled", "Disabled\nauto_assign_drive_letter=false"),
        new.replace("schema_version=2", "schema_version=2\nschema_version=1"),
    ] {
        assert!(validate(invalid.as_bytes(), &LIMITS).is_err());
    }
}
