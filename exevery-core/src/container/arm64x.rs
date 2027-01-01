/// The x64 view of an ARM64X image: the file with its ARM64X dynamic value
/// relocations applied, which is what the loader makes of it in memory for x64
/// code (COFF machine AMD64, the x64 export table and so on). Returns `None`
/// for anything that is not an ARM64X image carrying those relocations.
///
/// An x64 process sees `system32\ntdll.dll` in memory as an x64 image, but the
/// file on disk is the native (ARM64) view, which a program that reads the file
/// cannot use as x64 code.
pub fn arm64x_x64_view(bytes: &[u8]) -> Option<Vec<u8>> {
    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xaa64;
    const IMAGE_DYNAMIC_RELOCATION_ARM64X: u64 = 6;
    let u16_at = |b: &[u8], o: usize| -> Option<u16> {
        Some(u16::from_le_bytes(
            b.get(o..o.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let u32_at = |b: &[u8], o: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            b.get(o..o.checked_add(4)?)?.try_into().ok()?,
        ))
    };
    let u64_at = |b: &[u8], o: usize| -> Option<u64> {
        Some(u64::from_le_bytes(
            b.get(o..o.checked_add(8)?)?.try_into().ok()?,
        ))
    };
    if bytes.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(bytes, 0x3c)? as usize;
    if bytes.get(pe..pe.checked_add(4)?)? != b"PE\0\0"
        || u16_at(bytes, pe + 4)? != IMAGE_FILE_MACHINE_ARM64
    {
        return None;
    }
    let nsec = u16_at(bytes, pe + 6)? as usize;
    let opt_size = u16_at(bytes, pe + 20)? as usize;
    let opt = pe + 24;
    if u16_at(bytes, opt)? != 0x20b {
        return None;
    }
    let headers = u32_at(bytes, opt + 60)? as usize;
    // (virtual address, raw size, raw offset)
    let mut sections = Vec::with_capacity(nsec);
    for i in 0..nsec {
        let s = opt + opt_size + 40 * i;
        sections.push((
            u32_at(bytes, s + 12)?,
            u32_at(bytes, s + 16)?,
            u32_at(bytes, s + 20)?,
        ));
    }
    // A file offset for `len` bytes at `rva`, only where the file holds them.
    let offset = |rva: u32, len: usize| -> Option<usize> {
        let rva = rva as usize;
        if rva.checked_add(len)? <= headers {
            return Some(rva);
        }
        sections.iter().find_map(|&(va, raw, ptr)| {
            let (va, raw) = (va as usize, raw as usize);
            (rva >= va && rva + len <= va + raw).then(|| ptr as usize + rva - va)
        })
    };
    let cfg_rva = u32_at(bytes, opt + 112 + 10 * 8)?;
    let cfg_dir_size = u32_at(bytes, opt + 112 + 10 * 8 + 4)? as usize;
    let cfg = offset(cfg_rva, 4)?;
    let cfg_size = cfg_dir_size.min(u32_at(bytes, cfg)? as usize);
    // DynamicValueRelocTableOffset (u32) and DynamicValueRelocTableSection (u16).
    if cfg_size < 0xe0 + 6 {
        return None;
    }
    let table_off = u32_at(bytes, cfg + 0xe0)?;
    let table_sec = u16_at(bytes, cfg + 0xe4)? as usize;
    let &(sec_va, _, _) = sections.get(table_sec.checked_sub(1)?)?;
    let table = offset(sec_va.checked_add(table_off)?, 8)?;
    // Only version 1 tables are emitted by the toolchains that build Wine.
    if u32_at(bytes, table)? != 1 {
        return None;
    }
    let end = table + 8 + u32_at(bytes, table + 4)? as usize;
    let mut out = bytes.to_vec();
    let mut applied = 0usize;
    let mut p = table + 8;
    while p + 12 <= end {
        let symbol = u64_at(bytes, p)?;
        let size = u32_at(bytes, p + 8)? as usize;
        if symbol != IMAGE_DYNAMIC_RELOCATION_ARM64X {
            p += 12 + size;
            continue;
        }
        let (mut block, blocks_end) = (p + 12, p + 12 + size);
        while block + 8 <= blocks_end {
            let page = u32_at(bytes, block)?;
            let block_size = u32_at(bytes, block + 4)? as usize;
            if block_size < 8 {
                break;
            }
            let (mut e, entries_end) = (block + 8, block + block_size);
            while e + 2 <= entries_end {
                let word = u16_at(bytes, e)?;
                if word == 0 {
                    break;
                }
                e += 2;
                let rva = page.checked_add(u32::from(word & 0xfff))?;
                let arg = word >> 14;
                match (word >> 12) & 3 {
                    // zero fill
                    0 => {
                        let n = 1usize << arg;
                        let o = offset(rva, n)?;
                        out[o..o + n].fill(0);
                    }
                    // assign the value that follows
                    1 => {
                        let n = 1usize << arg;
                        let o = offset(rva, n)?;
                        out[o..o + n].copy_from_slice(bytes.get(e..e + n)?);
                        e += n;
                    }
                    // add a scaled delta to a 32-bit value
                    2 => {
                        let scale = if arg & 2 != 0 { 8 } else { 4 };
                        let delta = i64::from(u16_at(bytes, e)?) * scale;
                        e += 2;
                        let o = offset(rva, 4)?;
                        let v = i64::from(i32::from_le_bytes(out[o..o + 4].try_into().ok()?));
                        let v = if arg & 1 != 0 { v - delta } else { v + delta };
                        out[o..o + 4].copy_from_slice(&(v as i32).to_le_bytes());
                    }
                    _ => return None,
                }
                applied += 1;
            }
            block = entries_end;
        }
        break;
    }
    (applied > 0).then_some(out)
}
