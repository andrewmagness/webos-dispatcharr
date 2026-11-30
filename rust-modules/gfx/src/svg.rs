//! Runtime SVG rasterizer FFI (src/svg.c / nanosvg). Rasterizes a vector icon *asset* to an
//! RGBA mask at a target pixel size; `plx_ui::icons` uploads that as a GL texture and tints
//! it per state. White where drawn (author icons in #ffffff), alpha = coverage.
use std::os::raw::{c_char, c_int, c_uchar};

extern "C" {
    fn svg_rasterize_rgba(svg: *const c_char, len: c_int, w: c_int, h: c_int) -> *mut c_uchar;
    fn svg_free(p: *mut c_uchar);
}

/// Rasterize `svg` to a `w*h` RGBA buffer (row-major, 4 bytes/px). `None` on bad args or a
/// parse/alloc failure. The C side copies the input, so `svg` need not be NUL-terminated.
pub fn rasterize(svg: &str, w: i32, h: i32) -> Option<Vec<u8>> {
    if svg.is_empty() || w <= 0 || h <= 0 {
        return None;
    }
    let px = unsafe { svg_rasterize_rgba(svg.as_ptr() as *const c_char, svg.len() as c_int, w, h) };
    if px.is_null() {
        return None;
    }
    let n = (w as usize) * (h as usize) * 4;
    let out = unsafe { std::slice::from_raw_parts(px, n) }.to_vec();
    unsafe { svg_free(px) };
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::rasterize;

    /// A channel logo is untrusted bytes (the M3U provider's logo host, relayed by Dispatcharr's
    /// logo cache), and nanosvg resolves a `class` property inside a class rule by re-entering the
    /// same rule: without a depth cap this recursed until the decode worker's stack ran out and
    /// took the process down, on every Guide view, since a failed decode is never cached.
    #[test]
    fn a_class_rule_that_names_its_own_class_does_not_recurse_forever() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><style>.a{class:a;fill:#fff}</style><rect class="a" width="10" height="10"/></svg>"#;
        let px = rasterize(svg, 16, 16).expect("a well-formed rect still draws");
        assert!(px.chunks(4).any(|p| p[3] > 0), "the rect's fill survives the cap");
    }

    /// The same through `style:` nested in an inline style, which shortens per level but still
    /// spends a kilobyte of stack each time.
    #[test]
    fn a_style_that_nests_style_properties_is_bounded() {
        let inner = "style:".repeat(80);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect style="{inner}fill:#fff" width="10" height="10"/></svg>"#
        );
        let _ = rasterize(&svg, 16, 16);
    }

    /// A trailing empty declaration (`fill:#fff; `) once made the style parser read one byte past
    /// the end of a class rule's heap copy.
    #[test]
    fn a_trailing_empty_declaration_is_skipped() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><style>.a{fill:#fff; }</style><rect class="a" width="10" height="10"/></svg>"#;
        let px = rasterize(svg, 16, 16).expect("draws");
        assert!(px.chunks(4).any(|p| p[3] > 0));
    }

    /// `width="0e999"` parses as 0 * inf = NaN, which `<= 0` does not reject; the scale, and every
    /// coordinate the rasterizer converts to an integer, would then be NaN.
    #[test]
    fn a_non_finite_size_is_refused() {
        for w in ["0e999", "1e999"] {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="10"><rect width="10" height="10"/></svg>"#);
            assert!(rasterize(&svg, 16, 16).is_none(), "width={w}");
        }
    }
}
