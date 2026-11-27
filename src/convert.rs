//! 转码核心：识别源编码 -> 统一转为 GBK -> 处理末尾多余的 `[`

use std::path::{Path, PathBuf};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, GB18030, GBK, UTF_8, UTF_16BE, UTF_16LE};

/// 推断出的源文件编码
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEncoding {
    /// encoding_rs 能解码的编码（覆盖主流单/多字节编码）
    Text {
        encoding: &'static Encoding,
        /// 文件带 BOM
        bom: bool,
        /// 解码时遇到非法字节，已替换为 U+FFFD
        lossy: bool,
    },
    /// encoding_rs 不支持 UTF-32，单独处理
    Utf32 { little_endian: bool },
}

impl SourceEncoding {
    const fn text(encoding: &'static Encoding, bom: bool, lossy: bool) -> Self {
        Self::Text {
            encoding,
            bom,
            lossy,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Text { encoding, bom, .. } => {
                if bom {
                    format!("{} BOM", encoding.name())
                } else {
                    encoding.name().to_owned()
                }
            }
            Self::Utf32 { little_endian } => {
                if little_endian {
                    "UTF-32LE".to_owned()
                } else {
                    "UTF-32BE".to_owned()
                }
            }
        }
    }

    pub fn already_gbk(self) -> bool {
        matches!(self, Self::Text { encoding, .. } if matches!(encoding.name(), "GBK" | "gb18030"))
    }

    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Text { lossy: true, .. })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConvertOptions {
    /// 若第一个或最后一个非空白字符是 `[`，将其删除
    pub strip_brackets: bool,
    /// 直接写回源文件，而不是生成 `xxx_gbk.xxx`
    pub overwrite: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            strip_brackets: true,
            overwrite: false,
        }
    }
}

/// 首/尾多余的 `[` 是否被移除
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StrippedBrackets {
    pub leading: bool,
    pub trailing: bool,
}

impl StrippedBrackets {
    pub const fn any(self) -> bool {
        self.leading || self.trailing
    }

    pub const fn label(self) -> &'static str {
        match (self.leading, self.trailing) {
            (true, true) => "已移除首尾 [",
            (true, false) => "已移除开头 [",
            (false, true) => "已移除末尾 [",
            (false, false) => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConvertReport {
    pub input: PathBuf,
    pub output: PathBuf,
    pub encoding: SourceEncoding,
    /// 文件开头有伪 BOM（例如 `FF FE` 后面其实是普通文本），已丢弃这 2 个字节
    pub ignored_prefix: bool,
    pub stripped_brackets: StrippedBrackets,
    pub unmappable: usize,
    pub bytes_in: usize,
    pub bytes_out: usize,
}

/// 解码结果
#[derive(Debug, Clone)]
pub struct Decoded {
    pub text: String,
    pub encoding: SourceEncoding,
    /// 开头 2 字节是伪造的 UTF-16 BOM，已被丢弃
    pub ignored_prefix: bool,
}

impl Decoded {
    fn complete(text: String, encoding: SourceEncoding) -> Self {
        Self {
            text,
            encoding,
            ignored_prefix: false,
        }
    }
}

/// 读取磁盘文件并转换
pub fn convert_file(input: &Path, options: &ConvertOptions) -> Result<ConvertReport, String> {
    let meta = std::fs::metadata(input).map_err(|e| format!("无法读取文件信息：{e}"))?;
    if meta.is_dir() {
        return Err("这是一个文件夹，请拖入具体的文件".to_owned());
    }
    let data = std::fs::read(input).map_err(|e| format!("读取失败：{e}"))?;
    convert_bytes(input, &data, options)
}

/// 对内存中的字节做转换，并写回磁盘
pub fn convert_bytes(
    input: &Path,
    data: &[u8],
    options: &ConvertOptions,
) -> Result<ConvertReport, String> {
    let Decoded {
        mut text,
        encoding,
        ignored_prefix,
    } = decode(data);

    let stripped_brackets = if options.strip_brackets {
        strip_stray_brackets(&mut text)
    } else {
        StrippedBrackets::default()
    };

    let (bytes, unmappable) = encode_gbk(&text);

    let output = output_path(input, options.overwrite);
    if let Some(dir) = output.parent()
        && !dir.as_os_str().is_empty()
        && !dir.exists()
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建输出目录失败：{e}"))?;
    }
    std::fs::write(&output, &bytes).map_err(|e| format!("写入 {} 失败：{e}", output.display()))?;

    Ok(ConvertReport {
        input: input.to_path_buf(),
        output,
        encoding,
        ignored_prefix,
        stripped_brackets,
        unmappable,
        bytes_in: data.len(),
        bytes_out: bytes.len(),
    })
}

/// 推断编码并解码为 Rust 字符串
pub fn decode(data: &[u8]) -> Decoded {
    // 1. UTF-32 BOM
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE, 0x00, 0x00]) {
        let (text, encoding) = decode_utf32(rest, true);
        return Decoded::complete(text, encoding);
    }
    if let Some(rest) = data.strip_prefix(&[0x00, 0x00, 0xFE, 0xFF]) {
        let (text, encoding) = decode_utf32(rest, false);
        return Decoded::complete(text, encoding);
    }

    // 2. UTF-8 BOM：只有后面确实是合法 UTF-8 才认
    if let Some(rest) = data.strip_prefix(&[0xEF, 0xBB, 0xBF])
        && std::str::from_utf8(rest).is_ok()
    {
        let (text, encoding) = decode_bom(rest, UTF_8);
        return Decoded::complete(text, encoding);
    }

    // 3. UTF-16 BOM：需要验证（有些编辑器会写出假的 FF FE 前缀）
    for (bom, encoding) in [
        (&[0xFFu8, 0xFEu8][..], UTF_16LE),
        (&[0xFEu8, 0xFFu8][..], UTF_16BE),
    ] {
        if let Some(rest) = data.strip_prefix(bom) {
            if let Some((text, detected)) = decode_real_utf16(rest, encoding) {
                return Decoded::complete(text, detected);
            }

            // 不是真正的 UTF-16：把这两个字节当杂散前缀丢掉，按普通文本继续探测
            let (text, detected) = detect(rest);
            return Decoded {
                text,
                encoding: detected,
                ignored_prefix: true,
            };
        }
    }

    let (text, encoding) = detect(data);
    Decoded::complete(text, encoding)
}

