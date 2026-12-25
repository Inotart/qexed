//! Anvil region file (`.mca`) read/write.

use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::error::{WorldError, WorldResult};

const SECTOR: usize = 4096;
const HEADER: usize = SECTOR * 2;

pub fn region_path(dir: &Path, cx: i32, cz: i32) -> std::path::PathBuf {
    dir.join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))
}

fn index(lx: i32, lz: i32) -> usize {
    ((lz & 31) * 32 + (lx & 31)) as usize
}

fn location(data: &[u8], i: usize) -> (usize, usize) {
    let off = i * 4;
    let sector = ((data[off] as usize) << 16)
        | ((data[off + 1] as usize) << 8)
        | (data[off + 2] as usize);
    let count = data[off + 3] as usize;
    (sector, count)
}

/// Reads and decompresses one chunk's NBT payload from a region file.
pub fn read_chunk(region: &Path, local_x: i32, local_z: i32) -> WorldResult<Option<Vec<u8>>> {
    if !region.is_file() {
        return Ok(None);
    }
    let mut data = Vec::new();
    File::open(region)?.read_to_end(&mut data)?;
    let i = index(local_x, local_z);
    if (i * 4 + 4) > data.len() {
        return Ok(None);
    }
    let (offset, _) = location(&data, i);
    if offset == 0 {
        return Ok(None);
    }
    let start = offset * SECTOR;
    if start + 5 > data.len() {
        return Err(WorldError::Data("region chunk header out of bounds".into()));
    }
    let length = u32::from_be_bytes([
        data[start],
        data[start + 1],
        data[start + 2],
        data[start + 3],
    ]) as usize;
    let comp = data[start + 4] & 0x7F;
    if length == 0 {
        return Ok(None);
    }
    let end = start + 4 + length.min(data.len() - start - 4);
    let payload = &data[start + 5..end];
    match comp {
        1 => Ok(Some(payload.to_vec())),
        2 => {
            let mut out = Vec::new();
            ZlibDecoder::new(payload).read_to_end(&mut out)?;
            Ok(Some(out))
        }
        3 => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(payload).read_to_end(&mut out)?;
            Ok(Some(out))
        }
        other => Err(WorldError::Data(format!(
            "unsupported region compression {other}"
        ))),
    }
}

/// Compresses and writes a chunk NBT payload into a region file, growing it as needed.
pub fn write_chunk(region: &Path, local_x: i32, local_z: i32, nbt: &[u8]) -> WorldResult<()> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(nbt)?;
    let compressed = encoder.finish()?;
    let total = compressed.len() + 1; // 压缩类型字节 + zlib 载荷
    let sectors_needed = (total + 4 + SECTOR - 1) / SECTOR;
    if sectors_needed > 255 {
        return Err(WorldError::Data("chunk too large for region".into()));
    }
    if let Some(parent) = region.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(region)?;
    let file_len = file.metadata()?.len() as usize;
    let data_len = file_len.max(HEADER);
    let mut data = vec![0u8; data_len];
    if file_len > 0 {
        file.read_exact(&mut data[..file_len])?;
    }

    let i = index(local_x, local_z);
    let (old_sector, old_count) = location(&data, i);
    let (sector, overwrite) = if old_sector != 0 && old_count >= sectors_needed {
        (old_sector, true)
    } else {
        (append_sector(&data), false)
    };
    if !overwrite {
        let new_len = (sector + sectors_needed) * SECTOR;
        data.resize(new_len, 0);
    }
    let start = sector * SECTOR;
    data[start..start + 4].copy_from_slice(&((total) as u32).to_be_bytes());
    data[start + 4] = 2; // zlib
    data[start + 5..start + 4 + total].copy_from_slice(&compressed);
    // zero the rest of the allocated sectors
    for b in &mut data[start + 4 + total..start + sectors_needed * SECTOR] {
        *b = 0;
    }
    let off = i * 4;
    data[off] = ((sector >> 16) & 0xFF) as u8;
    data[off + 1] = ((sector >> 8) & 0xFF) as u8;
    data[off + 2] = (sector & 0xFF) as u8;
    data[off + 3] = sectors_needed as u8;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32;
    // timestamp table is at SECTOR..2*SECTOR
    let t = SECTOR + i * 4;
    data[t..t + 4].copy_from_slice(&now.to_be_bytes());

    file.seek(SeekFrom::Start(0))?;
    file.set_len(data.len() as u64)?;
    file.write_all(&data)?;
    file.flush()?;
    Ok(())
}

fn append_sector(data: &[u8]) -> usize {
    let mut max_end = HEADER;
    for i in 0..1024 {
        let (offset, count) = location(data, i);
        if offset != 0 {
            max_end = max_end.max((offset + count) * SECTOR);
        }
    }
    max_end / SECTOR
}

/// Round-trips one chunk through an Anvil region file and returns its NBT bytes.
pub fn roundtrip(region: &Path, local_x: i32, local_z: i32, nbt: &[u8]) -> WorldResult<Vec<u8>> {
    write_chunk(region, local_x, local_z, nbt)?;
    let mut cur =
        Cursor::new(read_chunk(region, local_x, local_z)?.ok_or_else(|| {
            WorldError::Data("region roundtrip: chunk missing after write".into())
        })?);
    let mut out = Vec::new();
    cur.read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_roundtrip_returns_original_nbt_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "qexed_region_roundtrip_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = region_path(&dir, 2, -2);
        let payload: Vec<u8> = (0..10_000u32).map(|v| (v % 251) as u8).collect();
        let got = roundtrip(&path, 2, 30, &payload).expect("roundtrip");
        assert_eq!(got, payload);
        // 同区域不同区块互不覆盖。
        let neighbour = b"neighbour chunk nbt".to_vec();
        let got = roundtrip(&path, 3, 30, &neighbour).expect("neighbour roundtrip");
        assert_eq!(got, neighbour);
        let stored = read_chunk(&path, 2, 30).unwrap().unwrap();
        assert_eq!(stored, payload);
        // 覆盖写（同一槽位写更小载荷）也应可读。
        let small = b"second payload".to_vec();
        let got = roundtrip(&path, 2, 30, &small).expect("overwrite roundtrip");
        assert_eq!(got, small);
        let _ = fs::remove_dir_all(&dir);
    }
}
