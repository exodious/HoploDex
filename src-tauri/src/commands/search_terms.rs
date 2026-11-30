//! How the three searches read the text typed into them (001 FR-013, 006
//! FR-018, 024 FR-003; 024 research.md §3).

/// A search's text as the statements bind it. Each search index is
/// trigram-tokenized (0002_fts5.sql), so a quoted phrase matches as contiguous
/// text anywhere inside a value: "365" finds "P365 XL". Trigrams need three
/// characters, and a shorter search matches nothing in an index, so one or two
/// characters ("Co" while typing Colt) are looked up with `LIKE` instead.
pub(crate) struct SearchTerms {
    /// False with no text, or only spaces. Statements test it first, since
    /// `MATCH` errors on an empty search string.
    pub has_query: bool,
    /// One or two characters: use `like`, not `fts`.
    pub short: bool,
    /// The text as one quoted FTS5 phrase; empty when `short`.
    pub fts: String,
    /// The text for `LIKE … ESCAPE '\'`; empty unless `short`.
    pub like: String,
}

impl SearchTerms {
    pub(crate) fn new(query: Option<&str>) -> Self {
        let trimmed = query.map(str::trim).unwrap_or_default();
        let short = trimmed.chars().count() < 3;
        let fts =
            if short { String::new() } else { format!("\"{}\"", trimmed.replace('"', "\"\"")) };
        let like = if short {
            let escaped = trimmed.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            format!("%{escaped}%")
        } else {
            String::new()
        };
        Self { has_query: !trimmed.is_empty(), short, fts, like }
    }
}