/// 不含 BOM 时的编码探测
fn detect(data: &[u8]) -> (String, SourceEncoding) {
    // 1. 没有 BOM 的 UTF-16（UTF-16 的 ASCII 部分在 UTF-8 里也是“合法”的，所以要先判断）
    if let Some(found) = decode_utf16_without_bom(data) {
        return found;
    }

    // 2. 严格 UTF-8（纯 ASCII 也会走到这里）
    if let Ok(text) = std::str::from_utf8(data) {
        return (text.to_owned(), SourceEncoding::text(UTF_8, false, false));
    }

    // 3. 统计式检测（覆盖 GBK/Big5/Shift_JIS/EUC-KR/windows-125x/ISO-8859-x 等）
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(data, true);
    let mut guess = detector.guess(None, Utf8Detection::Allow);

    // 3.1 汉字被误判成单字节西文编码时，优先按 GBK 处理
    if guess.is_single_byte() && !GBK.decode(data).2 {
        guess = GBK;
    }

    // 4. 用猜测的编码解码；出现非法字节时依次退到 GB18030、宽松解码
    let (text, _, had_errors) = guess.decode(data);
    if !had_errors {
        return (text.into_owned(), SourceEncoding::text(guess, false, false));
    }

    let (text, _, had_errors) = GB18030.decode(data);
    if !had_errors {
        return (
            text.into_owned(),
            SourceEncoding::text(GB18030, false, false),
        );
    }

    let (text, _, _) = guess.decode(data);
    (text.into_owned(), SourceEncoding::text(guess, false, true))
}

fn decode_bom(data: &[u8], encoding: &'static Encoding) -> (String, SourceEncoding) {
    let (text, _, had_errors) = encoding.decode(data);
    (
        text.into_owned(),
        SourceEncoding::text(encoding, true, had_errors),
    )
}

