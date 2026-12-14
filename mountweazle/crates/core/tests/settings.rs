// SPDX-License-Identifier: MIT
use mountweazle_core::{
    record::{self, Store},
    settings::{self, Limits, Problem, RecoveryError, validate},
};
const ONE: &str = "[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\nprofile=bench\ninstance_id=test-a\n[profile.bench]\nhead_settle_ms=12\n";
const TWO: &str = "[drive_b]\nphysical_unit=1\ninstance_id=test-b\nprofile=bench\n[drive_b.overrides]\nhead_settle_ms=16\n";
const LIMITS: Limits = [Some(8..=20), Some(10..=16)]; // synthetic board only
const SIZE: usize = 256;
fn sealed(text: &str, generation: u32) -> [u8; SIZE] {
    let mut slot = [0xff; SIZE];
    validate(text.as_bytes(), &LIMITS)
        .unwrap()
        .prepare(&mut slot, generation)
        .unwrap();
    slot[SIZE - 2..].fill(0);
    slot
}
#[test]
fn resolves_all_dependencies_before_exposing_an_active_view() {
    let text = format!("; snapshot\n{}{}", ONE, TWO).replace('\n', "\r\n");
    let set = validate(text.as_bytes(), &LIMITS).unwrap();
    let [Some(a), Some(b)] = set.drives() else {
        panic!("two configured units")
    };
    assert_eq!(
        (a.unit, a.instance, a.profile, a.head_settle_ms),
        (0, "test-a", "bench", 12)
    );
    assert_eq!(
        (b.unit, b.instance, b.profile, b.head_settle_ms),
        (1, "test-b", "bench", 16)
    );
}
#[test]
fn rejected_replacement_preserves_every_active_byte() {
    let active = sealed(ONE, 8);
    for (text, reason) in [
        (
            ONE.replace("profile=bench", "profile=missing"),
            Problem::MissingProfile,
        ),
        (ONE.replace("unit=0", "unit=300"), Problem::OutsideEnvelope),
        (ONE.replace("ms=12", "ms=65536"), Problem::InvalidValue),
        (ONE.replace("ms=12", "ms=0"), Problem::OutsideEnvelope),
        (
            ONE.replace("schema_version=1", "schema_version=2"),
            Problem::Unsupported,
        ),
        (ONE.replace("instance_id=test-a\n", ""), Problem::Missing),
        (
            ONE.replace("profile=bench", "profile=bench\nprofile=bench"),
            Problem::Duplicate,
        ),
        (ONE.replace("[system]", "[system"), Problem::Syntax),
        (format!("{ONE}[profile.extra]\n"), Problem::Missing),
        (
            format!("{ONE}{}", TWO.replace("unit=1", "unit=0")),
            Problem::UnitConflict,
        ),
        (
            format!("{ONE}{}", TWO.replace("test-b", "test-a")),
            Problem::InstanceConflict,
        ),
        (
            format!("{ONE}{}", TWO.replace("ms=16", "ms=17")),
            Problem::OutsideEnvelope,
        ),
        (
            format!("{ONE}[drive_a.overrides]\nignore_wp=true"),
            Problem::Unsupported,
        ),
    ] {
        let mut spare = [0xff; SIZE];
        assert_eq!(
            validate(text.as_bytes(), &LIMITS)
                .map(|set| set.prepare(&mut spare, 9))
                .unwrap_err()
                .problem,
            reason
        );
        assert_eq!(spare, [0xff; SIZE]);
        let (generation, prior) = settings::recover(&active, &spare, &LIMITS)
            .unwrap()
            .unwrap();
        assert_eq!(generation, 8);
        assert_eq!(
            prior.drives(),
            validate(ONE.as_bytes(), &LIMITS).unwrap().drives()
        );
    }
}
#[test]
fn rejects_out_of_bounds_and_unavailable_units() {
    assert_eq!(
        validate(&[0xff], &LIMITS).unwrap_err().problem,
        Problem::Syntax
    );
    assert_eq!(
        validate(&[b' '; 2031], &LIMITS).unwrap_err().problem,
        Problem::TooLarge
    );
    assert_eq!(
        validate(ONE.as_bytes(), &[None, None]).unwrap_err().problem,
        Problem::OutsideEnvelope
    );
    let mut text = ONE.to_owned();
    for n in 0..8 {
        text.push_str(&format!("[profile.p{n}]\nhead_settle_ms=12\n"));
    }
    assert_eq!(
        validate(text.as_bytes(), &LIMITS).unwrap_err().problem,
        Problem::ProfileLimit
    );
}
#[test]
fn torn_updates_recover_exactly_one_semantically_validated_set() {
    let text = format!("{ONE}{TWO}");
    let old = sealed(ONE, 1);
    let new = sealed(&text, 2);
    for cut in 0..=SIZE {
        let mut interrupted = [0xff; SIZE];
        interrupted[..cut].copy_from_slice(&new[..cut]);
        let (generation, set) = settings::recover(&interrupted, &old, &LIMITS)
            .unwrap()
            .unwrap();
        assert_eq!(generation, if cut == SIZE { 2 } else { 1 });
        assert_eq!(set.drives()[1].is_some(), cut == SIZE);
    }
    // A correct CRC cannot authorize stale or incompatible profile semantics.
    let mut bad = [0xff; SIZE];
    record::prepare(
        &mut bad,
        Store::Settings,
        3,
        ONE.replace("profile=bench", "profile=nope").as_bytes(),
    )
    .unwrap();
    bad[SIZE - 2..].fill(0);
    assert!(
        matches!(settings::recover(&old,&bad,&LIMITS),Err(RecoveryError::Invalid{generation:3,reason}) if reason.problem==Problem::MissingProfile)
    );
}
