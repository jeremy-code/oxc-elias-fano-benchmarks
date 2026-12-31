//! Verbatim `oxc_ast_visit` ascending AST offset converter visitor (`generated/utf8_to_utf16_converter.rs`
//! and `utf8_to_utf16/visit.rs`), parameterized over an [`OffsetConverter`] trait so both `baseline`
//! (`main`) and `elias_fano` (`dev/elias-fano`)—as well as the workload offset recorder—use `oxc`'s
//! exact pre-`start` / post-`end` monotonically ascending AST traversal.

mod generated;
mod visit;

use crate::impls::{baseline, elias_fano};

/// Trait implemented by any UTF-8 -> UTF-16 offset converter (or offset recorder).
pub trait OffsetConverter {
    fn convert_offset(&mut self, offset: &mut u32);
}

impl OffsetConverter for baseline::Utf8ToUtf16Converter<'_> {
    #[inline(always)]
    fn convert_offset(&mut self, offset: &mut u32) {
        Self::convert_offset(self, offset);
    }
}

impl OffsetConverter for elias_fano::Utf8ToUtf16Converter<'_> {
    #[inline(always)]
    fn convert_offset(&mut self, offset: &mut u32) {
        Self::convert_offset(self, offset);
    }
}

/// `VisitMut` wrapper applying `oxc`'s exact ascending UTF-8 -> UTF-16 AST traversal.
pub struct AstOffsetVisitor<'a, C: OffsetConverter>(pub &'a mut C);

impl<C: OffsetConverter> AstOffsetVisitor<'_, C> {
    #[inline(always)]
    pub(crate) fn convert_offset(&mut self, offset: &mut u32) {
        self.0.convert_offset(offset);
    }
}
