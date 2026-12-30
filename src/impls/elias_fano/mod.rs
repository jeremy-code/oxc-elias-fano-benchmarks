//! `dev/elias-fano` `Utf8ToUtf16` from `jeremy-code/oxc` commit `4ef0c624cb20`.

pub mod bit_vec;
pub mod converter;
pub mod elias_fano;
pub mod non_ascii_index;

pub use converter::Utf8ToUtf16Converter;
pub use non_ascii_index::NonAsciiIndex;

pub struct Utf8ToUtf16 {
    index: NonAsciiIndex,
}

impl Utf8ToUtf16 {
    #[inline]
    pub fn new(source_text: &str) -> Self {
        Self { index: NonAsciiIndex::build(source_text, 0) }
    }

    #[inline]
    pub fn new_with_offset(source_text: &str, offset: u32) -> Self {
        Self { index: NonAsciiIndex::build(source_text, offset) }
    }

    #[inline]
    pub fn non_ascii_offsets(&self) -> (u32, u32) {
        self.index.non_ascii_offsets()
    }

    #[inline]
    pub fn converter(&self) -> Option<Utf8ToUtf16Converter<'_>> {
        if self.index.is_ascii_only() {
            None
        } else {
            Some(Utf8ToUtf16Converter::new(&self.index))
        }
    }

    #[inline]
    pub fn utf16_offset(&self, utf8_offset: u32) -> u32 {
        self.index.utf16_offset(utf8_offset)
    }

    #[inline]
    pub fn utf8_offset(&self, utf16_offset: u32) -> u32 {
        self.index.utf8_offset(utf16_offset)
    }
}
