// SPDX-License-Identifier: MIT
//! Host-only schema 2 proposal. The firmware continues to accept schema 1.
use super::{Device, LIMITS, ORIGINAL, Writer, complete_change};
use mountweazle_core::{
    record::{MAX_PAYLOAD, PAGE_BYTES},
    settings::{Diagnostics, validate},
};
use std::num::NonZeroU32;

const POLICY: [(&str, Diagnostics); 3] = [
    ("Disabled",   Diagnostics::Disabled),
    ("Letterless", Diagnostics::Letterless),
    ("AutoLetter", Diagnostics::AutoLetter),
];

// Translate complete bundles only. Leave profile, drive and USB keys to
// the production parser, including all duplicate and dependency checks.
fn translate(input: &str, upgrade: bool) -> Option<String> {
    if input.len() > MAX_PAYLOAD {
        return None;
    }

    let active = if upgrade {
        Some(validate(input.as_bytes(), &LIMITS).ok()?.diagnostics)
    } else {
        None
    };

    let mut section = "";
    let mut version = false;
    let mut policy  = false;
    let mut output  = String::new();

    for line in input.split_inclusive('\n') {
        let raw  = line
                       .strip_suffix("\r\n")
                       .or_else(|| line.strip_suffix('\n'))
                       .unwrap_or(line);
        let text = raw.trim_matches([' ', '\t']);

        if text.starts_with('[') {
            section = text;
        } else if !text.is_empty() && !text.starts_with(['#', ';']) {
            let (key, value) =  text.split_once('=')?;
            let key          =  key.trim_ascii();
            let value        =  value.trim_ascii();
            let end          = &line[raw.len()..];

            if section == "[system]" && key == "schema_version" {
                if version || value != if upgrade { "1" } else { "2" } {
                    return None;
                }

                version = true;
                output.push_str(if upgrade {
                    "schema_version=2"
                } else {
                    "schema_version=1"
                });
                output.push_str(end);
                continue;
            }

            if section == "[diagnostics]" {
                if let Some(current) = active {
                    // Both old keys are already validated. Emit once at the first.
                    if !policy {
                        let (name, _) = POLICY.iter().find(|(_, mode)| *mode == current)?;
                        output.push_str("visibility=");
                        output.push_str(name);
                        output.push_str(end);
                    }
                } else {
                    if key != "visibility" || policy {
                        return None;
                    }

                    output.push_str(match value {
                        "Disabled"   => "enabled=false",
                        "Letterless" => "enabled=true",
                        "AutoLetter" => "auto_assign_drive_letter=true",
                        _            => return None,
                    });
                    output.push_str(end);
                }

                policy = true;
                continue;
            }
        }

        output.push_str(line);
    }

    if !version || output.len() > MAX_PAYLOAD {
        return None;
    }

    if !upgrade {
        validate(output.as_bytes(), &LIMITS).ok()?;
    }

    Some(output)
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
            assert!(validate(upgraded.as_bytes(), &LIMITS).is_err());
            let old       = validate(original.as_bytes(), &LIMITS).unwrap();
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
fn reverse_migration_survives_every_settings_cut() {
    let mut device =  Device::new(4, 41);
    let     page   = &mut device.nor.pages[1];
    validate(ORIGINAL, &LIMITS)
        .unwrap()
        .prepare(page, 9)
        .unwrap();
    page[super::MARKER..].fill(0);
    let proposed = translate(std::str::from_utf8(ORIGINAL).unwrap(), true).unwrap()
        + "[diagnostics]\nvisibility=AutoLetter";
    let current  = translate(&proposed, false).unwrap();
    assert_eq!(
        validate(current.as_bytes(), &LIMITS).unwrap().diagnostics,
        Diagnostics::AutoLetter
    );
    let mut image  = [0; PAGE_BYTES];
    let mut writer = Writer::new(&mut image, NonZeroU32::new(3).unwrap());
    writer
        .prepare_bytes(device.slots(), Some(9), current.as_bytes(), &LIMITS)
        .unwrap();
    complete_change(&mut device, &mut writer, 10, ORIGINAL, current.as_bytes());
}
