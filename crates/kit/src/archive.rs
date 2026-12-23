//! 설치 파일 뒤에 붙는 묶음. `[실행 파일][압축된 묶음][원래 길이 8][압축 길이 8][표식 8]`
use windows::Win32::Storage::Compression::*;
use windows::core::{Error, Result};

pub const MAGIC: &[u8; 8] = b"MTWPACK1";
/// 손상된 길이 값 때문에 메모리를 다 쓰지 않도록 하는 상한.
const MAX: usize = 256 << 20;

pub type Files = Vec<(String, Vec<u8>)>;

pub fn append(exe: &[u8], files: &Files) -> Result<Vec<u8>> {
    let mut raw = vec![];
    for (name, data) in files {
        raw.extend((name.len() as u32).to_le_bytes());
        raw.extend(name.as_bytes());
        raw.extend((data.len() as u32).to_le_bytes());
        raw.extend(data);
    }
    let mut packed = vec![0u8; raw.len() + 65536];
    let mut n = 0;
    unsafe {
        let mut h = Default::default();
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h)?;
        let r = Compress(h, Some(raw.as_ptr().cast()), raw.len(), Some(packed.as_mut_ptr().cast()), packed.len(), &mut n);
        let _ = CloseCompressor(h);
        r?;
    }
    let mut out = exe.to_vec();
    out.extend(&packed[..n]);
    out.extend((raw.len() as u64).to_le_bytes());
    out.extend((n as u64).to_le_bytes());
    out.extend(MAGIC);
    Ok(out)
}

/// (압축 시작 위치, 압축 길이, 원래 길이)
fn footer(file: &[u8]) -> Option<(usize, usize, usize)> {
    let end = file.len().checked_sub(24)?;
    if &file[end + 16..] != MAGIC {
        return None;
    }
    let num = |i: usize| u64::from_le_bytes(file[i..i + 8].try_into().unwrap()) as usize;
    let (raw, packed) = (num(end), num(end + 8));
    (raw <= MAX).then_some((end.checked_sub(packed)?, packed, raw))
}
pub fn has_payload(file: &[u8]) -> bool {
    footer(file).is_some()
}
/// 묶음을 떼어 낸 실행 파일 부분.
pub fn executable(file: &[u8]) -> &[u8] {
    &file[..footer(file).map_or(file.len(), |f| f.0)]
}

pub fn read(file: &[u8]) -> Result<Files> {
    let (at, n, len) = footer(file).ok_or_else(Error::empty)?;
    let mut raw = vec![0u8; len];
    unsafe {
        let mut h = Default::default();
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h)?;
        let mut got = 0;
        let r = Decompress(h, Some(file[at..].as_ptr().cast()), n, Some(raw.as_mut_ptr().cast()), len, Some(&mut got));
        let _ = CloseDecompressor(h);
        r?;
    }
    let mut out = vec![];
    let mut rest = raw.as_slice();
    let bad = Error::empty;
    fn take<'a>(r: &mut &'a [u8]) -> Option<&'a [u8]> {
        let (n, tail) = r.split_first_chunk::<4>()?;
        let (a, b) = tail.split_at_checked(u32::from_le_bytes(*n) as usize)?;
        *r = b;
        Some(a)
    }
    while !rest.is_empty() {
        let name = String::from_utf8(take(&mut rest).ok_or_else(bad)?.to_vec()).map_err(|_| bad())?;
        // 설치 폴더 밖으로 나가는 경로는 받지 않는다.
        if name.contains("..") || name.contains(':') || name.starts_with(['/', '\\']) {
            return Err(bad());
        }
        out.push((name, take(&mut rest).ok_or_else(bad)?.to_vec()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 묶고_푼_내용이_같다() {
        let files = vec![("a.txt".into(), b"hello".to_vec()), ("fonts/b.bin".into(), vec![7; 100_000]), ("empty".into(), vec![])];
        let f = append(b"EXE", &files).unwrap();
        assert!(f.len() < 10_000 && has_payload(&f));
        assert_eq!((executable(&f), read(&f).unwrap()), (&b"EXE"[..], files));
        assert!(!has_payload(b"EXE") && executable(b"EXE") == b"EXE");
    }
    #[test]
    fn 손상되거나_위험한_묶음을_거부한다() {
        let mut f = append(b"E", &vec![("x".into(), vec![1; 5000])]).unwrap();
        f[10] ^= 0xFF;
        f[14] ^= 0xFF;
        assert!(read(&f).map_or(true, |v| v[0].1 != vec![1; 5000]));
        assert!(read(&append(b"E", &vec![("../evil".into(), vec![])]).unwrap()).is_err());
        assert!(read(&append(b"E", &vec![(r"C:\evil".into(), vec![])]).unwrap()).is_err());
    }
}
