//! protobuf の最小実装。Play の要求と応答に必要な型だけを扱う。

pub const WIRE_VARINT: u8 = 0;
pub const WIRE_FIXED64: u8 = 1;
pub const WIRE_LENGTH: u8 = 2;
pub const WIRE_FIXED32: u8 = 5;

#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    pub fn done(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// 次のフィールド番号と型を読む。壊れていれば None。
    pub fn next_tag(&mut self) -> Option<(u32, u8)> {
        let key = self.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        if field == 0 {
            return None;
        }
        Some((field, wire))
    }

    pub fn varint(&mut self) -> Option<u64> {
        let mut shift = 0;
        let mut value = 0u64;
        loop {
            let byte = *self.data.get(self.pos)?;
            self.pos += 1;
            value |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
            if shift >= 64 {
                return None;
            }
        }
    }

    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.varint()? as usize;
        let start = self.pos;
        let end = start.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        self.pos = end;
        Some(&self.data[start..end])
    }

    pub fn skip(&mut self, wire: u8) -> Option<()> {
        match wire {
            WIRE_VARINT => self.varint().map(|_| ()),
            WIRE_FIXED64 => {
                self.pos = self.pos.checked_add(8)?;
                Some(())
            }
            WIRE_LENGTH => self.bytes().map(|_| ()),
            WIRE_FIXED32 => {
                self.pos = self.pos.checked_add(4)?;
                Some(())
            }
            _ => None,
        }
    }

    /// 長さ区切りの中身を取り出す。
    pub fn sub(&mut self) -> Option<Reader<'a>> {
        let raw = self.bytes()?;
        Some(Reader::new(raw))
    }

    /// 生バイトを固定長で読む。fixed64 の復号に使う。
    pub fn take_raw(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }
}
