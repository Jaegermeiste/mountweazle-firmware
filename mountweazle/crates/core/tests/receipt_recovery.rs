// SPDX-License-Identifier: MIT
#[path = "support/receipt.rs"]
mod receipt;
use mountweazle_core::status_submission::*;
use receipt::*;

const SLOT_BYTES: usize            = 64;
const BLANK     : [u8; SLOT_BYTES] = [0xff; SLOT_BYTES];
const LOST      : [&[u8]; 2]       = [&BLANK, &BLANK];
const FRESH     : Context          = [0x63; 16];

#[test]
fn confirmation_is_exact_consumed_and_distinct_from_the_next_context() {
    // Replay one attempt for each independent mutation of its response.
    let attempt   = next_attempt();
    let challenge = || Challenge::new(LOST, attempt).unwrap();
    let line      = challenge().prompt();
    let expected  = format!(
        "RESET STATUS RECEIPTS {:032x}",
        u128::from_be_bytes(attempt)
    );
    assert_eq!(line.as_slice(), expected.as_bytes());
    let mut image = [0x44; SLOT_BYTES];

    for cut in 0..line.len() {
        assert!(matches!(
            challenge().confirm(&line[..cut], FRESH, &mut image),
            Err(Error::Confirmation)
        ));
        let mut corrupt = line;
        corrupt[cut] ^= 1;
        assert!(challenge().confirm(&corrupt, FRESH, &mut image).is_err());
    }

    assert!(
        Challenge::new(LOST, next_attempt())
            .unwrap()
            .confirm(&line, FRESH, &mut image)
            .is_err()
    );

    for bad in [[0; 16], [0xff; 16], attempt] {
        assert!(challenge().confirm(&line, bad, &mut image).is_err());
    }

    assert_eq!(image, [0x44; SLOT_BYTES]);
    let first = challenge().confirm(&line, FRESH, &mut image).unwrap();
    assert!(matches!(
        first.second(&BLANK, &mut [0; SLOT_BYTES]),
        Err(Error::Readback)
    ));
}

#[test]
fn every_interrupted_recovery_stays_suspended_and_old_files_stay_invalid() {
    let [left, right] = provision::<SLOT_BYTES>(LOST, INITIAL);
    assert!(Challenge::new([&left, &right], next_attempt()).is_err());
    let mut old     = BLANK;
    let     request = submit(7, 2, 9, INITIAL);
    assert_eq!(
        prepare_receipt(REQUEST, &request, 7, 9, [&left, &right], &mut old),
        Ok(0)
    );
    old[SLOT_BYTES - 2..].fill(0);

    for lost in [LOST, [&old, &BLANK], [&BLANK, &old], [&old, &old]] {
        let mut output = [0x55; SLOT_BYTES];
        assert_eq!(
            prepare_receipt(REQUEST, &request, 7, 9, lost, &mut output),
            Err(Error::Unrecoverable)
        );
        assert_eq!(output, [0x55; SLOT_BYTES]);
        let [first_page, second_page] = provision::<SLOT_BYTES>(lost, FRESH);

        for cut in 0..SLOT_BYTES {
            let mut page = BLANK;
            page[..cut].copy_from_slice(&first_page[..cut]);
            assert_eq!(history([&page, lost[1]]), History::RecoveryRequired);
            page[..cut].copy_from_slice(&second_page[..cut]);
            assert_eq!(history([&first_page, &page]), History::RecoveryRequired);
        }

        let partial = Challenge::new([&first_page, &BLANK], next_attempt()).unwrap();
        let line    = partial.prompt();
        assert!(partial.confirm(&line, FRESH, &mut output).is_err());
        let ready: [&[u8]; 2] = [&first_page, &second_page];
        assert_eq!(
            history(ready),
            History::Ready {
                context: FRESH,
                last: 0,
                replace: 0
            }
        );
        assert_eq!(
            prepare_receipt(REQUEST, &request, 7, 9, ready, &mut output),
            Err(Error::Context)
        );
        let current = submit(7, 2, 9, FRESH);

        for cut in 0..current.len() {
            let mut mixed = request;
            mixed[..cut].copy_from_slice(&current[..cut]);

            if mixed != current {
                assert!(prepare_receipt(REQUEST, &mixed, 7, 9, ready, &mut output).is_err());
            }
        }

        assert_eq!(
            prepare_receipt(REQUEST, &current, 7, 10, ready, &mut output),
            Err(Error::Context)
        );
        assert_eq!(
            prepare_receipt(REQUEST, &current, 7, 9, ready, &mut output),
            Ok(0)
        );
    }
}

