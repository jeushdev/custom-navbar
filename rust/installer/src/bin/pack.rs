//! Copies a program and gives it the icon, name and version that Windows shows. Usage: pack <from> <to> <what it is>
use dockcraft::scene::emblem;
use std::io::Result;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW};

const ICON: usize = 3;
const ICON_GROUP: usize = 14;
const VERSION: usize = 16;
const MANIFEST: usize = 24;
const ENGLISH: u16 = 0x409;
const SIDES: [i32; 6] = [16, 24, 32, 48, 64, 256];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, about] = args.as_slice() else { panic!("usage: pack <from> <to> <what it is>") };
    std::fs::copy(from, to)?;
    let mut group = [0u16, 1, SIDES.len() as u16].map(u16::to_le_bytes).concat();
    let mut resources = vec![];
    for (i, side) in SIDES.into_iter().enumerate() {
        let image = picture(side);
        group.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]); // 256 is written as 0.
        group.extend((image.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
        resources.push((ICON, i + 1, image));
    }
    resources.push((ICON_GROUP, 1, group));
    resources.push((VERSION, 1, version(about, to)));
    resources.push((MANIFEST, 1, br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>
"#.to_vec()));
    unsafe {
        let file = BeginUpdateResourceW(&HSTRING::from(to.as_str()), true)?; // Nothing that the linker put there stays.
        for (kind, id, data) in &resources {
            UpdateResourceW(
                file,
                PCWSTR(*kind as _),
                PCWSTR(*id as _),
                ENGLISH,
                Some(data.as_ptr() as _),
                data.len() as u32,
            )?;
        }
        EndUpdateResourceW(file, false)?;
    }
    println!("{to}: {} KB", std::fs::metadata(to)?.len() / 1024);
    Ok(())
}

/// The emblem as Windows keeps icons: a header, the rows from the bottom up, and an empty mask.
fn picture(side: i32) -> Vec<u8> {
    let (cells, pixels) = emblem();
    let mut image = 40u32.to_le_bytes().to_vec();
    image.extend([side, side * 2].map(i32::to_le_bytes).concat());
    image.extend([1u8, 0, 32, 0]);
    image.extend([0u8; 24]);
    for y in (0..side).rev() {
        for x in 0..side {
            image.extend(pixels[(y * cells / side * cells + x * cells / side) as usize].to_le_bytes());
        }
    }
    image.extend(vec![0u8; ((side + 31) / 32 * 4 * side) as usize]);
    image
}

/// What Windows shows under Details, in its own nested format.
fn version(about: &str, file: &str) -> Vec<u8> {
    let text = env!("CARGO_PKG_VERSION");
    let numbers: Vec<u32> = text.split('.').map(|part| part.parse().expect("a version such as 1.2.3")).collect();
    let (high, low) = (numbers[0] << 16 | numbers[1], numbers[2] << 16);
    let fixed =
        [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].map(u32::to_le_bytes).concat();
    let name = std::path::Path::new(file).file_name().unwrap_or_default().to_string_lossy();
    let strings = [
        ("FileDescription", about),
        ("FileVersion", text),
        ("InternalName", "Dockcraft"),
        ("OriginalFilename", &name),
        ("ProductName", "Dockcraft"),
        ("ProductVersion", text),
    ];
    let strings = strings.map(|(key, value)| {
        let value: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        block(key, true, &value, &[])
    });
    let table = block("040904B0", true, &[], &strings);
    let translation = block("Translation", false, &[0x09, 0x04, 0xB0, 0x04], &[]);
    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[block("StringFileInfo", true, &[], &[table]), block("VarFileInfo", true, &[], &[translation])],
    )
}

fn block(key: &str, is_text: bool, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let fill = |data: &mut Vec<u8>| {
        while data.len() % 4 != 0 {
            data.push(0)
        }
    };
    let length = if is_text { value.len() / 2 } else { value.len() } as u16;
    let mut data = [0, length, is_text as u16].map(u16::to_le_bytes).concat();
    data.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    fill(&mut data);
    data.extend(value);
    for part in inside {
        fill(&mut data);
        data.extend(part);
    }
    let size = (data.len() as u16).to_le_bytes();
    data[..2].copy_from_slice(&size);
    data
}
