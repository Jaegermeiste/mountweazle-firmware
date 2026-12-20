// SPDX-License-Identifier: MIT
#[path = "support/receipt.rs"]
mod receipt;
use mountweazle_core::status_submission::*;
use receipt::*;

const N: usize = 64;
const BLANK: [u8; N] = [0xff; N];
const LOST: [&[u8]; 2] = [&BLANK, &BLANK];
const NONCE: Context = [0xa3; 16];
const FRESH: Context = [0x63; 16];

#[test]
fn confirmation_is_exact_consumed_and_distinct_from_the_next_context() {
    let challenge = || Challenge::new(LOST, NONCE).unwrap();
    let line = challenge().prompt();
    assert_eq!(
        &line,
        b"RESET STATUS RECEIPTS a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3"
    );
    let mut image = [0x44; N];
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
        Challenge::new(LOST, [0x33; 16])
            .unwrap()
            .confirm(&line, FRESH, &mut image)
            .is_err()
    );
    for bad in [[0; 16], [0xff; 16], NONCE] {
        assert!(challenge().confirm(&line, bad, &mut image).is_err());
    }
    assert_eq!(image, [0x44; N]);
    let first = challenge().confirm(&line, FRESH, &mut image).unwrap();
    assert!(matches!(
        first.second(&BLANK, &mut [0; N]),
        Err(Error::Readback)
    ));
}

#[test]
fn every_interrupted_recovery_stays_suspended_and_old_files_stay_invalid() {
    let [left, right] = provision::<N>(LOST, INITIAL);
    assert!(Challenge::new([&left, &right], NONCE).is_err());
    let mut old = BLANK;
    let request = submit(7, 2, 9, INITIAL);
    assert_eq!(
        prepare_receipt(REQUEST, &request, 7, 9, [&left, &right], &mut old),
        Ok(0)
    );
    old[N - 2..].fill(0);
    for lost in [LOST, [&old, &BLANK], [&BLANK, &old], [&old, &old]] {
        let mut output = [0x55; N];
        assert_eq!(
            prepare_receipt(REQUEST, &request, 7, 9, lost, &mut output),
            Err(Error::Unrecoverable)
        );
        assert_eq!(output, [0x55; N]);
        let [a, b] = provision::<N>(lost, FRESH);
        for cut in 0..N {
            let mut page = BLANK;
            page[..cut].copy_from_slice(&a[..cut]);
            assert_eq!(history([&page, lost[1]]), History::RecoveryRequired);
            page[..cut].copy_from_slice(&b[..cut]);
            assert_eq!(history([&a, &page]), History::RecoveryRequired);
        }
        let partial = Challenge::new([&a, &BLANK], NONCE).unwrap();
        let line = partial.prompt();
        assert!(partial.confirm(&line, FRESH, &mut output).is_err());
        let ready: [&[u8]; 2] = [&a, &b];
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
    let mut pages = provision::<N>(LOST, INITIAL);
    let mut previous = BLANK;
    for id in [1, 9, 71, 99] {
        let mut image = BLANK;
        let slot = prepare_receipt(
            REQUEST,
            &submit(7, id, 9, INITIAL),
            7,
            9,
            [&pages[0], &pages[1]],
            &mut image,
        )
        .unwrap();
        image[N - 2..].fill(0);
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
    let [left, right] = provision::<N>(LOST, INITIAL);
    let mut image = BLANK;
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
    image[N - 2..].fill(0);
    assert_eq!(history([&image, &right]), History::RecoveryRequired);
    assert!(Challenge::new([&image, &right], NONCE).is_ok());
}
