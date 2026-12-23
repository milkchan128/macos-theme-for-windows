//! 글꼴 파일 몇 개를 시스템 글꼴 이름을 가진 TTC 하나로 다시 묶는다.
//! 글자 데이터는 모든 이름이 공유하고, `name`과 줄 높이 표만 새로 쓴다.

/// 글꼴 하나의 표 목록
struct Source<'a> {
    version: [u8; 4],
    tables: Vec<([u8; 4], &'a [u8])>,
}

#[derive(Clone, Debug)]
pub struct Face {
    /// `sources`에서의 위치
    pub source: usize,
    pub family: String,
    /// 한국어 이름. 맑은 고딕처럼 두 이름을 함께 쓰는 글꼴에 필요하다.
    pub family_ko: Option<String>,
    pub weight: u16,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn parse(b: &[u8]) -> Option<Source<'_>> {
    let n = u16_at(b, 4)? as usize;
    let tables = (0..n)
        .map(|i| {
            let r = 12 + i * 16;
            let (at, len) = (u32_at(b, r + 8)? as usize, u32_at(b, r + 12)? as usize);
            Some((b.get(r..r + 4)?.try_into().ok()?, b.get(at..at.checked_add(len)?)?))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Source { version: b.get(..4)?.try_into().ok()?, tables })
}
impl<'a> Source<'a> {
    fn table(&self, tag: &[u8; 4]) -> Option<&'a [u8]> {
        self.tables.iter().find(|t| &t.0 == tag).map(|t| t.1)
    }
}

/// 원래 글꼴에서 저작권·라이선스 문구를 그대로 옮긴다. OFL이 요구하는 조건이다.
fn keep_names(name: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    let (n, base) = (u16_at(name, 2)? as usize, u16_at(name, 4)? as usize);
    let mut out: Vec<(u16, Vec<u8>)> = vec![];
    for i in 0..n {
        let r = 6 + i * 12;
        let id = u16_at(name, r + 6)?;
        if u16_at(name, r)? == 3 && [0, 5, 7, 8, 9, 13, 14].contains(&id) && !out.iter().any(|o| o.0 == id) {
            let at = base + u16_at(name, r + 10)? as usize;
            out.push((id, name.get(at..at + u16_at(name, r + 8)? as usize)?.to_vec()));
        }
    }
    Some(out)
}

fn name_table(face: &Face, original: &[u8]) -> Option<Vec<u8>> {
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let mut rec: Vec<(u16, u16, Vec<u8>)> = keep_names(original)?.into_iter().map(|(id, v)| (0x409, id, v)).collect();
    let mut add = |lang: u16, family: &str| {
        // 굵기가 보통·굵게가 아니면 옛 방식에서는 별도 글꼴 이름으로 나뉜다.
        let (legacy, style, sub) = match face.weight {
            400 => (family.to_string(), "Regular", None),
            700 => (family.to_string(), "Bold", None),
            _ => (format!("{family} Semibold"), "Regular", Some("Semibold")),
        };
        let full = if style == "Bold" { format!("{family} Bold") } else { legacy.clone() };
        rec.push((lang, 1, utf16(&legacy)));
        rec.push((lang, 2, utf16(style)));
        rec.push((lang, 4, utf16(&full)));
        if let Some(sub) = sub {
            rec.push((lang, 16, utf16(family)));
            rec.push((lang, 17, utf16(sub)));
        }
        if lang == 0x409 {
            rec.push((lang, 3, utf16(&format!("macos-theme;{full}"))));
            rec.push((lang, 6, utf16(&full.replace(' ', ""))));
        }
    };
    add(0x409, &face.family);
    if let Some(ko) = &face.family_ko {
        add(0x412, ko);
    }
    rec.sort_by_key(|r| (r.0, r.1));
    let mut head = vec![];
    let mut data: Vec<u8> = vec![];
    for v in [0, rec.len() as u16, 6 + rec.len() as u16 * 12] {
        head.extend(v.to_be_bytes());
    }
    for (lang, id, text) in rec {
        for v in [3, 1, lang, id, text.len() as u16, data.len() as u16] {
            head.extend(v.to_be_bytes());
        }
        data.extend(text);
    }
    head.extend(data);
    Some(head)
}

/// Segoe UI와 같은 줄 높이 비율. 대화 상자 글자가 잘리거나 밀리지 않게 한다.
const ASCENT: f32 = 1.079;
const DESCENT: f32 = 0.251;

fn put(b: &mut [u8], at: usize, v: i32) -> Option<()> {
    b.get_mut(at..at + 2)?.copy_from_slice(&(v as i16).to_be_bytes());
    Some(())
}
fn checksum(b: &[u8]) -> u32 {
    b.chunks(4).fold(0u32, |s, c| {
        let mut w = [0; 4];
        w[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(w))
    })
}

