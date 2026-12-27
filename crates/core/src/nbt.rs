//! Reads NBT, which is Minecraft's own data format, and changes single values in
//! it. A change leaves every other byte as it was, so nothing is lost that this
//! doesn't know about.

use std::{
    borrow::Cow,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};

use crate::Result;

/// Far more than a real `level.dat` has.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const BYTE: u8 = 1;
const INT: u8 = 3;
const FLOAT: u8 = 5;
const TEXT: u8 = 8;
const LIST: u8 = 9;
const COMPOUND: u8 = 10;

#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    /// Also how yes and no are written.
    Byte(i8),
    Number(i64),
    Text(String),
    List(Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    Fraction(f64),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    Bytes(Vec<u8>),
}

impl Nbt {
    /// Reads a gzipped file, such as a world's `level.dat`. Returns nothing if it
    /// isn't there or is damaged.
    pub fn read(file: &Path) -> Option<Self> {
        Self::parse(&unzipped(file)?)
    }

    /// Returns nothing if the data is damaged.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut reader = Reader(data);
        let kind = reader.byte()?;
        reader.text()?;
        reader.value(kind, 0)
    }

    /// Only these parts from the top of the data, or from the `Level` in it, where
    /// older chunks have them. Much faster than reading everything.
    pub fn parse_parts(data: &[u8], wanted: &[&str]) -> Option<Self> {
        let mut reader = Reader(data);
        if reader.byte()? != COMPOUND {
            return None;
        }
        reader.text()?;
        let mut found = Vec::new();
        reader.parts(wanted, &mut found, 0)?;
        Some(Self::Compound(found))
    }

    pub fn get(&self, name: &str) -> Option<&Self> {
        let Self::Compound(all) = self else {
            return None;
        };
        all.iter().find(|(n, _)| n == name).map(|(_, value)| value)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The name of this block state. Minecraft 26.4 writes only the name when that
    /// says it all, and calls it `id` otherwise. In a list with both kinds, a name
    /// on its own is in a compound under no name.
    pub fn block_name(&self) -> Option<&str> {
        match self {
            Self::Text(name) => Some(name),
            state => ["Name", "id", ""].iter().find_map(|key| state.text(key)),
        }
    }

    pub fn number(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Self::Byte(n) => Some((*n).into()),
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_true(&self, name: &str) -> bool {
        self.number(name).is_some_and(|n| n != 0)
    }
}

/// What is in a gzipped file. Returns nothing if it isn't there or is damaged.
pub fn unzipped(file: &Path) -> Option<Vec<u8>> {
    unzip(File::open(file).ok()?)
}

pub fn unzip(zipped: impl Read) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let unzipped = GzDecoder::new(zipped);
    unzipped.take(MAX_FILE_BYTES).read_to_end(&mut data).ok()?;
    Some(data)
}

/// Writes a gzipped file.
pub fn write_zipped(file: &Path, data: &[u8]) -> Result<()> {
    let mut zip = GzEncoder::new(Vec::new(), Compression::default());
    zip.write_all(data)?;
    Ok(fs::write(file, zip.finish()?)?)
}

/// A value as it is in the data, to put in a compound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    kind: u8,
    value: Vec<u8>,
}

impl Raw {
    pub fn yes_or_no(value: bool) -> Self {
        Self {
            kind: BYTE,
            value: vec![value.into()],
        }
    }

    pub fn byte(value: u8) -> Self {
        Self {
            kind: BYTE,
            value: vec![value],
        }
    }

    pub fn int(value: i32) -> Self {
        Self {
            kind: INT,
            value: value.to_be_bytes().to_vec(),
        }
    }

    /// Only for texts of less than 64 kB.
    pub fn text(value: &str) -> Self {
        Self {
            kind: TEXT,
            value: name_bytes(value),
        }
    }

    pub fn float(value: f32) -> Self {
        Self {
            kind: FLOAT,
            value: value.to_be_bytes().to_vec(),
        }
    }