/// 校验并解码真正的 UTF-16：长度必须为偶数、能完整解码，且能证明是 UTF-16
fn decode_real_utf16(data: &[u8], encoding: &'static Encoding) -> Option<(String, SourceEncoding)> {
    // 长度不是偶数 → 不可能是 UTF-16
    if !data.len().is_multiple_of(2) {
        return None;
    }

    // 地图这类文本含大量 ASCII，真 UTF-16 一定会有 NUL 字节；
    // 一个 NUL 都没有，基本可以断定这 2 字节只是伪 BOM
    if !data.contains(&0) {
        return None;
    }

    let (text, _, had_errors) = encoding.decode(data);
    if had_errors {
        return None;
    }

    Some((
        text.into_owned(),
        SourceEncoding::text(encoding, true, false),
    ))
}

fn decode_utf32(data: &[u8], little_endian: bool) -> (String, SourceEncoding) {
    let mut text = String::with_capacity(data.len() / 4);
    for raw in data.as_chunks::<4>().0 {
        let value = if little_endian {
            u32::from_le_bytes(*raw)
        } else {
            u32::from_be_bytes(*raw)
        };
        text.push(char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER));
    }

    (text, SourceEncoding::Utf32 { little_endian })
}

/// 无 BOM 的 UTF-16：以 ASCII 为主的文本会有一半字节是 0
fn decode_utf16_without_bom(data: &[u8]) -> Option<(String, SourceEncoding)> {
    if data.len() < 4 || !data.len().is_multiple_of(2) {
        return None;
    }

    let sample = &data[..data.len().min(4096)];
    let pairs = sample.len() / 2;
    let mut zeros_at_even = 0usize;
    let mut zeros_at_odd = 0usize;
    for (index, byte) in sample.iter().enumerate() {
        if *byte == 0 {
            if index.is_multiple_of(2) {
                zeros_at_even += 1;
            } else {
                zeros_at_odd += 1;
            }
        }
    }

    // UTF-16LE 的 ASCII 字符高位字节落在奇数位，UTF-16BE 落在偶数位
    let encoding = if zeros_at_odd * 5 >= pairs * 2 && zeros_at_odd > zeros_at_even * 4 {
        UTF_16LE
    } else if zeros_at_even * 5 >= pairs * 2 && zeros_at_even > zeros_at_odd * 4 {
        UTF_16BE
    } else {
        return None;
    };

    let (text, _, had_errors) = encoding.decode(data);
    if had_errors {
        return None;
    }

    Some((
        text.into_owned(),
        SourceEncoding::text(encoding, false, false),
    ))
}

/// 去掉开头和结尾多余的 `[`（只看第一个/最后一个非空白字符，其余内容与空白保持原样）
pub fn strip_stray_brackets(text: &mut String) -> StrippedBrackets {
    let leading = strip_leading_bracket(text);
    let trailing = strip_trailing_bracket(text);
    StrippedBrackets { leading, trailing }
}

/// 第一个非空白字符若是 `[`，删除该字符
pub fn strip_leading_bracket(text: &mut String) -> bool {
    let Some((index, ch)) = text.char_indices().find(|(_, c)| !c.is_whitespace()) else {
        return false;
    };

    if ch != '[' {
        return false;
    }

    text.replace_range(index..index + 1, "");
    true
}

/// 最后一个非空白字符若是 `[`，删除该字符
pub fn strip_trailing_bracket(text: &mut String) -> bool {
    let Some((index, ch)) = text.char_indices().rev().find(|(_, c)| !c.is_whitespace()) else {
        return false;
    };

    if ch != '[' {
        return false;
    }

    text.replace_range(index..index + 1, "");
    true
}

/// 编码为 GBK，返回字节与被转义（无法映射）的字符数
pub fn encode_gbk(text: &str) -> (Vec<u8>, usize) {
    let (bytes, _, had_errors) = GBK.encode(text);
    let unmappable = if had_errors {
        count_unmappable(text)
    } else {
        0
    };
    (bytes.into_owned(), unmappable)
}

fn count_unmappable(text: &str) -> usize {
    let mut buffer = [0u8; 4];
    text.chars()
        .filter(|c| GBK.encode(c.encode_utf8(&mut buffer)).2)
        .count()
}

/// 计算输出路径：默认为 `xxx_gbk.xxx`
pub fn output_path(input: &Path, overwrite: bool) -> PathBuf {
    if overwrite {
        return input.to_path_buf();
    }

    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_owned());

    let name = match input.extension() {
        Some(ext) => format!("{stem}_gbk.{}", ext.to_string_lossy()),
        None => format!("{stem}_gbk"),
    };

    input.with_file_name(name)
}