/// 읽을 수 없는 글꼴이면 `None`. 이때는 시스템 글꼴을 건드리지 않아야 한다.
pub fn build(sources: &[Vec<u8>], faces: &[Face]) -> Option<Vec<u8>> {
    let src = sources.iter().map(|s| parse(s)).collect::<Option<Vec<_>>>()?;
    let mut out = b"ttcf\0\x01\0\0".to_vec();
    out.extend((faces.len() as u32).to_be_bytes());
    let index = out.len();
    out.resize(index + faces.len() * 4, 0);
    // 표 디렉터리 자리를 먼저 잡고, 표 내용은 뒤에 이어 쓴다.
    let mut at = out.len();
    let mut dirs = vec![];
    for (i, f) in faces.iter().enumerate() {
        out[index + i * 4..index + i * 4 + 4].copy_from_slice(&(at as u32).to_be_bytes());
        dirs.push(at);
        at += 12 + src.get(f.source)?.tables.len() * 16;
    }
    out.resize(at, 0);
    let mut shared: Vec<((usize, [u8; 4]), (u32, u32, u32))> = vec![];
    for (f, dir) in faces.iter().zip(dirs) {
        let s = &src[f.source];
        let em = u16_at(s.table(b"head")?, 18)? as f32;
        let (up, down) = ((em * ASCENT) as i32, (em * DESCENT) as i32);
        let n = s.tables.len() as u16;
        let log = 15 - n.leading_zeros() as u16;
        out[dir..dir + 4].copy_from_slice(&s.version);
        for (k, v) in [n, 16 << log, log, n * 16 - (16 << log)].into_iter().enumerate() {
            out[dir + 4 + k * 2..dir + 6 + k * 2].copy_from_slice(&v.to_be_bytes());
        }
        for (k, (tag, data)) in s.tables.iter().enumerate() {
            let own = match tag {
                b"name" => Some(name_table(f, data)?),
                b"hhea" => {
                    let mut t = data.to_vec();
                    put(&mut t, 4, up)?;
                    put(&mut t, 6, -down)?;
                    put(&mut t, 8, 0)?;
                    Some(t)
                }
                b"OS/2" => {
                    let mut t = data.to_vec();
                    put(&mut t, 4, f.weight as i32)?;
                    for (p, v) in [(68, up), (70, -down), (72, 0), (74, up), (76, down)] {
                        put(&mut t, p, v)?;
                    }
                    Some(t)
                }
                _ => None,
            };
            let mut write = |d: &[u8]| {
                out.resize(out.len().next_multiple_of(4), 0);
                let r = (checksum(d), out.len() as u32, d.len() as u32);
                out.extend(d);
                r
            };
            let r = match own {
                Some(t) => write(&t),
                None => match shared.iter().find(|x| x.0 == (f.source, *tag)) {
                    Some(x) => x.1,
                    None => {
                        let r = write(data);
                        shared.push(((f.source, *tag), r));
                        r
                    }
                },
            };
            let e = dir + 12 + k * 16;
            out[e..e + 4].copy_from_slice(tag);
            for (j, v) in [r.0, r.1, r.2].into_iter().enumerate() {
                out[e + 4 + j * 4..e + 8 + j * 4].copy_from_slice(&v.to_be_bytes());
            }
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    Some(out)
}

/// 시스템 화면이 쓰는 이름 전체. `sources`는 보통, 중간 굵기, 굵게 순서다.
pub fn system_faces() -> Vec<Face> {
    let mut v = vec![];
    for family in ["Segoe UI", "Segoe UI Variable", "Segoe UI Variable Text", "Segoe UI Variable Display", "Segoe UI Variable Small", "Malgun Gothic"] {
        for (source, weight) in [(0, 400), (1, 600), (2, 700)] {
            if family == "Malgun Gothic" && weight == 600 {
                continue;
            }
            v.push(Face { source, family: family.into(), family_ko: (family == "Malgun Gothic").then(|| "맑은 고딕".into()), weight });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::gfx;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::core::*;

    fn pretendard() -> Vec<Vec<u8>> {
        ["Regular", "SemiBold", "Bold"].iter().map(|w| std::fs::read(format!("../../assets/fonts/Pretendard-{w}.otf")).unwrap()).collect()
    }
    #[test]
    fn 만든_묶음을_directwrite가_시스템_이름으로_읽는다() {
        let pack = build(&pretendard(), &system_faces()).unwrap();
        // 글자 데이터를 공유하므로 원본 세 개보다 크게 늘지 않는다.
        assert!(pack.len() < 5_200_000, "{}", pack.len());
        let path = std::env::temp_dir().join("mtw-fontpack-test.ttc");
        std::fs::write(&path, pack).unwrap();
        unsafe {
            let f = gfx().dwrite.clone();
            let b = f.CreateFontSetBuilder().unwrap();
            b.AddFontFile(&f.CreateFontFileReference(&HSTRING::from(path.as_os_str()), None).unwrap()).unwrap();
            let c: IDWriteFontCollection = f.CreateFontCollectionFromFontSet(&b.CreateFontSet().unwrap()).unwrap().cast().unwrap();
            for name in ["Segoe UI", "맑은 고딕", "Malgun Gothic", "Segoe UI Variable Text"] {
                let (mut i, mut ok) = (0, BOOL(0));
                c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).unwrap();
                assert!(ok.as_bool(), "{name}");
            }
            let (mut i, mut ok) = (0, BOOL(0));
            c.FindFamilyName(w!("Segoe UI"), &mut i, &mut ok).unwrap();
            let fam = c.GetFontFamily(i).unwrap();
            // DirectWrite가 스스로 만드는 기울임꼴은 빼고 센다.
            let mut weights: Vec<i32> = (0..fam.GetFontCount()).map(|k| fam.GetFont(k).unwrap()).filter(|f| f.GetSimulations() == DWRITE_FONT_SIMULATIONS_NONE).map(|f| f.GetWeight().0).collect();
            weights.sort();
            assert_eq!(weights, [400, 600, 700]);
        }
    }
    #[test]
    fn 깨진_글꼴은_묶지_않는다() {
        let mut s = pretendard();
        s[1].truncate(5000);
        assert!(build(&s, &system_faces()).is_none());
        assert!(build(&[vec![]], &system_faces()).is_none());
    }
}