    pub fn text_list(texts: &[&str]) -> Self {
        let mut value = vec![TEXT];
        value.extend((texts.len() as u32).to_be_bytes());
        value.extend(texts.iter().flat_map(|text| name_bytes(text)));
        Self { kind: LIST, value }
    }

    pub fn compound(parts: &[(&str, Raw)]) -> Self {
        let mut value = Vec::new();
        for (name, part) in parts {
            value.push(part.kind);
            value.extend(name_bytes(name));
            value.extend(&part.value);
        }
        value.push(0);
        Self {
            kind: COMPOUND,
            value,
        }
    }

    /// The data of a file with these things in it.
    pub fn file(parts: &[(&str, Raw)]) -> Vec<u8> {
        [&[COMPOUND, 0, 0][..], &Self::compound(parts).value].concat()
    }

    pub fn is_byte(&self) -> bool {
        self.kind == BYTE
    }

    pub fn is_text(&self) -> bool {
        self.kind == TEXT
    }

    pub fn is_int(&self) -> bool {
        self.kind == INT
    }
}

/// The value at a path in a file, such as `["Data", "Player"]`. Returns nothing if
/// it isn't there or the data is damaged.
pub fn raw(data: &[u8], path: &[&str]) -> Option<Raw> {
    let mut inside = &data[top(data)?..];
    let (last, parents) = path.split_last()?;
    for name in parents {
        let place = find(inside, name)??;
        if place.kind != COMPOUND {
            return None;
        }
        inside = &inside[place.value..place.end];
    }
    let place = find(inside, last)??;
    Some(Raw {
        kind: place.kind,
        value: inside[place.value..place.end].to_vec(),
    })
}

/// A copy of a file with another value at this path, or without it. Returns
/// nothing if what the value should be in isn't there, or the data is damaged.
pub fn put(data: &[u8], path: &[&str], to: Option<&Raw>) -> Option<Vec<u8>> {
    let (start, inside) = data.split_at(top(data)?);
    Some([start, &put_inside(inside, path, to)?].concat())
}

/// Like [`put`], for one of the compounds from [`list_items`].
pub fn put_inside(compound: &[u8], path: &[&str], to: Option<&Raw>) -> Option<Vec<u8>> {
    let (name, deeper) = path.split_first()?;
    let place = find(compound, name)?;
    if !deeper.is_empty() {
        let place = place.filter(|p| p.kind == COMPOUND)?;
        let inside = put_inside(&compound[place.value..place.end], deeper, to)?;
        return Some(
            [
                &compound[..place.value],
                &inside[..],
                &compound[place.end..],
            ]
            .concat(),
        );
    }
    let tag = to.map(|raw| [&[raw.kind][..], &name_bytes(name), &raw.value].concat());
    // Something new comes first, because the order means nothing.
    let (start, end) = place.map_or((0, 0), |p| (p.start, p.end));
    let tag = tag.unwrap_or_default();
    Some([&compound[..start], &tag[..], &compound[end..]].concat())
}

/// Where a compound has a value: the whole of it with its name, and the value.
struct Place {
    kind: u8,
    start: usize,
    value: usize,
    end: usize,
}

/// Where the contents of a file begin.
fn top(data: &[u8]) -> Option<usize> {
    let mut reader = Reader(data);
    if reader.byte()? != COMPOUND {
        return None;
    }
    reader.text()?;
    Some(data.len() - reader.0.len())
}

/// Returns nothing if the data is damaged, and nothing inside that if there is no
/// such value.
fn find(compound: &[u8], wanted: &str) -> Option<Option<Place>> {
    let mut reader = Reader(compound);
    let at = |reader: &Reader| compound.len() - reader.0.len();
    let mut found = None;
    loop {
        let start = at(&reader);
        let kind = reader.byte()?;
        if kind == 0 {
            return Some(found);
        }
        let name = reader.text()?;
        let value = at(&reader);
        reader.skip(kind, 1)?;
        if name == wanted {
            found = Some(Place {
                kind,
                start,
                value,
                end: at(&reader),
            });
        }
    }
}

