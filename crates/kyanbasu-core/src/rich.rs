use crate::{ResultOf, TextSpan, TextSpanStyle, model::color, require, scalar_byte};
use unicode_segmentation::UnicodeSegmentation;

impl TextSpanStyle {
    pub fn overlay(&mut self, patch: &Self) {
        macro_rules! merge {
            ($($key:ident),*) => {$(if patch.$key.is_some() {
                self.$key.clone_from(&patch.$key);
            })*};
        }
        merge!(
            font_family,
            font_size,
            font_weight,
            italic,
            underline,
            strikethrough,
            letter_spacing,
            line_height,
            color
        );
    }
    pub(crate) fn validate(&self) -> ResultOf<()> {
        require(*self != Self::default(), "style")?;
        require(
            self.font_family
                .as_ref()
                .is_none_or(|s| !s.trim().is_empty()),
            "font_family",
        )?;
        require(
            self.font_weight.is_none_or(|w| (1..=1000).contains(&w)),
            "font_weight",
        )?;
        require(
            self.font_size.is_none_or(|n| n.is_finite() && n > 0.),
            "font_size",
        )?;
        require(
            self.line_height.is_none_or(|n| n.is_finite() && n > 0.),
            "line_height",
        )?;
        require(
            self.letter_spacing.is_none_or(f32::is_finite),
            "letter_spacing",
        )?;
        require(self.color.as_deref().is_none_or(color), "color")
    }
}

// Walk scalar stops once, including when validating thousands of spans.
pub(crate) fn stops(text: &str) -> impl Iterator<Item = usize> {
    std::iter::once(0).chain(text.graphemes(true).scan(0, |pos, g| {
        *pos += g.chars().count();
        Some(*pos)
    }))
}

pub(crate) fn validate(text: &str, spans: &[TextSpan]) -> ResultOf<()> {
    require(spans.len() <= 4096, "spans")?;
    let mut boundaries = stops(text).peekable();
    for (i, s) in spans.iter().enumerate() {
        s.style.validate()?;
        require(
            s.start < s.end
                && (i == 0
                    || spans[i - 1].end < s.start
                    || (spans[i - 1].end == s.start && spans[i - 1].style != s.style)),
            "spans",
        )?;
        for p in [s.start, s.end] {
            while boundaries.next_if(|n| *n < p).is_some() {}
            require(boundaries.peek() == Some(&p), "range")?;
        }
    }
    Ok(())
}

fn push(out: &mut Vec<TextSpan>, start: usize, end: usize, style: &TextSpanStyle) {
    if start >= end {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.end == start
        && last.style == *style
    {
        last.end = end;
    } else {
        out.push(TextSpan {
            start,
            end,
            style: style.clone(),
        });
    }
}

pub(crate) fn format(
    text: &str,
    spans: &mut Vec<TextSpan>,
    start: usize,
    end: usize,
    patch: &TextSpanStyle,
) -> ResultOf<()> {
    require(
        start < end && stops(text).any(|p| p == start) && stops(text).any(|p| p == end),
        "range",
    )?;
    patch.validate()?;
    let mut out = vec![];
    let mut cursor = start;
    for s in spans.iter() {
        if s.end <= start {
            push(&mut out, s.start, s.end, &s.style);
            continue;
        }
        push(&mut out, s.start, start, &s.style);
        push(&mut out, cursor, s.start.min(end), patch);
        cursor = s.end.min(end);
        if s.start < end {
            let mut style = s.style.clone();
            style.overlay(patch);
            push(&mut out, s.start.max(start), cursor, &style);
        }
        push(&mut out, end.max(s.start), s.end, &s.style);
    }
    push(&mut out, cursor, end, patch);
    require(out.len() <= 4096, "spans")?;
    *spans = out;
    Ok(())
}

pub(crate) fn project(content: &str, spans: &mut Vec<TextSpan>) {
    let mut boundaries = stops(content).peekable();
    let mut snap = |p| {
        while boundaries.next_if(|n| *n < p).is_some() {}
        boundaries.peek().copied()
    };
    let mut out = vec![];
    for s in spans.iter() {
        let Some(start) = snap(s.start) else { break };
        let end = snap(s.end).unwrap_or_else(|| content.chars().count());
        push(&mut out, start, end, &s.style);
    }
    *spans = out;
}

pub(crate) fn splice(
    content: &mut String,
    spans: &mut Vec<TextSpan>,
    start: usize,
    end: usize,
    text: &str,
    pending: Option<&TextSpanStyle>,
) -> ResultOf<()> {
    require(start <= end && end <= content.chars().count(), "range")?;
    content.replace_range(scalar_byte(content, start)..scalar_byte(content, end), text);
    if spans.is_empty() && pending.is_none() {
        return Ok(());
    }
    let after = start + text.chars().count();
    let mut out = vec![];
    let mut typing = TextSpanStyle::default();
    // Joining scalars can form a new grapheme across either seam (or
    // re-pair regional indicators). Its first scalar owns its style.
    let mut boundaries = stops(content).peekable();
    let mut snap = |p| {
        while boundaries.next_if(|n| *n < p).is_some() {}
        *boundaries.peek().unwrap()
    };
    for s in spans.iter().take_while(|s| s.start < start) {
        push(&mut out, snap(s.start), snap(s.end.min(start)), &s.style);
        if s.end >= start {
            typing = s.style.clone();
        }
    }
    if let Some(p) = pending {
        typing.overlay(p);
    }
    if typing != TextSpanStyle::default() {
        push(&mut out, snap(start), snap(after), &typing);
    }
    for s in spans.iter().filter(|s| s.end > end) {
        push(
            &mut out,
            snap(after + s.start.saturating_sub(end)),
            snap(after + (s.end - end)),
            &s.style,
        );
    }
    require(out.len() <= 4096, "spans")?;
    *spans = out;
    Ok(())
}

#[test]
fn format_rejects_a_4097th_run() {
    let text = "ab".repeat(4097);
    let patch = TextSpanStyle {
        italic: Some(true),
        ..Default::default()
    };
    let mut spans: Vec<_> = (0..4096)
        .map(|i| TextSpan {
            start: i * 2,
            end: i * 2 + 1,
            style: patch.clone(),
        })
        .collect();
    validate(&text, &spans).unwrap();
    assert!(format(&text, &mut spans, 8192, 8193, &patch).is_err());
    assert_eq!(spans.len(), 4096);
}