#[test]
fn linked_history_accepts_sparse_ids_but_rejects_disconnected_valid_pages() {
    let mut pages    = provision::<SLOT_BYTES>(LOST, INITIAL);
    let mut previous = BLANK;

    for id in [1, 9, 71, 99] {
        let mut image = BLANK;
        let     slot  = prepare_receipt(
                            REQUEST,
                            &submit(7, id, 9, INITIAL),
                            7,
                            9,
                            [&pages[0], &pages[1]],
                            &mut image,
                        )
                        .unwrap();
        image[SLOT_BYTES - 2..].fill(0);
        previous = std::mem::replace(&mut pages[slot], image);
        assert_eq!(
            history([&pages[0], &pages[1]]),
            History::Ready {
                context: INITIAL,
                last: id,
                replace: 1 - slot
            }
        );
    }

    assert_eq!(history([&previous, &pages[1]]), History::RecoveryRequired);
    assert_eq!(history([&pages[0], &pages[0]]), History::RecoveryRequired);
    assert_eq!(
        prepare_receipt(
            REQUEST,
            &[0; 24],
            7,
            9,
            [&pages[0], &pages[1]],
            &mut previous
        ),
        Err(Error::Request)
    );
}

#[test]
fn exhausted_ids_cannot_wrap_or_leave_recovery_locked_out() {
    let     [left, right] = provision::<SLOT_BYTES>(LOST, INITIAL);
    let mut image         = BLANK;
    assert_eq!(
        prepare_receipt(
            REQUEST,
            &submit(7, u32::MAX, 9, INITIAL),
            7,
            9,
            [&left, &right],
            &mut image
        ),
        Ok(0)
    );
    image[SLOT_BYTES - 2..].fill(0);
    assert_eq!(history([&image, &right]), History::RecoveryRequired);
    assert!(Challenge::new([&image, &right], next_attempt()).is_ok());
}

#[test]
fn ambiguous_receipts_cannot_advance_the_context() {
    use mountweazle_core::record::{self, MARKER_BYTES, Store};
    assert_eq!(
        history([&BLANK, &BLANK[..SLOT_BYTES - 1]]),
        History::RecoveryRequired
    );
    assert_eq!(
        prepare_receipt(
            REQUEST,
            &submit(1, 1, 1, [0; 16]),
            1,
            1,
            LOST,
            &mut [0; SLOT_BYTES]
        ),
        Err(Error::Context)
    );
    let mut slots = provision::<SLOT_BYTES>(LOST, FRESH);

    for payload in [b"MWRA".as_slice(), b"short"] {
        record::prepare(&mut slots[0], Store::StatusReceipt, 1, payload).unwrap();
        slots[0][SLOT_BYTES - MARKER_BYTES..].fill(0);
        assert_eq!(history([&slots[0], &slots[1]]), History::RecoveryRequired);
    }

    let     challenge = Challenge::new(LOST, next_attempt()).unwrap();
    let     prompt    = challenge.prompt();
    let mut image     = BLANK;
    let     attempt   = challenge.confirm(&prompt, FRESH, &mut image).unwrap();
    let mut committed = BLANK;
    committed.copy_from_slice(attempt.first().prepared());
    committed[SLOT_BYTES - MARKER_BYTES..].fill(0);
    assert!(matches!(
        attempt.second(&committed, &mut [0; SLOT_BYTES - 1]),
        Err(Error::Request)
    ));
}