/// Java writes texts in its own way: a zero in two bytes, and an emoji in two
/// parts of three bytes.
fn encode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\0' => bytes.extend([0xC0, 0x80]),
            '\u{10000}'.. => {
                for half in c.encode_utf16(&mut [0; 2]) {
                    let half = *half;
                    bytes.extend([
                        0xE0 | (half >> 12) as u8,
                        0x80 | (half >> 6 & 0x3F) as u8,
                        0x80 | (half & 0x3F) as u8,
                    ]);
                }
            }
            _ => bytes.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    bytes
}

fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = str::from_utf8(bytes) {
        return text.into();
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let [first, after @ ..] = rest {
        let part = |b: &u8| u16::from(b & 0x3F);
        let (unit, left) = match (first, after) {
            (0xC0..=0xDF, [b, left @ ..]) => (u16::from(first & 0x1F) << 6 | part(b), left),
            (0xE0..=0xEF, [b, c, left @ ..]) => {
                (u16::from(first & 0x0F) << 12 | part(b) << 6 | part(c), left)
            }
            (0..=0x7F, left) => ((*first).into(), left),
            (_, left) => (0xFFFD, left),
        };
        units.push(unit);
        rest = left;
    }
    String::from_utf16_lossy(&units).into()
}

/// A text with its length in front.
fn name_bytes(text: &str) -> Vec<u8> {
    let bytes = encode(text);
    [&(bytes.len() as u16).to_be_bytes()[..], &bytes].concat()
}

/// The things in a list at the top of a file, each also as it is in the file, so
/// that it can be put in another one. Returns nothing if there is no such list or
/// the data is damaged.
pub fn list_items<'a>(data: &'a [u8], name: &str) -> Option<Vec<(Nbt, &'a [u8])>> {
    let mut reader = Reader(data);
    if reader.byte()? != COMPOUND {
        return None;
    }
    reader.text()?;
    loop {
        let kind = reader.byte()?;
        if kind == 0 {
            return None;
        }
        if reader.text()? != name || kind != LIST {
            reader.value(kind, 1)?;
            continue;
        }
        let kind = reader.byte()?;
        let count = reader.number(4)?;
        let mut all = Vec::new();
        for _ in 0..count {
            let start = reader.0;
            let item = reader.value(kind, 2)?;
            all.push((item, &start[..start.len() - reader.0.len()]));
        }
        return Some(all);
    }
}

