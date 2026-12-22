// SPDX-License-Identifier: MIT
use mountweazle_core::events::{Event, Filter, Kind, Queue, Severity};

fn sample(kind: Kind, sequence: u32) -> Event {
    Event {
        kind,
        sequence,
        boot_id  : 7,
        uptime_us: u64::from(sequence) * 100,
    }
}

#[test]
fn thresholds_overrides_and_essential_routing() {
    let runtime = Filter {
        default    : Severity::Trace,
        usb        : Some(Severity::Warning),
        journal    : None,
        diagnostics: None,
        settings   : None,
    };
    let persistent = Filter {
        default    : Severity::Critical,
        usb        : None,
        journal    : None,
        diagnostics: None,
        settings   : None,
    };
    assert!(!runtime.accepts(Kind::UsbConfigured, false));
    assert!(runtime.accepts(Kind::BotReset, false));
    assert!(!persistent.accepts(Kind::BotReset, true));
    assert!(persistent.accepts(Kind::UsbConfigured, true));
    assert!(persistent.accepts(Kind::UsbControllerFault, true));
    assert!(!persistent.accepts(Kind::JournalUnavailable, true));
    assert!(runtime.accepts(Kind::JournalUnavailable, false));
}

#[test]
fn wrap_priority_backpressure_and_saturating_loss() {
    let mut queue = Queue::<3>::default();

    for seq in 0..2 {
        assert!(queue.push(sample(Kind::BotReset, seq)));
    }

    assert!(!queue.push(sample(Kind::BotReset, 2)));
    assert!(queue.push(sample(Kind::UsbControllerFault, 3)));
    assert!(!queue.push(sample(Kind::UsbControllerFault, 4)));
    assert_eq!(queue.peek(2).unwrap().sequence, 3);
    assert_eq!(queue.pop().unwrap().sequence,   0);
    assert_eq!(queue.pop().unwrap().sequence,   1);
    assert!(queue.push(sample(Kind::BotReset, 5)));
    assert_eq!(queue.pop().unwrap().sequence, 3);
    assert_eq!(queue.pop().unwrap().sequence, 5);
    assert_eq!(queue.pop(),                   None);
    assert_eq!(queue.dropped,                 2);
    let mut empty = Queue::<0>::default();
    empty.dropped = u32::MAX;
    assert!(!empty.push(sample(Kind::UsbControllerFault, 0)));
    assert_eq!(empty.dropped,          u32::MAX);
    assert_eq!(empty.peek(usize::MAX), None);
}

#[test]
fn deferred_batch_retries_until_committed() {
    use mountweazle_core::{
        events::encode_batch,
        record::{Store, inspect, prepare},
    };
    let mut queue = Queue::<4>::default();
    assert!(queue.push(sample(Kind::UsbConfigured, 1)));
    assert!(queue.push(sample(Kind::BotReset, 2)));
    let mut payload = [0; 36];
    assert_eq!(encode_batch(&queue, &mut payload[..17]), 0);
    assert_eq!(encode_batch(&queue, &mut payload),       2);
    assert_eq!(
        payload[..18],
        [1, 0, 7, 0, 0, 0, 1, 0, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        payload[18..],
        [2, 0, 7, 0, 0, 0, 2, 0, 0, 0, 200, 0, 0, 0, 0, 0, 0, 0]
    );
    let mut slot = [0xff; 64];
    prepare(&mut slot, Store::Events, 1, &payload).unwrap();

    for cut in 0..=64 {
        let mut flash = [0xff; 64];
        flash[..cut].copy_from_slice(&slot[..cut]);

        if cut > 62 {
            flash[62..cut].fill(0);
        }

        let batch = inspect(&flash, Store::Events).unwrap();

        if cut == 64 {
            assert_eq!(batch.unwrap().payload, payload);

            for _ in 0..2 {
                queue.pop().unwrap();
            }
        } else {
            assert!(batch.is_none());
            assert_eq!(queue.peek(0).unwrap().sequence, 1);
        }
    }

    assert!(queue.pop().is_none());
}

#[test]
fn refuse_bad_or_unknown_journal_rows_even_in_omitted_prefix() {
    use mountweazle_core::{
        events::{EVENT_BYTES, ReportError, page_report},
        record::{MARKER_BYTES, Store, prepare},
    };
    const PAGE_BYTES: usize = 256;
    let mut page   = [0; PAGE_BYTES];
    let mut output = [0x55; 110];
    let mut body   = [0; EVENT_BYTES * 2];
    body[EVENT_BYTES] = Kind::BotReset as u8;

    for (len, expected) in [
        (0,               ReportError::InvalidBatch),
        (EVENT_BYTES + 1, ReportError::InvalidBatch),
        (body.len(),      ReportError::UnknownEvent),
    ] {
        prepare(&mut page, Store::Events, 1, &body[..len]).unwrap();
        page[PAGE_BYTES - MARKER_BYTES..].fill(0);
        assert_eq!(page_report(&page, &mut output), Err(expected));
        assert_eq!(output,                          [0x55; 110]);
    }

    body[0] = Kind::UsbConfigured as u8;
    prepare(&mut page, Store::Events, 1, &body).unwrap();
    page[PAGE_BYTES - MARKER_BYTES..].fill(0);
    assert_eq!(
        page_report(&page, &mut output[..80]),
        Err(ReportError::Capacity)
    );
    page[14] ^= 1;
    assert_eq!(
        page_report(&page, &mut output),
        Err(ReportError::InvalidRecord)
    );
    assert_eq!(output, [0x55; 110]);
}
