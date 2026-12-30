//! Baseline `Utf8ToUtf16` from `oxc` commit `d791631d40` (`Vec<Translation>`).

pub mod converter;
pub mod translation;

pub use converter::Utf8ToUtf16Converter;
use translation::{Translation, build_translations, first_non_ascii};

pub struct Utf8ToUtf16 {
    translations: Vec<Translation>,
    first_non_ascii_offset: u32,
    last_non_ascii_char_end_offset: u32,
}

impl Utf8ToUtf16 {
    pub fn new(source_text: &str) -> Self {
        let mut translations = Vec::with_capacity(16);
        translations.push(Translation { utf8_offset: 0, utf16_difference: 0 });
        build_translations(source_text, &mut translations, 0);

        let (first_non_ascii_offset, last_non_ascii_char_end_offset) = if translations.len() == 1 {
            translations.clear();
            #[expect(clippy::cast_possible_truncation)]
            let source_len = source_text.len() as u32;
            (source_len, 0)
        } else {
            let first_non_ascii_offset = first_non_ascii(source_text, translations[1].utf8_offset);
            let last_non_ascii_char_end_offset = translations.last().unwrap().utf8_offset;
            (first_non_ascii_offset, last_non_ascii_char_end_offset)
        };

        Self { translations, first_non_ascii_offset, last_non_ascii_char_end_offset }
    }

    pub fn new_with_offset(source_text: &str, offset: u32) -> Self {
        let mut translations = Vec::with_capacity(16);
        translations.push(Translation { utf8_offset: 0, utf16_difference: 0 });
        translations.push(Translation { utf8_offset: offset, utf16_difference: offset });
        build_translations(source_text, &mut translations, offset);

        let first_non_ascii_offset = match translations.get(2) {
            Some(translation) => first_non_ascii(source_text, translation.utf8_offset - offset),
            None => {
                #[expect(clippy::cast_possible_truncation)]
                let len = source_text.len() as u32;
                len
            }
        };
        let last_non_ascii_char_end_offset = translations.last().unwrap().utf8_offset - offset;

        Self { translations, first_non_ascii_offset, last_non_ascii_char_end_offset }
    }

    #[inline]
    pub fn non_ascii_offsets(&self) -> (u32, u32) {
        (self.first_non_ascii_offset, self.last_non_ascii_char_end_offset)
    }

    #[inline]
    pub fn converter(&self) -> Option<Utf8ToUtf16Converter<'_>> {
        if self.translations.is_empty() {
            None
        } else {
            Some(unsafe { Utf8ToUtf16Converter::new(&self.translations) })
        }
    }

    /// Stateless random-access UTF-8 -> UTF-16 lookup via binary search on `Vec<Translation>`.
    #[inline]
    pub fn utf16_offset(&self, utf8_offset: u32) -> u32 {
        if self.translations.is_empty() {
            return utf8_offset;
        }
        let next_index = self
            .translations
            .partition_point(|translation| utf8_offset >= translation.utf8_offset);
        let translation = unsafe { self.translations.get_unchecked(next_index - 1) };
        utf8_offset - translation.utf16_difference
    }

    /// Stateless random-access UTF-16 -> UTF-8 reverse lookup.
    #[inline]
    pub fn utf8_offset(&self, utf16_offset: u32) -> u32 {
        if self.translations.is_empty() {
            return utf16_offset;
        }
        let next_index = self.translations.partition_point(|translation| {
            utf16_offset >= translation.utf8_offset - translation.utf16_difference
        });
        let translation = unsafe { self.translations.get_unchecked(next_index - 1) };
        utf16_offset + translation.utf16_difference
    }

    pub fn entry_count(&self) -> usize {
        self.translations.len()
    }

    pub fn capacity(&self) -> usize {
        self.translations.capacity()
    }
}