pub fn human_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let value = bytes as f64;
    if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::{BIG5, SHIFT_JIS, WINDOWS_1252};

    fn encode_with(encoding: &'static Encoding, text: &str) -> Vec<u8> {
        encoding.encode(text).0.into_owned()
    }

    #[test]
    fn decodes_utf8_and_strips_bracket() {
        let Decoded {
            mut text, encoding, ..
        } = decode("[Basic]\nName=测试[\n".as_bytes());
        assert_eq!(encoding.label(), "UTF-8");
        assert!(strip_trailing_bracket(&mut text));
        // 只删除最后一个非空白字符 `[`，行尾换行保留
        assert_eq!(text, "[Basic]\nName=测试\n");
    }

    #[test]
    fn strips_only_last_non_whitespace() {
        let mut text = "abc\n[   \n  ".to_owned();
        assert!(strip_trailing_bracket(&mut text));
        assert_eq!(text, "abc\n   \n  ");
    }

    #[test]
    fn strips_leading_bracket() {
        let mut text = "  \r\n[Basic]\r\nName=Test".to_owned();
        assert!(strip_leading_bracket(&mut text));
        assert_eq!(text, "  \r\nBasic]\r\nName=Test");

        // 第一个非空白字符不是 `[` 时不动
        let mut text = "a[b".to_owned();
        assert!(!strip_leading_bracket(&mut text));
        assert_eq!(text, "a[b");
    }

    #[test]
    fn strips_both_ends() {
        let mut text = "[\r\nopen\r\n]\r\n[".to_owned();
        let stripped = strip_stray_brackets(&mut text);
        assert_eq!(
            stripped,
            StrippedBrackets {
                leading: true,
                trailing: true
            }
        );
        assert_eq!(stripped.label(), "已移除首尾 [");
        assert_eq!(text, "\r\nopen\r\n]\r\n");

        // 单个 `[` 只算开头
        let mut text = "[".to_owned();
        let stripped = strip_stray_brackets(&mut text);
        assert!(stripped.leading);
        assert!(!stripped.trailing);
        assert_eq!(text, "");
    }

    #[test]
    fn keeps_text_without_bracket() {
        let mut text = "abc[".to_owned();
        assert!(strip_trailing_bracket(&mut text));
        assert_eq!(text, "abc");

        let mut text = "abc".to_owned();
        assert!(!strip_trailing_bracket(&mut text));
        assert_eq!(text, "abc");
    }

    #[test]
    fn decodes_gbk_text() {
        let bytes = encode_with(GBK, "[Basic]\r\nName=红警2 地图\r\n");
        let Decoded { text, encoding, .. } = decode(&bytes);
        assert_eq!(text, "[Basic]\r\nName=红警2 地图\r\n");
        assert_eq!(encoding.label(), "GBK");
        assert!(encoding.already_gbk());
    }

    #[test]
    fn decodes_gb18030_four_byte() {
        let text = "生僻字：\u{20000}\u{20001}";
        let bytes = encode_with(GB18030, text);
        let Decoded {
            text: decoded,
            encoding,
            ..
        } = decode(&bytes);
        assert_eq!(decoded, text);
        assert!(!encoding.is_lossy());
    }

    #[test]
    fn decodes_big5_text() {
        let text = "紅警二地圖編輯器：這是一張傳統中文的地圖檔案，內容包含地形與觸發器設定。";
        let bytes = encode_with(BIG5, text);
        let Decoded {
            text: decoded,
            encoding,
            ..
        } = decode(&bytes);
        assert_eq!(decoded, text, "识别结果：{}", encoding.label());
    }

    #[test]
    fn decodes_shift_jis_text() {
        let text = "レッドアラート2のマップファイルです。地形とトリガーが含まれています。";
        let bytes = encode_with(SHIFT_JIS, text);
        let Decoded {
            text: decoded,
            encoding,
            ..
        } = decode(&bytes);
        assert_eq!(decoded, text, "识别结果：{}", encoding.label());
    }

    #[test]
    fn decodes_windows_1252_text() {
        let text = "Café, naïve, résumé, Größe — ¿qué tal? Ça va très bien.";
        let bytes = encode_with(WINDOWS_1252, text);
        let Decoded {
            text: decoded,
            encoding,
            ..
        } = decode(&bytes);
        assert_eq!(decoded, text, "识别结果：{}", encoding.label());
    }

    #[test]
    fn decodes_utf8_with_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("测试".as_bytes());
        let Decoded { text, encoding, .. } = decode(&bytes);
        assert_eq!(text, "测试");
        assert_eq!(encoding.label(), "UTF-8 BOM");
    }

    #[test]
    fn decodes_utf16le_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "[Basic]\r\nName=测试".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let Decoded { text, encoding, .. } = decode(&bytes);
        assert_eq!(text, "[Basic]\r\nName=测试");
        assert_eq!(encoding.label(), "UTF-16LE BOM");
    }

    #[test]
    fn decodes_utf16be_without_bom() {
        let source = "[Basic]\r\nName=Test12345\r\n";
        let mut bytes = Vec::new();
        for unit in source.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        let Decoded { text, encoding, .. } = decode(&bytes);
        assert_eq!(text, source);
        assert_eq!(encoding.label(), "UTF-16BE");
    }

    #[test]
    fn decodes_utf32le_with_bom() {
        let source = "[Basic]\r\n";
        let mut bytes = vec![0xFF, 0xFE, 0x00, 0x00];
        for ch in source.chars() {
            bytes.extend_from_slice(&(ch as u32).to_le_bytes());
        }
        let Decoded { text, encoding, .. } = decode(&bytes);
        assert_eq!(text, source);
        assert_eq!(encoding.label(), "UTF-32LE");
    }

    #[test]
    fn gbk_roundtrip_is_stable() {
        let source = "[Header]\r\nName=测试地图\r\n[";
        let (bytes, unmappable) = encode_gbk(source);
        assert_eq!(unmappable, 0);
        let Decoded { text, .. } = decode(&bytes);
        assert_eq!(text, source);
    }

    #[test]
    fn output_name_gets_suffix() {
        let path = output_path(Path::new("H:/maps/a.YRM"), false);
        assert_eq!(path, PathBuf::from("H:/maps/a_gbk.YRM"));
        let path = output_path(Path::new("H:/maps/a.YRM"), true);
        assert_eq!(path, PathBuf::from("H:/maps/a.YRM"));
    }

    #[test]
    fn counts_unmappable_characters() {
        let (_, unmappable) = encode_gbk("地图 \u{1F600}");
        assert_eq!(unmappable, 1);
    }

    #[test]
    fn ignores_fake_utf16_bom() {
        // 真实遇到的情况：文件以 FF FE 开头，但正文其实是纯 ASCII 文本
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(b"[Basic]\r\nName=normandy d-day survival\r\n[\r\n");

        let Decoded {
            text,
            encoding,
            ignored_prefix,
        } = decode(&bytes);

        assert!(ignored_prefix);
        assert_eq!(text, "[Basic]\r\nName=normandy d-day survival\r\n[\r\n");
        assert_eq!(encoding.label(), "UTF-8");
        assert!(!encoding.is_lossy());
    }

    #[test]
    fn keeps_real_utf16_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "[Basic]\r\n名=地图".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }

        let Decoded {
            text,
            encoding,
            ignored_prefix,
        } = decode(&bytes);

        assert!(!ignored_prefix);
        assert_eq!(text, "[Basic]\r\n名=地图");
        assert_eq!(encoding.label(), "UTF-16LE BOM");
    }

    #[test]
    fn converts_file_on_disk() {
        let dir = std::env::temp_dir().join("ra2_map_decoder_test");
        std::fs::create_dir_all(&dir).unwrap();

        let input = dir.join("sample.map");
        std::fs::write(&input, "[Basic]\r\nName=测试地图[".as_bytes()).unwrap();

        let report = convert_file(&input, &ConvertOptions::default()).unwrap();
        assert_eq!(
            report.stripped_brackets,
            StrippedBrackets {
                leading: true,
                trailing: true
            }
        );
        assert_eq!(report.encoding.label(), "UTF-8");
        assert_eq!(report.unmappable, 0);

        let written = std::fs::read(&report.output).unwrap();
        let expected = GBK.encode("Basic]\r\nName=测试地图").0.into_owned();
        assert_eq!(written, expected);

        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&report.output);
    }
}
