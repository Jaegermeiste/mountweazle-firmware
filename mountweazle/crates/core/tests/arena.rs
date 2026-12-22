// SPDX-License-Identifier: MIT
use mountweazle_core::arena::{AT32F403A_SERIES, Arena, BASE, CAPACITY, EXTENDED_SRAM_KIB, Layout};

const STOCK: Layout = Layout {
    series    : AT32F403A_SERIES,
    sram_kib  : EXTENDED_SRAM_KIB,
    bss_end   : 0x2000_1880,
    ring_start: 0x2000_1880,
    ring_bytes: mountweazle_core::arena::STREAM_BYTES,
};

#[test]
fn preserve_static_and_stream_bytes_through_maximum_linker_usage() {
    let mut ram = vec![0x5a; EXTENDED_SRAM_KIB as usize * 1024];

    for size in [6272, 6400, 26936, 27064, 32768] {
        let end    = 0x2000_0000 + size;
        let layout = Layout {
            bss_end   : end,
            ring_start: end,
            ..STOCK
        };
        let     (lower, upper) = ram.split_at_mut(160 * 1024);
        let mut arena          = Arena::new(layout, BASE, upper).unwrap();
        let     whole          = arena.reserve(CAPACITY, CAPACITY).unwrap();
        whole.fill(0xa5);
        assert!(arena.reserve(1, 1).is_none());
        assert!(lower.iter().all(|&byte| byte == 0x5a));
        assert_eq!(whole[CAPACITY - 1], 0xa5);
    }
}

#[test]
fn reject_wrong_chip_density_symbols_window_or_ring() {
    let mut window     = vec![0; CAPACITY + 1];
    let     (exact, _) = window.split_at_mut(CAPACITY);

    for series in 0..=255 {
        assert_eq!(
            Arena::new(Layout { series, ..STOCK }, BASE, exact).is_some(),
            series == 7
        );
    }

    for sram_kib in [0, 32, 96, 223, 225, u32::MAX] {
        assert!(Arena::new(Layout { sram_kib, ..STOCK }, BASE, exact).is_none());
    }

    for end in [
        0,
        0x2000_0000,
        0x2000_1881,
        0x2000_8001,
        0x2000_8004,
        u32::MAX,
    ] {
        assert!(
            Arena::new(
                Layout {
                    bss_end: end,
                    ring_start: end,
                    ..STOCK
                },
                BASE,
                exact
            )
            .is_none()
        );
    }

    for ring_bytes in [0, 65536, 131073, u32::MAX] {
        assert!(
            Arena::new(
                Layout {
                    ring_bytes,
                    ..STOCK
                },
                BASE,
                exact
            )
            .is_none()
        );
    }

    assert!(
        Arena::new(
            Layout {
                ring_start: BASE,
                ..STOCK
            },
            BASE,
            exact
        )
        .is_none()
    );
    assert!(Arena::new(STOCK, BASE - 1, exact).is_none());
    assert!(Arena::new(STOCK, BASE, &mut exact[1..]).is_none());
    assert!(Arena::new(STOCK, BASE, &mut window).is_none());
}

#[test]
fn padding_failure_is_atomic_and_live_slices_are_disjoint() {
    let mut window = vec![0; CAPACITY];
    let     ptr    = window.as_ptr();
    let mut arena  = Arena::new(STOCK, BASE, &mut window).unwrap();
    let     header = arena.reserve(1, 1).unwrap();

    for (bytes, align) in [
        (0, 1),
        (1, 0),
        (1, 3),
        (1, CAPACITY * 2),
        (usize::MAX,   2),
        (CAPACITY,   512),
    ] {
        assert!(arena.reserve(bytes, align).is_none());
        assert_eq!(arena.remaining(), CAPACITY - 1);
    }

    let track_a = arena.reserve(18 * 512, 512).unwrap();
    let track_b = arena.reserve(18 * 512, 512).unwrap();
    let rest    = arena.reserve(arena.remaining(), 1).unwrap();
    assert_eq!(track_a.as_ptr(), ptr.wrapping_add(512));
    assert_eq!(track_b.as_ptr(), ptr.wrapping_add(512 + 18 * 512));
    header[0] = 1;
    track_a.fill(2);
    track_b.fill(3);
    rest.fill(4);
    assert_eq!(arena.remaining(), 0);
    assert_eq!(window[0],         1);
    assert!(window[1..512].iter().all(|&byte| byte == 0));
    assert_eq!((window[512], window[19 * 512], window[37 * 512]), (2, 3, 4));
    assert_eq!(window[CAPACITY - 1],                              4);
}

#[test]
fn insufficient_storage_space_preserves_existing_reservations() {
    let mut window = vec![0x53; CAPACITY];
    let mut arena  = Arena::new(STOCK, BASE, &mut window).unwrap();
    let     used   = CAPACITY - 8192 + 1;
    let     prior  = arena.reserve(used, 1).unwrap();
    assert!(arena.storage().is_none());
    assert_eq!(arena.remaining(), CAPACITY - used);
    assert!(prior.iter().all(|&byte| byte == 0x53));
    assert!(window.iter().all(|&byte| byte == 0x53));
}
