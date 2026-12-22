// SPDX-License-Identifier: MIT
//! Initial on-disk directory positions, independently checked against the fixture.
pub const ENTRY_BYTES  : usize = 32;
pub const LABEL_ENTRY  : usize = 3 * ENTRY_BYTES;
pub const CONFIG_ENTRY : usize = LABEL_ENTRY + ENTRY_BYTES;
pub const COMMAND_ENTRY: usize = CONFIG_ENTRY + ENTRY_BYTES;
pub const EXTRA_ENTRY  : usize = COMMAND_ENTRY + ENTRY_BYTES;
