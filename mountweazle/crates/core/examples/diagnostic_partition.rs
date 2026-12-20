// SPDX-License-Identifier: MIT
//! Emit one synthetic GPT disk to stdout. No device APIs.
use mountweazle_core::{
    diagnostic_disk::{DISK_SECTORS, Layout},
    diagnostic_fat::{Reports, Volume, Workspace},
};
use std::{
    env,
    io::{self, Write},
};
fn wire_guid(arg: Option<String>) -> Result<[u8; 16], String> {
    let arg = arg.ok_or("missing GPT identifier")?;
    let mut bytes = [0; 16];
    if !arg.is_ascii() || arg.len() != 32 {
        return Err("expected 16 hex bytes".into());
    }
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&arg[i * 2..i * 2 + 2], 16).map_err(|error| error.to_string())?;
    }
    Ok(bytes)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let disk = wire_guid(args.next())?;
    let partition = wire_guid(args.next())?;
    let auto = match args.next().as_deref() {
        Some("auto") => true,
        Some("letterless") => false,
        _ => return Err("unknown policy".into()),
    };
    let layout = Layout::new(disk, partition, auto).map_err(|_| "invalid GPT IDs")?;
    let mut workspace = Workspace::empty();
    let reports = Reports {
        boot_id: 1,
        generation: 1,
        files: [
            b"RAM-only test fixture\r\n",
            b"",
            b"",
            b"no measurements\r\n",
            b"no media\r\n",
            b"",
            b"",
            b"fixture v1\r\n",
        ],
    };
    let volume = Volume::with_reports(
        b"fixture=RAM\r\nsnapshot=1\r\n",
        b"[system]\nschema_version=1\n",
        reports,
        &mut workspace,
    )
    .unwrap();
    let mut sector = [0; 512];
    let mut stream = io::stdout().lock();
    for lba in 0..DISK_SECTORS {
        layout.read(&volume, lba, &mut sector).unwrap();
        stream.write_all(&sector)?;
    }
    Ok(())
}
