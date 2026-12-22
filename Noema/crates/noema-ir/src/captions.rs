use crate::{Draw, ResolvedScene};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionSpan {
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub lines: Vec<Draw>,
}
impl ResolvedScene {
    pub fn caption_span_at(&self, t: f64) -> Option<&CaptionSpan> {
        let i = self
            .captions
            .partition_point(|s| s.start <= t)
            .checked_sub(1)?;
        let span = &self.captions[i];
        (t < span.end || (t == self.duration && span.end == self.duration)).then_some(span)
    }
    pub fn caption_at(&self, t: f64) -> Option<&str> {
        self.caption_span_at(t).map(|s| s.text.as_str())
    }
}