/// A file with nothing but a list of these compounds, from [`list_items`].
pub fn write_list(name: &str, compounds: &[&[u8]]) -> Vec<u8> {
    let mut data = vec![COMPOUND, 0, 0, LIST];
    data.extend((name.len() as u16).to_be_bytes());
    data.extend(name.as_bytes());
    data.push(COMPOUND);
    data.extend((compounds.len() as u32).to_be_bytes());
    data.extend(compounds.concat());
    data.push(0);
    data
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }

    /// A whole number of this many bytes, the largest part first.
    fn number(&mut self, size: usize) -> Option<i64> {
        let (first, rest) = self.bytes(size)?.split_first()?;
        let first = i64::from(*first as i8);
        Some(rest.iter().fold(first, |n, b| (n << 8) | i64::from(*b)))
    }

    fn text(&mut self) -> Option<String> {
        let length = self.bytes(2)?;
        let length = u16::from_be_bytes([length[0], length[1]]);
        let bytes = self.bytes(length.into())?;
        Some(decode(bytes).into_owned())
    }

    fn array(&mut self, size: usize) -> Option<&'a [u8]> {
        let count = usize::try_from(self.number(4)?).ok()?;
        self.bytes(count.checked_mul(size)?)
    }

    fn parts(
        &mut self,
        wanted: &[&str],
        found: &mut Vec<(String, Nbt)>,
        depth: usize,
    ) -> Option<()> {
        loop {
            let kind = self.byte()?;
            if kind == 0 {
                return Some(());
            }
            let name = self.text()?;
            if wanted.contains(&name.as_str()) {
                found.push((name, self.value(kind, depth + 1)?));
            } else if name == "Level" && kind == COMPOUND && depth == 0 {
                self.parts(wanted, found, depth + 1)?;
            } else {
                self.skip(kind, depth + 1)?;
            }
        }
    }

    /// Goes past one value.
    fn skip(&mut self, kind: u8, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        match kind {
            1..=4 => drop(self.bytes(1 << (kind - 1))?),
            5 => drop(self.bytes(4)?),
            6 => drop(self.bytes(8)?),
            7 => drop(self.array(1)?),
            TEXT => {
                let length = self.bytes(2)?;
                self.bytes(u16::from_be_bytes([length[0], length[1]]).into())?;
            }
            LIST => {
                let kind = self.byte()?;
                for _ in 0..self.number(4)? {
                    self.skip(kind, depth + 1)?;
                }
            }
            COMPOUND => loop {
                let kind = self.byte()?;
                if kind == 0 {
                    break;
                }
                self.skip(TEXT, depth)?;
                self.skip(kind, depth + 1)?;
            },
            11 => drop(self.array(4)?),
            12 => drop(self.array(8)?),
            _ => return None,
        }
        Some(())
    }

    fn value(&mut self, kind: u8, depth: usize) -> Option<Nbt> {
        if depth > MAX_DEPTH {
            return None;
        }
        Some(match kind {
            1 => Nbt::Byte(self.byte()? as i8),
            2..=4 => Nbt::Number(self.number(1 << (kind - 1))?),
            5 => Nbt::Fraction(f32::from_be_bytes(self.bytes(4)?.try_into().ok()?).into()),
            6 => Nbt::Fraction(f64::from_be_bytes(self.bytes(8)?.try_into().ok()?)),
            7 => Nbt::Bytes(self.array(1)?.to_vec()),
            TEXT => Nbt::Text(self.text()?),
            LIST => {
                let kind = self.byte()?;
                let count = self.number(4)?;
                let mut all = Vec::new();
                for _ in 0..count {
                    all.push(self.value(kind, depth + 1)?);
                }
                Nbt::List(all)
            }
            COMPOUND => {
                let mut all = Vec::new();
                loop {
                    let kind = self.byte()?;
                    if kind == 0 {
                        break Nbt::Compound(all);
                    }
                    all.push((self.text()?, self.value(kind, depth + 1)?));
                }
            }
            11 => {
                let numbers = self.array(4)?.as_chunks().0.iter();
                Nbt::Ints(numbers.map(|n| i32::from_be_bytes(*n)).collect())
            }
            12 => {
                let numbers = self.array(8)?.as_chunks().0.iter();
                Nbt::Longs(numbers.map(|n| i64::from_be_bytes(*n)).collect())
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn named(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
        [&[kind][..], &text(name), value].concat()
    }

    pub fn text(value: &str) -> Vec<u8> {
        [&(value.len() as u16).to_be_bytes(), value.as_bytes()].concat()
    }

    fn sample() -> Vec<u8> {
        let inside = [
            named(12, "Longs", &[&[0, 0, 0, 2][..], &[7; 16]].concat()),
            named(7, "Bytes", &[0, 0, 0, 3, 1, 2, 3]),
            named(11, "Ints", &[0, 0, 0, 1, 1, 2, 3, 4]),
            named(6, "Double", &[1; 8]),
            named(5, "Float", &[1; 4]),
            named(9, "Empty", &[0; 5]),
            named(2, "Short", &(-2_i16).to_be_bytes()),
            named(1, "Yes", &[1]),
            named(1, "No", &[0]),
            named(8, "Name", &text("Café")),
            vec![0],
        ];
        named(10, "", &inside.concat())
    }

    #[test]
    fn reads_every_kind() {
        let data = Nbt::parse(&sample()).unwrap();
        assert_eq!(data.get("Short"), Some(&Nbt::Number(-2)));
        assert_eq!(data.get("Empty"), Some(&Nbt::List(Vec::new())));
        assert_eq!(data.text("Name"), Some("Café"));
        assert_eq!(data.text("Short"), None);
        assert!(data.is_true("Yes") && !data.is_true("No") && !data.is_true("Gone"));
    }

    #[test]
    fn puts_things_from_one_list_in_another() {
        let entry = |ip| [named(8, "ip", &text(ip)), named(5, "odd", &[1; 4]), vec![0]].concat();
        let (a, b) = (entry("a"), entry("b"));
        let data = write_list("servers", &[&a, &b]);
        let items = list_items(&data, "servers").unwrap();
        assert_eq!(items[1].0.text("ip"), Some("b"));
        assert_eq!((items[0].1, items[1].1), (&a[..], &b[..]));
        assert!(Nbt::parse(&data).is_some());
        assert!(list_items(&data, "other").is_none());
        for end in 0..data.len() - 1 {
            assert!(list_items(&data[..end], "servers").is_none(), "{end}");
        }
    }

    #[test]
    fn changes_one_value_and_nothing_else() {
        let data = named(10, "", &[named(10, "In", &sample()[3..]), vec![0]].concat());
        assert_eq!(raw(&data, &["In", "Yes"]), Some(Raw::yes_or_no(true)));
        assert_eq!(raw(&data, &["In", "Gone"]), None);

        let there = put(&data, &["In", "Name"], Some(&Raw::text("Zoë 🎮\0"))).unwrap();
        let read = Nbt::parse(&there).unwrap();
        assert_eq!(read.get("In").unwrap().text("Name"), Some("Zoë 🎮\0"));
        // Changing it back gives the very same file.
        let back = put(&there, &["In", "Name"], Some(&Raw::text("Café")));
        assert_eq!(back.unwrap(), data);

        let more = put(&data, &["In", "New"], Some(&Raw::int(-5))).unwrap();
        let read = Nbt::parse(&more).unwrap();
        assert_eq!(read.get("In").unwrap().number("New"), Some(-5));
        assert_eq!(put(&more, &["In", "New"], None).unwrap(), data);
        assert_eq!(put(&data, &["Gone", "New"], Some(&Raw::int(1))), None);
        assert_eq!(put(&data[..data.len() - 1], &["In"], None), None);
    }

    #[test]
    fn finds_parts_of_a_chunk() {
        let level = [
            named(4, "Time", &7_i64.to_be_bytes()),
            named(1, "No", &[1]),
            vec![0],
        ];
        let data = [
            named(10, "Level", &level.concat()),
            named(1, "Top", &[1]),
            vec![0],
        ];
        let data = named(10, "", &data.concat());
        let parts = Nbt::parse_parts(&data, &["Time", "Top"]).unwrap();
        assert_eq!(parts.number("Time"), Some(7));
        assert!(parts.is_true("Top") && parts.get("No").is_none());
        for end in 0..data.len() {
            assert_eq!(Nbt::parse_parts(&data[..end], &["Time"]), None, "{end}");
        }
    }

    #[test]
    fn survives_damaged_data() {
        let whole = sample();
        for end in 0..whole.len() {
            assert_eq!(Nbt::parse(&whole[..end]), None, "{end}");
        }
        let deep = [&[9, 0, 0][..], &[9, 0, 0, 0, 1].repeat(1000)].concat();
        assert_eq!(Nbt::parse(&deep), None);
        // A list that says it has two billion things in it.
        assert_eq!(Nbt::parse(&[9, 0, 0, 1, 127, 255, 255, 255]), None);
    }
}
